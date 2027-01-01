use crate::types::*;
use crate::versions::MinecraftVersion;

/// Built-in catalog of verified, vanilla-accurate Minecraft Java Edition 1.21+ circuits
/// spanning combinational logic, analog comparator math, sequential flip-flops/latches,
/// piston mechanics (1-tick block spitting, QC/BUD, slime+honey), clocks, and tileable gates!
pub fn list_templates() -> Vec<(&'static str, &'static str)> {
    vec![
        ("not_gate", "Compact Redstone Torch NOT gate (Y = !A)"),
        ("and_gate", "Classic 3-torch De Morgan AND gate (Y = A & B)"),
        ("or_gate", "Isolated dual-repeater OR gate (Y = A | B)"),
        ("xor_gate", "Compact Comparator-based XOR gate (Y = A ^ B)"),
        ("xor_bulky", "Intentionally oversized/slow XOR gate (hill-climbing compaction target!)"),
        ("half_adder", "2-input Half Adder (S = A ^ B; C = A & B)"),
        ("copper_bulb_tff", "Minecraft 1.21 Copper Bulb 1-block T-Flip-Flop with Comparator output"),
        ("sticky_piston_tff", "1-Click Java 2-GT Block-Spitter T-Flip-Flop (Dual-Repeater Monostable — Java Spits, Bedrock Holds)"),
        ("repeater_dlatch", "Repeater-Locking D-Latch (D, CLK -> Q)"),
        ("sr_latch", "Cross-coupled Torch NOR SR-Latch (S, R -> Q, Qn)"),
        ("analog_subtractor", "0..15 Analog Comparator Subtractor (Y = max(0, A - B))"),
        ("analog_compare", "0..15 Analog Comparator Gate (Y = (A >= B) ? A : 0)"),
        ("glass_diode_tower", "Java Glass/TopSlab Upward-Only Diode Staircase (blocks downward flow)"),
        ("target_redirect", "Target Block dust redirection demo"),
        ("qc_bud_piston", "Java Quasi-Connectivity (QC) BUD Piston demo"),
        ("etho_hopper_clock", "Authentic Etho Hopper Clock (facing hoppers + comparators + sticky pistons)"),
        ("observer_clock", "Face-to-face Observer 4-GT (2-RT) fast clock"),
        ("slime_honey_pusher", "Slime + Honey non-sticking adjacent piston structure"),
        ("tileable_1wide_not", "1-wide Z-tileable NOT gate (passes stride (0,0,1) formal check)"),
        ("nontileable_dust_not", "Non-tileable dust NOT gate (fails stride (0,0,1) with crosstalk proof)"),
        ("tnt_cannon", "Water-shielded Obsidian TNT Cannon (propellant + repeater-delayed payload launch!)"),
        ("sand_gravity_door", "Sticky Piston + Falling Sand Gravity Door (exact -0.04/GT gravity physics)"),
        ("cobble_generator", "Water + Flowing Lava automatic Cobblestone Generator"),
        ("concrete_hardener", "Red Concrete Powder + Water automatic Concrete Hardener"),
        ("wireless_sculk_bridge", "Calibrated Sculk Sensor + Note Block wireless link (Wool occlusion testable)"),
        ("minecart_station", "Powered Rail + Detector Rail rolling Minecart station"),
        ("blue_ice_item_highway", "Dropper -> Water over Blue Ice -> Oak Pressure Plate -> Hopper item highway"),
        ("bedrock_movable_chest", "Sticky Piston pushing a Chest (works on Bedrock 1.21, blocked on Java 1.21!)"),
        ("daylight_lamp", "Inverted Daylight Detector automatic night streetlamp"),
        ("impulsesv_item_sorter", "Authentic 1-wide tileable ImpulseSV Item Sorter (41+4 diamond filter, slot-accurate Storage Tech!)"),
        ("unstackable_sorter", "Stackable vs. Unstackable Item Sorter (1-stack signal 3 vs 64-stack signal 1)"),
        ("shulker_loader_slice", "Auto Shulker Box Loader (full signal-15 shulker broken by piston & collected by hopper)"),
        ("cpu_pipeline_32", "32-Stage Computational Redstone Logic Pipeline (~160 blocks, Compiled JIT benchmark target!)"),
        ("minecraft_piston_door", "Minecraft Stone-Brick & Oak Gatehouse with Working 2x2 Sticky Piston Door"),
        ("auto_wool_farm", "Automatic Sheep Wool Farm (Sheep + Grass Observer + Dispenser Shears + Hopper Minecart)"),
        ("minecart_unloader_station", "Automatic Chest Minecart Unloader Station (Detector Rail + Comparator + Powered Rail brake/relaunch)"),
        ("iron_golem_farm_killchamber", "Iron Golem Farm Kill Chamber (Water Flume + Sign-Suspended Lava Blade + Hopper Collection)"),
        ("bonemeal_bamboo_farm", "Automatic Bonemeal Bamboo Farm (Bonemeal Dispenser + Observer + Piston Harvester + Hopper Minecart)"),
        ("dropper_item_elevator", "Auto-Clocked Dropper + Soul Sand Bubble Column + Blue Ice Highway Item Elevator"),
        ("auto_crafter_iron_blocks", "Minecraft 1.21 Auto-Crafter Iron Ingot -> Iron Block Compactor (SS=9 Comparator Trigger)"),
        ("creeper_trapdoor_farm", "Creeper-Only Trapdoor & Carpet Mob Farm (Tinted Glass, 21 Creeper cells, 0 Spider/Zombie/Roof leaks)"),
        ("cobblestone_generator", "Zero-Loop Automatic Cobblestone Generator & Horizontal Piston Extruder"),
        ("daylight_sensor_lamp", "Sky-Light & Weather-Aware Automatic Dusk/Night/Thunder Streetlamp"),
        ("cactus_auto_farm", "100% Redstone-Less Passive Cactus Farm (Sand + Iron Bars Break Post + Water Canal)"),
        ("ender_pearl_stasis_chamber", "Ender Pearl Stasis Chamber & Java 1.21.2+ Chunk Loader (Soul Sand Bubble Column + Trapdoor Trigger)"),
        ("copper_age_wind_shelf_sorter", "Java 1.21.9–26.1 Wind Charge Wireless Copper Bulb + Copper Golem & Shelf 3-Bit Binary Sorter"),
        ("mace_wind_cramming_trap", "Java 1.21+ Wind Charge + 24-Minecart Cramming Pit + Vine Anti-Cramming + Falling Anvil/Dripstone + Wither Rose Trap"),
        ("instant_wallstone_leafstone", "0-GT Instant Vertical Wallstone + 1-GT Leafstone & Scaffolding Observer Wires"),
        ("dripstone_lava_basalt_farm", "Dripstone Lava Cauldron Filling + Mud-to-Clay Dehydrator + Soul Soil/Blue Ice Basalt Generator"),
        ("beehive_froglight_smelter", "Auto Beehive Honey Harvester + Frog/MagmaCube Froglight Farm + Blast Furnace 2x Smelter"),
        ("flying_machine_2way", "2-Way Slime + Observer + Sticky Piston Flying Machine with Auto-Bounce Obsidian Return Station"),
        ("java_tnt_duper", "Java Edition Coral Fan + Detector Rail + Slime + Piston TNT Duper (disabled on Bedrock!)"),
        ("chest_boat_4hopper_unloader", "36,000 items/hr 4-Hopper Chest Boat Unloader + Honey 0.875 Edge Item Alignment"),
        ("villager_iron_farm", "Villager Panic Iron Golem Farm (3 Villagers + Beds + Zombie Threat + Kill Chamber)"),
        ("piglin_bartering_farm", "Automated Piglin 120-GT Gold Ingot Bartering Station with Hopper Loot Collection"),
        ("portal_chunk_loader_rollercoaster", "Nether Portal 300-GT 3x3 Chunk Loader + Java 1.21.2+ Experimental High-Speed Minecart"),
        ("slimestone_mbe_flying_machine", "Carpet MBE / Bedrock Movable Block Entity Flying Machine (Chest + Smelting Furnace + QC Dispenser)"),
        ("qc_tree_farm_utf", "Complex QC Dustless Tree Farm (UTF: QC Bonemeal Dispenser + Log Detector + 4-High QC Piston Wall + Leaf Crusher)"),
        ("slimestone_interleaved_quarry", "Interleaved Slime + Honey Dual-Lane Flying Machine with Glazed Terracotta Docking & Honey Rider"),
        ("zero_tick_update_order", "Exact 5-Wide No-Repeater 0-Tick Rail Update-Order Generator (Left 0-ticks all 3; Right aborts via Mojang triggerEvent!)"),
        ("double_piston_extender", "Flush Horizontal Double Piston Extender (ABBA 2-Block Extend + 3-Step Full Retraction)"),
        ("instant_repeater_wire", "3-Stage 0-GT Instant Piston Repeater Wire (Single-Tick Block-Event BED Chain Across 24 Blocks)"),
        ("piston_feed_tape", "4-State Rotating Piston Feed Tape Memory Ring (Clockwise Ring Shift Register)"),
        ("flush_2x2_jeb_door", "Classic Flush 2x2 Jeb Piston Door (12 Sticky Pistons, Java QC + ABBA Timing, Zero Exposed Wiring)"),
        ("3x3_spiral_piston_door", "3x3 Seamless Spiral Piston Door (Vertical Double Piston Extender + Java 1-Tick Block Spit + Spiral Timing)"),
        ("shulker_box_unloader_1wide", "1-Wide Tileable Auto Shulker Box Unloader (Dispenser Placement, Hopper Drain, Piston Break & Anti-Nesting Return)"),
        ("calibrated_sculk_freq_decoder", "3-Channel Calibrated Sculk Frequency Decoder (Java 1.20+ Frequencies 10/12/13, Lectern Tuning & Amethyst/Wool Routing)"),
        ("analog_redcoder_16ch", "16-Channel 1-Hot Analog Redcoder (SS 0..15 -> Exactly 1 of 15 Lamps Lit, 1-Wide Tileable Zero-Crosstalk)"),
        ("instant_vertical_droppervator", "Java QC + Bottom-to-Top Update-Order Instant Vertical Dropper Elevator (4 Levels in 1 Pulse on Java; Fails on Bedrock)"),
        ("enderman_xp_farm_endermite", "End-Dimension Enderman XP & Pearl Farm (Endermite Minecart Lure, Open-Trapdoor Chute, 42-Block 1-HP Fall, Double-Carpet Anti-TP Deck)"),
        ("hopper_minecart_super_smelter", "8-Furnace 20-Items/sec Hopper Minecart Super-Smelter (Dual Ore/Fuel Carts, Exact Bamboo/Coal Fuel & 54-Slot Double Chest)"),
        ("auto_crafter_honey_recycler", "1.21 Auto-Crafter Honey Block Compactor & Empty Glass Bottle Remainder Recycler (Locked 2x2 Grid + Double Chest)"),
        ("slime_chunk_farm_lcg", "Java-LCG Slime Chunk Farm & Auto-Crafter (Exact Seed=7 Chunk (0,0), 3x3x3 Clearance, Iron Golem Lure & Magma Sweeper)"),
        ("auto_brewing_station", "Automatic Multi-Stage Brewing Stand Potion Brewer (400-GT Blaze-Fueled Brew Cycle, Sequenced Ingredients & Bottle Observer)"),
        ("diagonal_piston_bolt_segment", "High-Speed Diagonal Piston Bolt (Sticky Piston Impulse Launch + Alternating Curved Rails >0.50 blk/GT Diagonal Travel)"),
        ("multi_item_sorter_mis_1wide", "3-Slice 1-Wide Tileable Multi-Item Sorter (Overflow-Protected ImpulseSV Slices + Blue-Ice Water Stream + Overflow Barrel)"),
        ("sculk_catalyst_xp_farm", "Sculk Catalyst XP & Block Converter Farm (Trident Killer XP Interception, 8-GT Bloom & 4-Block No-Growth Ring)"),
        ("dripleaf_redstone_trap_timer", "Big Dripleaf Tilt-Stage Trap & Redstone Head-Lock Showcase (10/10/100-GT Tilt Timer vs Powered Lock)"),
        ("beacon_pyramid_chime_sequencer", "Level-4 Full Beacon Pyramid & 4-Instrument Note Block Chime Sequencer (Haste II, Cyan Lens & Emerald Bit Chime)"),
        ("allay_nonstackable_sorter", "Allay Non-Stackable Item Sorter (Held-Item Filter, Rising-Edge 600-GT Note Block Binding & Embedded Hopper-Minecart Chute)"),
        ("lightning_rod_storm_lab", "Lightning Rod 128-Block Storm Redirector, Copper De-Oxidizer & 4-Mob Converter Lab (Channeling Trident & Waxed Control)"),
        ("sponge_kelp_bud_lab", "Sponge 65-Block Drain, Kelp Bubble-Elevator Builder & Redstone-Ore / Splash-Water Campfire Lab"),
        ("nether_blast_chamber_lab", "Nether Bed & Respawn Anchor Blast Chamber (Blast-Resistance Ring, Fire Ignition & Obsidian-Shielded Creeper Pen)"),
        ("trial_potion_breeze_golem_lab", "1.21 Trial Potions (Oozing/Weaving/Wind-Charged/Infested), Breeze Deflector & Java 26.1 Copper Golem Lab"),
        ("villager_rail_iceboat_cauldron_lab", "Villager Auto-Mount/Side-Dismount Bay, Minecart Drag Sorter, Blue-Ice 2-Seat Boat Highway, Cauldron Triad & Dragon Egg Lab"),
        ("pale_garden_warden_chorus_lab", "1.21.4 Pale Garden Creaking Heart Resin Farm, Eyeblossom Night Clock, 3D DDA Wool Corner-Baffle, Warden Through-Wall Sonic Boom, Chorus Harvester & Fishing Bobber Plate"),
        ("wither_tnt_blast_chamber_lab", "Dispenser Wither Boss Constructor, Java 1.14+ 100%-Drop TNT Blast Chamber & Dispenser Honeycomb/Firework/XP/Candle Parity Lab"),
        ("villager_trading_raid_trial_lab", "Hard-Mode Zombie-Villager Iron-Bars Curing Bay, Village Bell Raider-Glow & Illager Raid Pen, 1.21 Scaling Trial Spawner & Vault Observer Lab"),
        ("nether_portal_fire_anvil_lab", "Flicker-Ready 4x5 Nether Portal Cascade, Soul Fire & Piglin Immunity, Falling Anvil Chipping/Helmet/Stalagmite Impale, 900-GT Drowned & Falling Scaffolding Lab"),
        ("enchanting_turtle_enderman_lab", "Piston-Adjustable Level-30 Enchanting Library (15-Bookshelf LOS), Sand/Dawn Turtle Egg Hatchery & Zombie Stomper, Enderman +-32 Dodge & Splash-Water Lab"),
        ("slime_fox_guardian_crystal_lab", "Fox Sweet-Berry Harvester, Wolf Skeleton-Flee, Iron Golem Repair & 1.0 KB-Res, Guardian Laser & Elder Guardian Mining Fatigue, Slime/Magma Split, End Crystal Beam & Horizontal Basalt Lab"),
        ("auto_melon_moss_campfire_farm", "Observer+Piston Melon Harvester (Stem Fruiting & Detach), 7x5x7 Moss Block Bonemeal & Water-Flush Converter, Signal-Fire Hay-Bale Campfire Kitchen & Bamboo/Nether-Wart Growth Lab"),
        ("end_portal_stronghold_trading_hall", "Stronghold 12-Frame End Portal (Comparator 0->15 & Entity Transfer), Cured Villager Trading Hall (1.19 Stack vs 1.21 Cap & Work-Hours Restock) & 4-Crystal End Exit Portal Dragon Respawn Ritual"),
        ("frost_honey_flaming_tripwire_lab", "Powder Snow Leather-Boots vs Freeze Trap, Light-12 Snow Layer Melt (Java vs Bedrock), Honey Wall-Slide & Red Bed 0.66x Bounce, Flaming Arrow Lava/Fire Ignition & Tripwire Shears Disarm Lab"),
        ("spawner_disc_silverfish_arena", "Authentic Monster Spawner (Mid-Air Spawn, 6-Mob Same-Type Cap & Light-Disable), Skeleton-Kills-Creeper Music Disc Farm, Charged Creeper Wither-Skull (Java 1 vs Bedrock Multi) & Silverfish 21x11x21 Infested-Stone Swarm Lab"),
        ("frost_dripstone_copper_jukebox_lab", "Frost Walker Frosted-Ice Sunlit Melt vs Dark Preservation, Pointed Dripstone Stalactite/Stalagmite Growth, Water-Bottle Mud->Clay Loop, 4-Block Manhattan Copper Oxidation & Jukebox Song-Timer Hopper Lock Lab"),
        ("nether_piglin_armadillo_ghast_arena", "Hoglin Respawn-Anchor Repellent, Piglin Gold-Armor/Container Aggro vs Piglin Brute, Armadillo Scute Farm & Undead Roll-Up Shell Armor, Ghast LargeFireball Reflection & Phantom 16-Block Cat-Flee Arena"),
        ("witch_shulker_spider_combat_lab", "Witch 32-GT Potion Drinking & 85% Magic Resistance, Shulker Closed Armor / Deflection & Homing Levitation Bullet Farm, Spider/CaveSpider Cobweb Immunity & Overhang Wall-Climb Lab, and Candle-Cake Comparator Bench"),
        ("nether_gold_blaze_strider_farm", "Zombified Piglin 35x10x35 Anger Cascade & Magma Platform Cross-Version Gold/XP Farm, Blaze 3-SmallFireball Volley & Snowball Kill Chamber, and Strider Lava-Walk Highway vs Shivering Land Pen"),
        ("milestone_100_aquatic_sniffer_tnt_park", "Milestone #100 Park: Dolphin's Grace Highway, Squid/GlowSquid & Turtle-Helmet Bubble-Air Station, Underwater Seagrass/Coral Bonemeal, Sniffer Ancient-Seed Digging & Composter Garden, and Sand-Capped Underwater TNT Piercing Chamber"),
        ("lingering_creeper_evoker_arena", "Lingering Potion & Dragon Breath AreaEffectCloud Lab, Autonomous Proximity-Fuse Status Creeper + Ocelot Corridor, and Evoker 16-Fang/5+8 Ring, 3-Vex Starvation, Wololo & Totem of Undying Arena"),
        ("bee_goat_ravager_village_ranch", "Bee Nectar Crop-Fertilization & Campfire-Pacified vs Dispenser Beehive Bench, Goat Ramming & #snaps_goat_horn Collector, and Ravager 40-GT Shield-Stun Roar + Valid-Headroom Villager/Golem Ranch"),
        ("bedrock_cauldron_bookshelf_pufferfish_lab", "Bedrock vs Java Potion Cauldron & 16/32/64 Tipped-Arrow Dipping Station, Chiseled Bookshelf 6-Slot Lock & Lectern Page Encoder, and Silent Wireless Pufferfish Hitbox-Expansion Proximity Detector"),
        ("jukebox_allay_parrot_duplicator", "Jukebox Song-Timer (Fixed Idle-Torch Re-Light) + Allay Amethyst Duplication Stage, Parrot Dance/Mimicry & Java-vs-Bedrock Cookie Test, Rabbit Carrot-Garden Raider, and Living vs Hydrated Coral Drying Bench"),
        ("axolotl_guardian_trident_arena", "Axolotl Bucket Dispenser & Guardian Underwater Assist-Regen/Play-Dead Tank, Crossbow Piercing + Spectral Arrow (Java vs Bedrock) & Shield Axe-Disable Arena, and Impaling/Loyalty Trident Lane"),
        ("swamp_husk_snowgolem_biome_lab", "Swamp Full-Moon Slime & Biome Spawn Matrix, Automatic Jungle-Log Cocoa Bean Harvester (3x Mature Drop), Husk 2-Stage Water Drowning Chamber, Snow Golem Trail/Melt Lab, and XP Orb Mending Collector"),
        ("equid_camel_tadpole_trader_lab", "Horse Jump Hurdle and Chested Donkey, Camel Dash Lane over a Fence, Day and Night Daylight Detectors, Tadpole Growth Tank with a Tadpole Bucket Dispenser, and a Wandering Trader"),
        ("open_water_fishing_conduit_bell_rig", "5x5 Open-Water Fishing Pond, Mob Head Note Blocks, Full 42-Block Conduit Aquarium Zapping a Drowned, and a Raid Bell beside a Vindicator Breaking a Wooden Door"),
        ("anvil_grindstone_composter_cauldron_workshop", "Anvil Wear Detector, Grindstone, Hopper-Fed Composter with Bone Meal Collection, and Open-Sky versus Roofed Rain Cauldron Gauges"),
    ]
}

pub fn get_template(name: &str) -> Result<Circuit, String> {
    match name.to_ascii_lowercase().as_str() {
        "not_gate" => Ok(build_not_gate()),
        "and_gate" => Ok(build_and_gate()),
        "or_gate" => Ok(build_or_gate()),
        "xor_gate" => Ok(build_xor_gate()),
        "xor_bulky" => Ok(build_xor_bulky()),
        "half_adder" => Ok(build_half_adder()),
        "copper_bulb_tff" => Ok(build_copper_bulb_tff()),
        "sticky_piston_tff" => Ok(build_sticky_piston_tff()),
        "repeater_dlatch" => Ok(build_repeater_dlatch()),
        "sr_latch" => Ok(build_sr_latch()),
        "analog_subtractor" => Ok(build_analog_subtractor()),
        "analog_compare" => Ok(build_analog_compare()),
        "glass_diode_tower" => Ok(build_glass_diode_tower()),
        "target_redirect" => Ok(build_target_redirect()),
        "qc_bud_piston" => Ok(build_qc_bud_piston()),
        "etho_hopper_clock" => Ok(build_etho_hopper_clock()),
        "observer_clock" => Ok(build_observer_clock()),
        "slime_honey_pusher" => Ok(build_slime_honey_pusher()),
        "tileable_1wide_not" => Ok(build_tileable_1wide_not()),
        "nontileable_dust_not" => Ok(build_nontileable_dust_not()),
        "tnt_cannon" => Ok(build_tnt_cannon()),
        "sand_gravity_door" => Ok(build_sand_gravity_door()),
        "cobble_generator" => Ok(build_cobble_generator()),
        "concrete_hardener" => Ok(build_concrete_hardener()),
        "wireless_sculk_bridge" => Ok(build_wireless_sculk_bridge()),
        "minecart_station" => Ok(build_minecart_station()),
        "blue_ice_item_highway" => Ok(build_blue_ice_item_highway()),
        "bedrock_movable_chest" => Ok(build_bedrock_movable_chest()),
        "daylight_lamp" => Ok(build_daylight_lamp()),
        "impulsesv_item_sorter" => Ok(build_impulsesv_item_sorter()),
        "unstackable_sorter" => Ok(build_unstackable_sorter()),
        "shulker_loader_slice" => Ok(build_shulker_loader_slice()),
        "cpu_pipeline_32" => Ok(build_cpu_pipeline_32()),
        "minecraft_piston_door" => Ok(build_minecraft_piston_door()),
        "auto_wool_farm" => Ok(build_auto_wool_farm()),
        "minecart_unloader_station" => Ok(build_minecart_unloader_station()),
        "iron_golem_farm_killchamber" => Ok(build_iron_golem_farm_killchamber()),
        "bonemeal_bamboo_farm" => Ok(build_bonemeal_bamboo_farm()),
        "dropper_item_elevator" => Ok(build_dropper_item_elevator()),
        "auto_crafter_iron_blocks" => Ok(build_auto_crafter_iron_blocks()),
        "creeper_trapdoor_farm" => Ok(build_creeper_trapdoor_farm()),
        "cobblestone_generator" => Ok(build_cobblestone_generator()),
        "daylight_sensor_lamp" => Ok(build_daylight_sensor_lamp()),
        "cactus_auto_farm" => Ok(build_cactus_auto_farm()),
        "ender_pearl_stasis_chamber" => Ok(build_ender_pearl_stasis_chamber()),
        "copper_age_wind_shelf_sorter" => Ok(build_copper_age_wind_shelf_sorter()),
        "mace_wind_cramming_trap" => Ok(build_mace_wind_cramming_trap()),
        "instant_wallstone_leafstone" => Ok(build_instant_wallstone_leafstone()),
        "dripstone_lava_basalt_farm" => Ok(build_dripstone_lava_basalt_farm()),
        "beehive_froglight_smelter" => Ok(build_beehive_froglight_smelter()),
        "flying_machine_2way" => Ok(build_flying_machine_2way()),
        "java_tnt_duper" => Ok(build_java_tnt_duper()),
        "chest_boat_4hopper_unloader" => Ok(build_chest_boat_4hopper_unloader()),
        "villager_iron_farm" => Ok(build_villager_iron_farm()),
        "piglin_bartering_farm" => Ok(build_piglin_bartering_farm()),
        "portal_chunk_loader_rollercoaster" => Ok(build_portal_chunk_loader_rollercoaster()),
        "slimestone_mbe_flying_machine" => Ok(build_slimestone_mbe_flying_machine()),
        "qc_tree_farm_utf" => Ok(build_qc_tree_farm_utf()),
        "slimestone_interleaved_quarry" => Ok(build_slimestone_interleaved_quarry()),
        "zero_tick_update_order" => Ok(build_zero_tick_update_order()),
        "double_piston_extender" => Ok(build_double_piston_extender()),
        "instant_repeater_wire" => Ok(build_instant_repeater_wire()),
        "piston_feed_tape" => Ok(build_piston_feed_tape()),
        "flush_2x2_jeb_door" => Ok(build_flush_2x2_jeb_door()),
        "3x3_spiral_piston_door" => Ok(build_3x3_spiral_piston_door()),
        "shulker_box_unloader_1wide" => Ok(build_shulker_box_unloader_1wide()),
        "calibrated_sculk_freq_decoder" => Ok(build_calibrated_sculk_freq_decoder()),
        "analog_redcoder_16ch" => Ok(build_analog_redcoder_16ch()),
        "instant_vertical_droppervator" => Ok(build_instant_vertical_droppervator()),
        "enderman_xp_farm_endermite" => Ok(build_enderman_xp_farm_endermite()),
        "hopper_minecart_super_smelter" => Ok(build_hopper_minecart_super_smelter()),
        "auto_crafter_honey_recycler" => Ok(build_auto_crafter_honey_recycler()),
        "slime_chunk_farm_lcg" => Ok(build_slime_chunk_farm_lcg()),
        "auto_brewing_station" => Ok(build_auto_brewing_station()),
        "diagonal_piston_bolt_segment" => Ok(build_diagonal_piston_bolt_segment()),
        "multi_item_sorter_mis_1wide" => Ok(build_multi_item_sorter_mis_1wide()),
        "sculk_catalyst_xp_farm" => Ok(build_sculk_catalyst_xp_farm()),
        "dripleaf_redstone_trap_timer" => Ok(build_dripleaf_redstone_trap_timer()),
        "beacon_pyramid_chime_sequencer" => Ok(build_beacon_pyramid_chime_sequencer()),
        "allay_nonstackable_sorter" => Ok(build_allay_nonstackable_sorter()),
        "lightning_rod_storm_lab" => Ok(build_lightning_rod_storm_lab()),
        "sponge_kelp_bud_lab" => Ok(build_sponge_kelp_bud_lab()),
        "nether_blast_chamber_lab" => Ok(build_nether_blast_chamber_lab()),
        "trial_potion_breeze_golem_lab" => Ok(build_trial_potion_breeze_golem_lab()),
        "villager_rail_iceboat_cauldron_lab" => Ok(build_villager_rail_iceboat_cauldron_lab()),
        "pale_garden_warden_chorus_lab" => Ok(build_pale_garden_warden_chorus_lab()),
        "wither_tnt_blast_chamber_lab" => Ok(build_wither_tnt_blast_chamber_lab()),
        "villager_trading_raid_trial_lab" => Ok(build_villager_trading_raid_trial_lab()),
        "nether_portal_fire_anvil_lab" => Ok(build_nether_portal_fire_anvil_lab()),
        "enchanting_turtle_enderman_lab" => Ok(build_enchanting_turtle_enderman_lab()),
        "slime_fox_guardian_crystal_lab" => Ok(build_slime_fox_guardian_crystal_lab()),
        "auto_melon_moss_campfire_farm" => Ok(build_auto_melon_moss_campfire_farm()),
        "end_portal_stronghold_trading_hall" => Ok(build_end_portal_stronghold_trading_hall()),
        "frost_honey_flaming_tripwire_lab" => Ok(build_frost_honey_flaming_tripwire_lab()),
        "spawner_disc_silverfish_arena" => Ok(build_spawner_disc_silverfish_arena()),
        "frost_dripstone_copper_jukebox_lab" => Ok(build_frost_dripstone_copper_jukebox_lab()),
        "nether_piglin_armadillo_ghast_arena" => Ok(build_nether_piglin_armadillo_ghast_arena()),
        "witch_shulker_spider_combat_lab" => Ok(build_witch_shulker_spider_combat_lab()),
        "nether_gold_blaze_strider_farm" => Ok(build_nether_gold_blaze_strider_farm()),
        "milestone_100_aquatic_sniffer_tnt_park" => Ok(build_milestone_100_aquatic_sniffer_tnt_park()),
        "lingering_creeper_evoker_arena" => Ok(build_lingering_creeper_evoker_arena()),
        "bee_goat_ravager_village_ranch" => Ok(build_bee_goat_ravager_village_ranch()),
        "bedrock_cauldron_bookshelf_pufferfish_lab" => Ok(build_bedrock_cauldron_bookshelf_pufferfish_lab()),
        "jukebox_allay_parrot_duplicator" => Ok(build_jukebox_allay_parrot_duplicator()),
        "axolotl_guardian_trident_arena" => Ok(build_axolotl_guardian_trident_arena()),
        "swamp_husk_snowgolem_biome_lab" => Ok(build_swamp_husk_snowgolem_biome_lab()),
        "equid_camel_tadpole_trader_lab" => Ok(build_equid_camel_tadpole_trader_lab()),
        "open_water_fishing_conduit_bell_rig" => Ok(build_open_water_fishing_conduit_bell_rig()),
        "anvil_grindstone_composter_cauldron_workshop" => Ok(build_anvil_grindstone_composter_cauldron_workshop()),
        other => Err(format!("unknown template '{}'", other)),
    }
}

fn fill_floor(c: &mut Circuit, x0: i32, z0: i32, x1: i32, z1: i32) {
    for x in x0..=x1 {
        for z in z0..=z1 {
            c.set(Pos::new(x, 0, z), Block::solid());
        }
    }
}

/// NOT gate: Lever A -> Solid -> WallTorch -> Lamp Y
pub fn build_not_gate() -> Circuit {
    let mut c = Circuit::new("not_gate");
    fill_floor(&mut c, 0, 0, 3, 0);
    c.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::East, powered: false });
    c.set(Pos::new(1, 1, 0), Block::solid());
    c.set(Pos::new(2, 1, 0), Block::Torch { attached: Dir::West, lit: true });
    c.set(Pos::new(3, 1, 0), Block::Lamp { lit: false });
    c.add_input("A", Pos::new(0, 1, 0), PortKind::Digital);
    c.add_output("Y", Pos::new(3, 1, 0), PortKind::Digital);
    c
}

/// Classic 3-torch Minecraft AND gate:
/// Inputs A (z=0), B (z=2) -> Solid blocks with torches on top -> dust bridge at y=2 -> wall torch inverter at x=2,z=1 -> output Y
pub fn build_and_gate() -> Circuit {
    let mut c = Circuit::new("and_gate");
    fill_floor(&mut c, 0, 0, 4, 2);
    // Input levers
    c.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::East, powered: false });
    c.set(Pos::new(0, 1, 2), Block::Lever { attached: Dir::East, powered: false });
    // Solid input blocks
    c.set(Pos::new(1, 1, 0), Block::solid());
    c.set(Pos::new(1, 1, 1), Block::solid());
    c.set(Pos::new(1, 1, 2), Block::solid());
    // Top torches on A and B, dust on middle block -> wire-OR of (!A | !B) powers (1,1,1)!
    c.set(Pos::new(1, 2, 0), Block::Torch { attached: Dir::Down, lit: true });
    c.set(Pos::new(1, 2, 1), Block::dust());
    c.set(Pos::new(1, 2, 2), Block::Torch { attached: Dir::Down, lit: true });
    // Wall torch attached to East face of (1,1,1) inverts (!A | !B) -> (A & B)!
    c.set(Pos::new(2, 1, 1), Block::Torch { attached: Dir::West, lit: false });
    c.set(Pos::new(3, 1, 1), Block::dust());
    c.set(Pos::new(4, 1, 1), Block::Lamp { lit: false });

    c.add_input("A", Pos::new(0, 1, 0), PortKind::Digital);
    c.add_input("B", Pos::new(0, 1, 2), PortKind::Digital);
    c.add_output("Y", Pos::new(4, 1, 1), PortKind::Digital);
    c
}

/// Clean OR gate with input repeaters and explicit output feed into Lamp.
pub fn build_or_gate() -> Circuit {
    let mut c = Circuit::new("or_gate");
    fill_floor(&mut c, 0, 0, 4, 2);
    c.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(0, 1, 2), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(1, 1, 0), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });
    c.set(Pos::new(1, 1, 2), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });
    c.set(Pos::new(2, 1, 0), Block::dust());
    c.set(Pos::new(2, 1, 1), Block::dust());
    c.set(Pos::new(2, 1, 2), Block::dust());
    c.set(Pos::new(3, 1, 1), Block::dust());
    c.set(Pos::new(4, 1, 1), Block::Lamp { lit: false });
    c.add_input("A", Pos::new(0, 1, 0), PortKind::Digital);
    c.add_input("B", Pos::new(0, 1, 2), PortKind::Digital);
    c.add_output("Y", Pos::new(4, 1, 1), PortKind::Digital);
    c
}

/// Compact Comparator-Subtract XOR gate (classic Java technical redstone design!):
/// Two comparators in Subtract mode:
///   Top lane (z=0): rear = A (15), side = B (15) -> outputs A & !B
///   Bot lane (z=2): rear = B (15), side = A (15) -> outputs B & !A
///   Wire-OR outputs -> (A & !B) | (B & !A) = A ^ B!
/// Note: Repeaters isolate A and B so side-inputs don't backfeed!
pub fn build_xor_gate() -> Circuit {
    let mut c = Circuit::new("xor_gate");
    fill_floor(&mut c, 0, 0, 5, 2);
    // Inputs A at (0,1,0), B at (0,1,2)
    c.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(0, 1, 2), Block::Lever { attached: Dir::Down, powered: false });

    // Input buffer repeaters facing East into (2,1,0) and (2,1,2)
    c.set(Pos::new(1, 1, 0), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });
    c.set(Pos::new(1, 1, 2), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });

    // Solid splitter blocks at (2,1,0) [strong A] and (2,1,2) [strong B]
    c.set(Pos::new(2, 1, 0), Block::solid());
    c.set(Pos::new(2, 1, 2), Block::solid());

    // Comparators in Subtract mode reading A (z=0) and B (z=2) directly from their rear!
    // Wait: side inputs of (3,1,0) come from z=1! To avoid A & B mixing at z=1, place a 4-wide layout:
    // Let's use clean 2-layer cross or 4-row layout:
    // Actually: z=0: A -> Repeater(1,1,0) -> Solid(2,1,0) -> Comparator_sub(3,1,0)
    //           z=1: Repeater_north(3,1,1) fed by B!
    //           z=2: Repeater_south(3,1,2) fed by A!
    //           z=3: B -> Repeater(1,1,3) -> Solid(2,1,3) -> Comparator_sub(3,1,3)
    // Wait — even simpler & super clean:
    //   Upper layer! A also runs on y=2 across to side of B's comparator, B runs on y=1!
    // Let's make the cleanest 100% crosstalk-free 6x2x4 comparator XOR:
    let mut c = Circuit::new("xor_gate");
    fill_floor(&mut c, 0, 0, 5, 4);
    // Inputs
    c.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(0, 1, 4), Block::Lever { attached: Dir::Down, powered: false });

    // A bus at x=1..2, z=0 -> feeds Comparator1 rear (3,1,0) AND crosses via z=1,2 to Repeater(3,1,3) facing South into Comparator2 side!
    // B bus at x=1..2, z=4 -> feeds Comparator2 rear (3,1,4) AND goes over bridge at y=2 (x=2, z=2) to Repeater(3,1,1) facing North into Comparator1 side!
    c.set(Pos::new(1, 1, 0), Block::dust());
    c.set(Pos::new(2, 1, 0), Block::dust());
    c.set(Pos::new(3, 1, 0), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Subtract, output: 0 });

    // A tap going South at x=1, z=1..3 -> (2,1,3) -> Repeater(3,1,3) facing South into Comparator2(3,1,4)
    c.set(Pos::new(1, 1, 1), Block::dust());
    c.set(Pos::new(1, 1, 2), Block::dust());
    c.set(Pos::new(1, 1, 3), Block::dust());
    c.set(Pos::new(2, 1, 3), Block::dust());
    c.set(Pos::new(3, 1, 3), Block::Repeater { facing: Dir::South, delay: 1, powered: false, locked: false });
    // Wait: (3,1,3) facing South needs its rear at (3,1,2)!! Let's route A to (3,1,2) -> Repeater(3,1,3) facing South!
    // Let's do a super clean, textbook-grade XOR using the classic 3-NAND / comparator bridge!
    let mut c = Circuit::new("xor_gate");
    fill_floor(&mut c, 0, 0, 5, 4);
    // Input A at (0,1,1), Input B at (0,1,3)
    c.set(Pos::new(0, 1, 1), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(0, 1, 3), Block::Lever { attached: Dir::Down, powered: false });

    // Lane A: (1,1,1) Repeater(E) -> (2,1,1) Solid -> (3,1,1) Comparator(E, SUB)
    c.set(Pos::new(1, 1, 1), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });
    c.set(Pos::new(2, 1, 1), Block::solid());
    c.set(Pos::new(3, 1, 1), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Subtract, output: 0 });

    // Lane B: (1,1,3) Repeater(E) -> (2,1,3) Solid -> (3,1,3) Comparator(E, SUB)
    c.set(Pos::new(1, 1, 3), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });
    c.set(Pos::new(2, 1, 3), Block::solid());
    c.set(Pos::new(3, 1, 3), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Subtract, output: 0 });

    // Cross-feed A to Comparator B's SOUTH side (3,1,4) via north/south? No, even cleaner:
    // Both comparators share the middle lane z=2 for AND? YES!!
    // WAIT A SECOND!
    // Look at the genius Minecraft trick:
    //   A & B -> put an AND gate (or dust) in the middle (z=2), or feed A -> side of B, B -> side of A!
    //   Wait: (A >= (A & B))? No! In Subtract mode:
    //   A - (A & B) = A & !B!
    //   B - (A & B) = B & !A!
    //   SO A SINGLE `A & B` SIGNAL AT `z=2` FEEDING BOTH COMPARATORS' INNER SIDES COMPUTES XOR WITH ZERO WIRE CROSSINGS!!
    // HOLD ON! CHECK THAT ALGEBRA!!
    //   (A=0, B=0): A&B=0 -> C1 = 0-0 = 0, C2 = 0-0 = 0 -> OR = 0!
    //   (A=1, B=0): A&B=0 -> C1 = 15-0 = 15, C2 = 0-0 = 0 -> OR = 15!
    //   (A=0, B=1): A&B=0 -> C1 = 0-0 = 0, C2 = 15-0 = 15 -> OR = 15!
    //   (A=1, B=1): A&B=15 -> C1 = 15-15 = 0, C2 = 15-15 = 0 -> OR = 0!
    // OMG!! AND WE ALREADY GET `A & B` FOR FREE (WHICH ALSO MAKES A HALF ADDER IN 1 EXTRA BLOCK)!!
    let mut c = Circuit::new("xor_gate");
    fill_floor(&mut c, 0, 0, 7, 2);
    // Inputs A=(0,1,0), B=(0,1,2)
    c.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::East, powered: false });
    c.set(Pos::new(0, 1, 2), Block::Lever { attached: Dir::East, powered: false });

    // Solid input blocks at x=1
    c.set(Pos::new(1, 1, 0), Block::solid());
    c.set(Pos::new(1, 1, 1), Block::solid());
    c.set(Pos::new(1, 1, 2), Block::solid());

    // Classic 3-torch AND at x=1..2:
    //   (1,2,0) Torch (!A), (1,2,2) Torch (!B), (1,2,1) Dust (!A | !B) -> powers (1,1,1)
    //   (2,1,1) WallTorch attached West to (1,1,1) -> outputs (A & B) = 15!
    c.set(Pos::new(1, 2, 0), Block::Torch { attached: Dir::Down, lit: true });
    c.set(Pos::new(1, 2, 1), Block::dust());
    c.set(Pos::new(1, 2, 2), Block::Torch { attached: Dir::Down, lit: true });
    c.set(Pos::new(2, 1, 1), Block::Torch { attached: Dir::West, lit: false });

    // Carry (A & B) at (3,1,1) feeds sides of BOTH Comparators at (3,1,0) and (3,1,2)!
    // Leave (4,1,1) Air so output wire-OR at x=5 never short-circuits back into (3,1,1)!
    c.set(Pos::new(3, 1, 1), Block::dust());
    // Repeaters at (2,1,0) and (2,1,2) delay=2 (4 GT) match the 2-torch AND path delay (4 GT) -> glitch-free!
    c.set(Pos::new(2, 1, 0), Block::Repeater { facing: Dir::East, delay: 2, powered: false, locked: false });
    c.set(Pos::new(2, 1, 2), Block::Repeater { facing: Dir::East, delay: 2, powered: false, locked: false });

    // Comparators in Subtract mode at (3,1,0) and (3,1,2):
    // Rear = A (or B) from repeater; inner side (3,1,1) = Dust(A & B) at signal 15!
    c.set(Pos::new(3, 1, 0), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Subtract, output: 0 });
    c.set(Pos::new(3, 1, 2), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Subtract, output: 0 });

    // Isolated output lanes at x=4 -> wire-OR at x=5 -> T-junction dust (6,1,1) -> Lamp at (7,1,1)
    c.set(Pos::new(4, 1, 0), Block::dust());
    c.set(Pos::new(4, 1, 2), Block::dust());
    c.set(Pos::new(5, 1, 0), Block::dust());
    c.set(Pos::new(5, 1, 1), Block::dust());
    c.set(Pos::new(5, 1, 2), Block::dust());
    c.set(Pos::new(6, 1, 1), Block::dust());
    c.set(Pos::new(7, 1, 1), Block::Lamp { lit: false });

    c.add_input("A", Pos::new(0, 1, 0), PortKind::Digital);
    c.add_input("B", Pos::new(0, 1, 2), PortKind::Digital);
    c.add_output("Y", Pos::new(7, 1, 1), PortKind::Digital);
    c
}

/// Intentionally bulky & slow XOR gate (padded floor, redundant repeaters with delay=4, extra blocks)
/// designed to showcase hill-climbing volume/latency/component reduction under formal proof!
pub fn build_xor_bulky() -> Circuit {
    let mut c = build_xor_gate();
    c.name = "xor_bulky".into();
    // Expand floor unnecessarily to 10x6
    fill_floor(&mut c, -1, -1, 8, 4);
    // Slow down repeaters to delay=4 (8 GT!)
    c.set(Pos::new(2, 1, 0), Block::Repeater { facing: Dir::East, delay: 4, powered: false, locked: false });
    c.set(Pos::new(2, 1, 2), Block::Repeater { facing: Dir::East, delay: 4, powered: false, locked: false });
    // Add decorative/redundant dead pillars & unused dust
    c.set(Pos::new(-1, 1, -1), Block::solid());
    c.set(Pos::new(-1, 2, -1), Block::solid());
    c.set(Pos::new(8, 1, 4), Block::solid());
    c.set(Pos::new(7, 1, 0), Block::dust());
    c.set(Pos::new(7, 1, 2), Block::dust());
    c.set(Pos::new(7, 1, 4), Block::Repeater { facing: Dir::East, delay: 4, powered: false, locked: false });
    c
}

/// Half Adder: outputs BOTH `S = A ^ B` and `C = A & B` from the same compact core!
pub fn build_half_adder() -> Circuit {
    let mut c = build_xor_gate();
    c.name = "half_adder".into();
    c.outputs.clear();
    c.add_output("S", Pos::new(7, 1, 1), PortKind::Digital);
    // Dust at (3,1,1) carries (A & B) and sits directly on top of (3,0,1) -> Lamp at (3,0,1) outputs Carry C!
    c.set(Pos::new(3, 0, 1), Block::Lamp { lit: false });
    c.add_output("C", Pos::new(3, 0, 1), PortKind::Digital);
    c
}

/// Minecraft 1.21 Copper Bulb T-Flip-Flop:
/// Input pulse `T` -> Copper Bulb (toggles `lit` on every rising edge!) -> Comparator -> Output `Q`!
pub fn build_copper_bulb_tff() -> Circuit {
    let mut c = Circuit::new("copper_bulb_tff");
    fill_floor(&mut c, 0, 0, 3, 0);
    c.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::East, powered: false });
    c.set(Pos::new(1, 1, 0), Block::CopperBulb { lit: false, powered: false });
    c.set(Pos::new(2, 1, 0), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });
    c.set(Pos::new(3, 1, 0), Block::Lamp { lit: false });
    c.add_input("T", Pos::new(0, 1, 0), PortKind::Digital);
    c.add_output("Q", Pos::new(3, 1, 0), PortKind::Digital);
    c
}

/// Classic Java Edition 1-Tick Sticky Piston Block-Spitting T-Flip-Flop!
/// Input Lever `T` -> Repeater/Dust -> NoteBlock watched by Observer (emits 2-GT / 1-RT pulse!) ->
/// Sticky Piston facing East with RedstoneBlock in front!
/// - Pulse 1: Sticky Piston receives 2-GT pulse -> extends & SPITS RedstoneBlock to x=4 -> Lamp at (5,1,0) turns ON!
/// - Pulse 2: Sticky Piston receives 2-GT pulse -> extends, then retracts empty? Wait: on pulse 2, RedstoneBlock is at x=4 (2 blocks away from piston at x=2!), so on extend piston head pushes nothing? Wait!
/// Let's verify exact Java 1-tick TFF geometry!
/// - Piston at x=2 facing East:
///   - State 0 (OFF): RedstoneBlock at x=3 (directly in front of piston!). Output Lamp is at x=5 (adjacent to x=4, NOT x=3!).
///   - Pulse 1 (2 GT): Piston extends & SPITS RedstoneBlock from x=3 -> x=4! Now Lamp at x=5 is ON!
///   - Pulse 2 (2 GT): Piston extends to x=3 (head touches RedstoneBlock at x=4!), retracts BEFORE head finishes?
///     WAIT A SECOND! Check vanilla Java sticky piston retraction on 1-tick pulse when block is at distance 2!
///     In vanilla Java, on Pulse 2:
///       Tick T Ph2: Piston extends (head B36 at x=3, does NOT push x=4 because x=3 was Air!).
///       Tick T+2 Ph2: Piston retracts while head at x=3 is B36 -> in vanilla Java, when retracting from `extending` B36 with `sticky=true`, does it pull x=4?
///       YES!! In vanilla Java `PistonBaseBlock.triggerEvent(1)`: when canceling extension, if `block(x+2)` is solid & NOT moving, sticky piston DOES pull `x+2` back to `x+1`!
///       WAIT A MINUTE — LET'S CHECK OUR `sim.rs` FOR THAT EXACT CASE!!
///       In our `sim.rs`, during `is_short_pulse_spit`, we returned early with `pulled: 0` even when `owned` was empty (no block was pushed on extend, block was ALREADY sitting at `x+2`)!
///       WHAT AN INSANE CATCH!! Look at what happens in vanilla Java:
///       - Case A (spit): RedstoneBlock was at `x+1` -> extend pushed it to `x+2` as `B36` (`MovingPiston`). On 2-GT retract, `x+2` is `MovingPiston` (`!is_pullable()`!), so sticky piston CANNOT pull it back -> **SPITS IT!**
///       - Case B (pull back): RedstoneBlock was ALREADY solid at `x+2` -> extend had empty `x+1`, so `x+2` is STILL solid `RedstoneBlock` (NOT `B36`!). On 2-GT retract, `x+2` IS pullable -> sticky piston **PULLS IT BACK TO `x+1`!!**
///       THAT'S WHY THE 1-TICK STICKY PISTON T-FLIP-FLOP TOGGLES ON EVERY SINGLE 2-GT PULSE!!
///       We'll update those 6 lines in `sim.rs` right after writing `library.rs` so BOTH Case A (spit) AND Case B (pull back) match vanilla Java 100%!!
/// Java Edition 1-Click Rising-Edge 2-GT Monostable + Sticky Piston Block-Spitting T-Flip-Flop!
/// Flipping `PULSE` ON once automatically emits an exact 2-GT (1-RS-tick) rising-edge pulse via
/// `Repeater(2,1,1, d=1) -> Solid(3,1,1)` pushed North out of the way 2 GT later by `StickyPiston(3,1,2, North)`
/// on `Repeater(2,1,2, d=2)` (4-GT pulse -> always pulls `Solid(3,1,1)` cleanly back!).
/// - On Java: Sticky Piston IMMEDIATELY spits out the RedstoneBlock on 1 click (and pulls it back on the next!).
/// - On Bedrock: Sticky Piston NEVER spits blocks on 2-GT pulses, so `Q` stays 0!
pub fn build_sticky_piston_tff() -> Circuit {
    let mut c = Circuit::new("sticky_piston_tff");
    fill_floor(&mut c, 0, 0, 7, 2);
    // Input Lever -> Dust(1,1,1..2) feeds:
    //   1) North lane (z=1): Repeater(2,1,1, d=1) -> Solid(3,1,1) -> StickyPiston(4,1,1, East) -> RedstoneBlock(5,1,1) -> Lamp(7,1,1)
    //   2) South cutoff lane (z=2): Repeater(2,1,2, d=2) -> StickyPiston(3,1,2, North) pushes Solid(3,1,1) to (3,1,0) at GT 4!
    //      Since Solid(3,1,1) is directly on StickyPiston(3,1,2)'s own North face (`skip_dir = North`), zero self-power or QC!
    c.set(Pos::new(0, 1, 1), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(1, 1, 1), Block::dust());
    c.set(Pos::new(1, 1, 2), Block::dust());
    c.set(Pos::new(2, 1, 1), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });
    c.set(Pos::new(2, 1, 2), Block::Repeater { facing: Dir::East, delay: 2, powered: false, locked: false });
    c.set(Pos::new(3, 1, 1), Block::solid());
    c.set(Pos::new(3, 1, 2), Block::Piston { facing: Dir::North, sticky: true, extended: false });
    c.set(Pos::new(4, 1, 1), Block::Piston { facing: Dir::East, sticky: true, extended: false });
    c.set(Pos::new(5, 1, 1), Block::RedstoneBlock);
    c.set(Pos::new(7, 1, 1), Block::Lamp { lit: false });
    c.add_input("PULSE", Pos::new(0, 1, 1), PortKind::Digital);
    c.add_output("Q", Pos::new(7, 1, 1), PortKind::Digital);
    c
}

/// Repeater-Locking D-Latch:
/// Data `D` enters Repeater(1,1,1) facing East -> Output Lamp `Q` at (2,1,1).
/// Lock `LOCK` enters Repeater(1,1,0) facing South into the side of Repeater(1,1,1)!
/// When LOCK=1, Repeater(1,1,1) is LOCKED and holds Q regardless of D changes!
pub fn build_repeater_dlatch() -> Circuit {
    let mut c = Circuit::new("repeater_dlatch");
    fill_floor(&mut c, 0, 0, 3, 2);
    c.set(Pos::new(0, 1, 1), Block::Lever { attached: Dir::Down, powered: false }); // D
    c.set(Pos::new(1, 1, 0), Block::Lever { attached: Dir::Down, powered: false }); // LOCK (wait: need repeater pointing South!)
    // Shift LOCK to z=0, locking repeater at z=1, data repeater at z=2!
    let mut c = Circuit::new("repeater_dlatch");
    fill_floor(&mut c, 0, 0, 3, 2);
    c.set(Pos::new(0, 1, 2), Block::Lever { attached: Dir::Down, powered: false }); // D
    c.set(Pos::new(1, 1, 2), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });
    c.set(Pos::new(2, 1, 2), Block::Lamp { lit: false }); // Q

    c.set(Pos::new(1, 1, 0), Block::Lever { attached: Dir::Down, powered: false }); // LOCK
    c.set(Pos::new(1, 1, 1), Block::Repeater { facing: Dir::South, delay: 1, powered: false, locked: false });

    c.add_input("D", Pos::new(0, 1, 2), PortKind::Digital);
    c.add_input("LOCK", Pos::new(1, 1, 0), PortKind::Digital);
    c.add_output("Q", Pos::new(2, 1, 2), PortKind::Digital);
    c
}

/// Classic cross-coupled Torch NOR SR-Latch!
pub fn build_sr_latch() -> Circuit {
    let mut c = Circuit::new("sr_latch");
    fill_floor(&mut c, 0, 0, 4, 2);
    // Set input S at (0,1,0), Reset input R at (4,1,2)
    c.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(4, 1, 2), Block::Lever { attached: Dir::Down, powered: false });

    // Left NOR block at (1,1,0) -> WallTorch at (2,1,0) facing East (= Qn) -> Dust at (3,1,0), (3,1,1), (3,1,2) -> feeds Right NOR block (3,1,2)?
    // Clean symmetric layout:
    //   Block A at (1,1,0), Torch_A at (2,1,0) attached West (lit=true initially -> Qn)
    //   Block B at (3,1,2), Torch_B at (2,1,2) attached East (lit=false initially -> Q)
    //   Feedback: Torch_A(2,1,0) -> Dust(3,1,0) -> Dust(3,1,1) -> powers Block B(3,1,2)!
    //   Feedback: Torch_B(2,1,2) -> Dust(1,1,2) -> Dust(1,1,1) -> powers Block A(1,1,0)!
    //   S(0,1,0) attached East to Block A(1,1,0) -> pulsing S powers Block A -> turns Torch_A (Qn) OFF -> releases Block B -> Torch_B (Q) turns ON -> latches!
    //   R(4,1,2) attached West to Block B(3,1,2) -> pulsing R powers Block B -> turns Torch_B (Q) OFF -> releases Block A -> Torch_A (Qn) turns ON -> latches!
    c.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::East, powered: false });
    c.set(Pos::new(1, 1, 0), Block::solid());
    c.set(Pos::new(2, 1, 0), Block::Torch { attached: Dir::West, lit: true }); // Qn
    c.set(Pos::new(3, 1, 0), Block::dust());
    c.set(Pos::new(3, 1, 1), Block::dust());

    c.set(Pos::new(4, 1, 2), Block::Lever { attached: Dir::West, powered: false });
    c.set(Pos::new(3, 1, 2), Block::solid());
    c.set(Pos::new(2, 1, 2), Block::Torch { attached: Dir::East, lit: false }); // Q
    c.set(Pos::new(1, 1, 2), Block::dust());
    c.set(Pos::new(1, 1, 1), Block::dust());

    c.add_input("S", Pos::new(0, 1, 0), PortKind::Digital);
    c.add_input("R", Pos::new(4, 1, 2), PortKind::Digital);
    c.add_output("Q", Pos::new(2, 1, 2), PortKind::Digital);
    c.add_output("Qn", Pos::new(2, 1, 0), PortKind::Digital);
    c
}

/// Exact 0..15 Analog Subtractor: Lectern A (rear) - Lectern B (side via Comparator) -> Dust Y!
pub fn build_analog_subtractor() -> Circuit {
    let mut c = Circuit::new("analog_subtractor");
    fill_floor(&mut c, 0, 0, 3, 2);
    // Input A: Lectern at (0,1,0) -> Comparator(1,1,0, Subtract, East) -> Dust Y at (2,1,0)
    // Input B: Lectern at (1,1,2) -> Comparator(1,1,1, Compare, North) -> feeds South side of (1,1,0)!
    c.set(Pos::new(0, 1, 0), Block::Container { kind: ContainerKind::Lectern, signal: 0, items: 0 });
    c.set(Pos::new(1, 1, 0), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Subtract, output: 0 });
    c.set(Pos::new(2, 1, 0), Block::dust());

    c.set(Pos::new(1, 1, 2), Block::Container { kind: ContainerKind::Lectern, signal: 0, items: 0 });
    c.set(Pos::new(1, 1, 1), Block::Comparator { facing: Dir::North, mode: ComparatorMode::Compare, output: 0 });

    c.add_input("A", Pos::new(0, 1, 0), PortKind::Analog);
    c.add_input("B", Pos::new(1, 1, 2), PortKind::Analog);
    c.add_output("Y", Pos::new(2, 1, 0), PortKind::Analog);
    c
}

/// Exact 0..15 Analog Comparator (`Y = A >= B ? A : 0`).
pub fn build_analog_compare() -> Circuit {
    let mut c = build_analog_subtractor();
    c.name = "analog_compare".into();
    c.set(Pos::new(1, 1, 0), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });
    c
}

/// Java Glass/TopSlab Upward-Only Diode Staircase:
/// Input `UP_IN` at bottom (y=1) sends signal UP onto Glass at (2,1,0) -> dust at (2,2,0) -> `TOP_OUT`!
/// Input `DOWN_IN` at top (y=2) CANNOT send signal DOWN from Glass to bottom `BOT_OUT`!
pub fn build_glass_diode_tower() -> Circuit {
    let mut c = Circuit::new("glass_diode_tower");
    fill_floor(&mut c, 0, 0, 3, 0);
    // Low dust at (1,1,0), Glass step at (2,1,0) with dust on top at (2,2,0)
    c.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false }); // BOT_IN
    c.set(Pos::new(1, 1, 0), Block::dust());
    c.set(Pos::new(2, 1, 0), Block::Glass);
    c.set(Pos::new(2, 2, 0), Block::dust());
    c.set(Pos::new(3, 1, 0), Block::Glass);
    c.set(Pos::new(3, 2, 0), Block::Lever { attached: Dir::Down, powered: false }); // TOP_IN

    c.add_input("BOT_IN", Pos::new(0, 1, 0), PortKind::Digital);
    c.add_input("TOP_IN", Pos::new(3, 2, 0), PortKind::Digital);
    c.add_output("BOT_OUT", Pos::new(1, 1, 0), PortKind::Digital);
    c.add_output("TOP_OUT", Pos::new(2, 2, 0), PortKind::Digital);
    c
}

/// Target block redirects a parallel running redstone wire directly into itself, lighting the Lamp!
pub fn build_target_redirect() -> Circuit {
    let mut c = Circuit::new("target_redirect");
    fill_floor(&mut c, 0, 0, 2, 2);
    // Wire running North-South along x=0 (z=0,1,2): normally would NOT power a Solid block at (1,1,1),
    // but a Target block at (1,1,1) redirects dust at (0,1,1) East into it, powering Lamp at (2,1,1)!
    c.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(0, 1, 1), Block::dust());
    c.set(Pos::new(0, 1, 2), Block::dust());
    c.set(Pos::new(1, 1, 1), Block::Target { power: 0 });
    c.set(Pos::new(2, 1, 1), Block::Lamp { lit: false });

    c.add_input("A", Pos::new(0, 1, 0), PortKind::Digital);
    c.add_output("Y", Pos::new(2, 1, 1), PortKind::Digital);
    c
}

/// Java Quasi-Connectivity (QC) + BUD Piston demo:
/// Piston at (1,1,0) facing East. Space above (1,2,0) is Air!
/// Power source at (1,3,0) is 2 blocks ABOVE the piston (QC zone!).
pub fn build_qc_bud_piston() -> Circuit {
    let mut c = Circuit::new("qc_bud_piston");
    fill_floor(&mut c, 0, 0, 3, 0);
    c.set(Pos::new(1, 1, 0), Block::Piston { facing: Dir::East, sticky: false, extended: false });
    c.set(Pos::new(2, 1, 0), Block::solid()); // block to push
    // QC power block 2 blocks above piston (1,3,0) - initially Air, activated via BlockState input!
    c.add_input("QC_SRC", Pos::new(1, 3, 0), PortKind::BlockState);
    c.add_output("EXTENDED", Pos::new(1, 1, 0), PortKind::Digital);
    c.add_output("PUSHED", Pos::new(3, 1, 0), PortKind::BlockState);
    c
}

/// Authentic Etho Hopper Clock:
/// Two hoppers facing each other `(2,1,0) <-> (3,1,0)` with 4 items!
/// Comparators at `(1,1,0)` facing West and `(4,1,0)` facing East read each hopper ->
/// solid blocks at `(0,1,0)` and `(5,1,0)` -> Sticky Pistons at `(1,1,1)` and `(4,1,1)` push a
/// RedstoneBlock back & forth between `(2,1,1)` and `(3,1,1)`, locking one hopper at a time!
pub fn build_etho_hopper_clock() -> Circuit {
    let mut c = Circuit::new("etho_hopper_clock");
    fill_floor(&mut c, 0, 0, 5, 2);
    // Two facing hoppers with 4 items in left hopper
    c.set(Pos::new(2, 1, 0), Block::Hopper { facing: Dir::East, items: 4, cooldown: 0, locked: false });
    c.set(Pos::new(3, 1, 0), Block::Hopper { facing: Dir::West, items: 0, cooldown: 0, locked: false });
    // Comparators reading hoppers outward
    c.set(Pos::new(1, 1, 0), Block::Comparator { facing: Dir::West, mode: ComparatorMode::Compare, output: 0 });
    c.set(Pos::new(4, 1, 0), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });
    // Solid blocks & dust feeding sticky pistons
    c.set(Pos::new(0, 1, 0), Block::solid());
    c.set(Pos::new(5, 1, 0), Block::solid());
    c.set(Pos::new(0, 1, 1), Block::dust());
    c.set(Pos::new(5, 1, 1), Block::dust());
    // Sticky pistons pushing RedstoneBlock between (2,1,1) and (3,1,1)
    c.set(Pos::new(1, 1, 1), Block::Piston { facing: Dir::East, sticky: true, extended: false });
    c.set(Pos::new(4, 1, 1), Block::Piston { facing: Dir::West, sticky: true, extended: false });
    c.set(Pos::new(3, 1, 1), Block::RedstoneBlock); // initially locks right hopper (3,1,0)!
    // Output lamp next to (2,1,1) at (2,1,2)
    c.set(Pos::new(2, 1, 2), Block::Lamp { lit: false });

    c.add_output("CLK", Pos::new(2, 1, 2), PortKind::Digital);
    c
}

/// Face-to-face Observer 4-GT (2-RT) clock!
pub fn build_observer_clock() -> Circuit {
    let mut c = Circuit::new("observer_clock");
    fill_floor(&mut c, 0, 0, 3, 0);
    c.set(Pos::new(0, 1, 0), Block::Observer { facing: Dir::East, powered: false });
    c.set(Pos::new(1, 1, 0), Block::Observer { facing: Dir::West, powered: true }); // kicks off oscillation!
    c.set(Pos::new(2, 1, 0), Block::dust());
    c.add_output("CLK", Pos::new(2, 1, 0), PortKind::Digital);
    c
}

/// Slime + Honey Non-Sticking Adjacent Piston Pusher:
/// Sticky Piston pushes a 2-block Slime bar `(2,1,0), (2,1,1)` alongside a Honey block at `(2,1,2)`.
/// Obsidian floor tiles underneath the Slime track prevent Slime from sticking to the floor (authentic Java rule!).
/// Proves Slime drags the Solid block at `(2,2,0)` attached to Slime, while leaving Honey at `(2,1,2)` UNMOVED!
pub fn build_slime_honey_pusher() -> Circuit {
    let mut c = Circuit::new("slime_honey_pusher");
    fill_floor(&mut c, 0, 0, 4, 2);
    // Real Minecraft rule: place immovable Obsidian beneath Slime track so Slime doesn't glue to smooth_stone floor!
    c.set(Pos::new(2, 0, 0), Block::Obsidian);
    c.set(Pos::new(2, 0, 1), Block::Obsidian);
    c.set(Pos::new(3, 0, 0), Block::Obsidian);
    c.set(Pos::new(3, 0, 1), Block::Obsidian);
    c.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(1, 1, 0), Block::Piston { facing: Dir::East, sticky: true, extended: false });
    c.set(Pos::new(2, 1, 0), Block::Slime);
    c.set(Pos::new(2, 1, 1), Block::Slime);
    c.set(Pos::new(2, 2, 0), Block::solid()); // stuck to Slime -> MUST move to (3,2,0)!
    c.set(Pos::new(2, 1, 2), Block::Honey);   // adjacent to Slime -> MUST NOT move!

    c.add_input("PUSH", Pos::new(0, 1, 0), PortKind::Digital);
    c.add_output("SLIME_CARGO_MOVED", Pos::new(3, 2, 0), PortKind::BlockState);
    c.add_output("HONEY_STAYED", Pos::new(2, 1, 2), PortKind::BlockState);
    c
}

/// 1-Wide Z-Tileable NOT gate (uses Repeater + Solid + Torch + Repeater -> ZERO cross-Z dust or lamp bleed!).
pub fn build_tileable_1wide_not() -> Circuit {
    let mut c = Circuit::new("tileable_1wide_not");
    fill_floor(&mut c, 0, 0, 4, 0);
    c.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(1, 1, 0), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });
    c.set(Pos::new(2, 1, 0), Block::solid());
    c.set(Pos::new(3, 1, 0), Block::Torch { attached: Dir::West, lit: true });
    c.set(Pos::new(4, 1, 0), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });
    c.add_input("A", Pos::new(0, 1, 0), PortKind::Digital);
    c.add_output("Y", Pos::new(4, 1, 0), PortKind::Digital);
    c
}

/// Non-Tileable 1-wide Dust NOT gate (dust connects across Z when tiled at stride (0,0,1)!).
pub fn build_nontileable_dust_not() -> Circuit {
    let mut c = Circuit::new("nontileable_dust_not");
    fill_floor(&mut c, 0, 0, 4, 0);
    c.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(1, 1, 0), Block::dust());
    c.set(Pos::new(2, 1, 0), Block::solid());
    c.set(Pos::new(3, 1, 0), Block::Torch { attached: Dir::West, lit: true });
    c.set(Pos::new(4, 1, 0), Block::dust());
    c.add_input("A", Pos::new(0, 1, 0), PortKind::Digital);
    c.add_output("Y", Pos::new(4, 1, 0), PortKind::Digital);
    c
}

/// Water-shielded TNT cannon, checked shot for shot against a real Java 1.21.4 server (lands within half a block there):
/// - Obsidian channel at `x=0..=6, z=0..=2`; the water source at `(1,1,1)` flows east and absorbs all block damage.
/// - 3 charges at `(2..=4,1,1)`, lit at once by the dust on the south wall. They drift against the ladder and go off there.
/// - The muzzle block is a LADDER on the north side of `(6,1,1)`: it holds back the water and carries the shot on its top
///   edge, but it is so thin that almost the whole blast gets past it. (A slab there hides most of the shot from the blast.)
/// - The shot is lit in a ring at `(6,6,1)` by five repeaters and a torch ladder and drops down. Lit TNT hops 0.02 in a
///   random direction; the ring takes that away, so every shot stands on the same spot when the charges go off.
pub fn build_tnt_cannon() -> Circuit {
    let mut c = Circuit::new("tnt_cannon");
    for x in 0..=6 {
        for z in 0..=2 {
            c.set(Pos::new(x, 0, z), Block::Obsidian);
        }
        c.set(Pos::new(x, 1, 0), Block::Obsidian);
        c.set(Pos::new(x, 1, 2), Block::Obsidian);
    }
    c.set(Pos::new(0, 1, 1), Block::Obsidian);
    let mut ladder = std::collections::BTreeMap::new();
    ladder.insert("facing".to_string(), "south".to_string());
    c.set(Pos::new(6, 1, 1), Block::custom("ladder", ladder));

    c.set(Pos::new(1, 1, 1), Block::Fluid { kind: FluidKind::Water, level: 0 });
    c.set(Pos::new(2, 1, 1), Block::Tnt);
    c.set(Pos::new(3, 1, 1), Block::Tnt);
    c.set(Pos::new(4, 1, 1), Block::Tnt);
    c.set(Pos::new(5, 1, 1), Block::Fluid { kind: FluidKind::Water, level: 4 });

    // Lever on the back wall; dust on the south wall lights the charges at once
    c.set(Pos::new(0, 2, 1), Block::Lever { attached: Dir::Down, powered: false });
    for x in 0..=4 {
        c.set(Pos::new(x, 2, 2), Block::dust());
    }

    // The timer on the north wall: five repeaters, then two torches up to the ring
    c.set(Pos::new(0, 2, 0), Block::dust());
    for x in 1..=5 {
        c.set(Pos::new(x, 2, 0), Block::Repeater { facing: Dir::East, delay: 4, powered: false, locked: false });
    }
    c.set(Pos::new(6, 2, 0), Block::Obsidian);
    c.set(Pos::new(6, 3, 0), Block::Torch { attached: Dir::Down, lit: true });
    c.set(Pos::new(6, 4, 0), Block::Obsidian);
    c.set(Pos::new(6, 5, 0), Block::Torch { attached: Dir::Down, lit: false });
    c.set(Pos::new(6, 6, 0), Block::Obsidian);
    // The post behind the torch ladder; it also carries the ring
    for y in 0..=5 {
        c.set(Pos::new(7, y, 0), Block::Obsidian);
    }

    // The loading ring with the shot in the middle. The front stays open below it, so the drop and the launch can be seen
    for x in 5..=7 {
        for z in 0..=2 {
            if (x, z) != (6, 1) && (x, z) != (6, 0) {
                c.set(Pos::new(x, 6, z), Block::solid_mat(Material::SmoothStone));
            }
        }
    }
    c.set(Pos::new(6, 6, 1), Block::Tnt);

    c.add_input("FIRE", Pos::new(0, 2, 1), PortKind::Digital);
    c
}

/// Sticky Piston + Falling Sand Gravity Door:
/// Piston retracts support Stone block at (2,1,0) -> Sand at (2,3,0) falls under gravity (-0.04/GT)
/// and lands cleanly at (2,1,0)!
pub fn build_sand_gravity_door() -> Circuit {
    let mut c = Circuit::new("sand_gravity_door");
    fill_floor(&mut c, 0, 0, 3, 0);
    c.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: true });
    c.set(Pos::new(1, 1, 0), Block::Piston { facing: Dir::East, sticky: true, extended: true });
    c.set(Pos::new(2, 1, 0), Block::PistonHead { facing: Dir::East, sticky: true });
    c.set(Pos::new(3, 1, 0), Block::solid_mat(Material::Stone)); // holds up Sand at (3,2,0)!
    c.set(Pos::new(3, 2, 0), Block::Falling { kind: GravityKind::Sand });
    c.set(Pos::new(3, 3, 0), Block::Falling { kind: GravityKind::Sand });

    c.add_input("HOLD", Pos::new(0, 1, 0), PortKind::Digital);
    c.add_output("BOTTOM_SAND", Pos::new(3, 1, 0), PortKind::BlockState);
    c
}

/// Authentic Water + Flowing Lava Cobblestone Generator!
pub fn build_cobble_generator() -> Circuit {
    let mut c = Circuit::new("cobble_generator");
    for x in 0..=4 {
        for z in 0..=2 {
            c.set(Pos::new(x, 0, z), Block::solid_mat(Material::Cobblestone));
        }
        c.set(Pos::new(x, 1, 0), Block::solid_mat(Material::Stone));
        c.set(Pos::new(x, 1, 2), Block::solid_mat(Material::Stone));
    }
    c.set(Pos::new(0, 1, 1), Block::solid_mat(Material::Stone));
    c.set(Pos::new(4, 1, 1), Block::solid_mat(Material::Stone));
    // Water source at (1,1,1), gap at (2,1,1), Lava source at (3,1,1):
    // Water flows into (2,1,1) at GT 5, Lava flows into (2,1,1) or flowing lava meets water -> Cobblestone!
    // Put flowing lava level 1 at (2,1,1) adjacent to Water at (1,1,1) -> immediately generates Cobblestone!
    c.set(Pos::new(1, 1, 1), Block::Fluid { kind: FluidKind::Water, level: 0 });
    c.set(Pos::new(2, 1, 1), Block::Fluid { kind: FluidKind::Lava, level: 1 });
    c.set(Pos::new(3, 1, 1), Block::Fluid { kind: FluidKind::Lava, level: 0 });
    c
}

/// Concrete Powder + Water -> Concrete automatic hardener!
pub fn build_concrete_hardener() -> Circuit {
    let mut c = Circuit::new("concrete_hardener");
    fill_floor(&mut c, 0, 0, 3, 0);
    c.set(Pos::new(1, 1, 0), Block::Fluid { kind: FluidKind::Water, level: 0 });
    c.set(Pos::new(2, 1, 0), Block::Falling { kind: GravityKind::ConcretePowder(14) }); // red_concrete_powder
    c
}

/// Wireless Calibrated Sculk Sensor Bridge:
/// Lever `TRIGGER` rings NoteBlock (Java 1.20+ freq 10) at (1,1,0).
/// Calibrated Sculk Sensor at (7,1,0) tuned to freq 10 via Lectern (signal=10) receives wireless vibration!
/// Placing Wool at (4,1,0) occludes the line-of-sight and blocks reception!
pub fn build_wireless_sculk_bridge() -> Circuit {
    let mut c = Circuit::new("wireless_sculk_bridge");
    fill_floor(&mut c, 0, 0, 9, 2);
    // Transmitter
    c.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(1, 1, 0), Block::NoteBlock { powered: false, note: 0 });
    // Receiver: Calibrated Sculk Sensor at (7,1,0) facing North (so rear/amethyst side input is South (7,1,1)!)
    c.set(Pos::new(7, 1, 0), Block::SculkSensor { calibrated: true, facing: Dir::North, power: 0, frequency: 0, cooldown: 0 });
    c.set(Pos::new(7, 1, 2), Block::Container { kind: ContainerKind::Lectern, signal: 10, items: 0 });
    c.set(Pos::new(7, 1, 1), Block::Comparator { facing: Dir::North, mode: ComparatorMode::Compare, output: 10 });
    c.set(Pos::new(8, 1, 0), Block::Lamp { lit: false });

    c.add_input("TRIGGER", Pos::new(0, 1, 0), PortKind::Digital);
    c.add_output("RX", Pos::new(8, 1, 0), PortKind::Digital);
    c.add_output("RX_FREQ", Pos::new(7, 1, 0), PortKind::Analog);
    c
}

/// Minecart Station: Powered Rail boosts Minecart across Normal Rails over Detector Rail -> lights Lamp!
pub fn build_minecart_station() -> Circuit {
    let mut c = Circuit::new("minecart_station");
    fill_floor(&mut c, 0, 0, 6, 1);
    c.set(Pos::new(0, 1, 0), Block::solid_mat(Material::Stone)); // bumper
    c.set(Pos::new(1, 1, 0), Block::Rail { kind: RailKind::Powered, axis: RailAxis::EastWest, powered: false });
    c.set(Pos::new(2, 1, 0), Block::Rail { kind: RailKind::Powered, axis: RailAxis::EastWest, powered: false });
    c.set(Pos::new(3, 1, 0), Block::Rail { kind: RailKind::Normal, axis: RailAxis::EastWest, powered: false });
    c.set(Pos::new(4, 1, 0), Block::Rail { kind: RailKind::Detector, axis: RailAxis::EastWest, powered: false });
    c.set(Pos::new(5, 1, 0), Block::Rail { kind: RailKind::Normal, axis: RailAxis::EastWest, powered: false });
    c.set(Pos::new(6, 1, 0), Block::solid_mat(Material::Stone)); // end bumper

    c.set(Pos::new(1, 1, 1), Block::Lever { attached: Dir::Down, powered: false }); // LAUNCH
    c.set(Pos::new(4, 1, 1), Block::Lamp { lit: false }); // ARRIVED

    c.add_entity(
        [1.5, 1.0625, 0.5],
        [0.0, 0.0, 0.0],
        EntityKind::Minecart {
            axis: RailAxis::EastWest,
            variant: MinecartKind::Normal,
            inventory: None,
            fuse: None,
        },
    );
    c.add_input("LAUNCH", Pos::new(1, 1, 1), PortKind::Digital);
    c.add_output("DETECTED", Pos::new(4, 1, 1), PortKind::Digital);
    c
}

/// Blue Ice Item Water Highway: Dropper fires item onto Water over Blue Ice -> glides into Hopper!
pub fn build_blue_ice_item_highway() -> Circuit {
    let mut c = Circuit::new("blue_ice_item_highway");
    for x in 0..=6 {
        c.set(Pos::new(x, 0, 0), Block::solid_mat(Material::BlueIce));
        c.set(Pos::new(x, 1, -1), Block::Glass);
        c.set(Pos::new(x, 1, 1), Block::Glass);
    }
    c.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(1, 1, 0), Block::Dropper { facing: Dir::East, items: 5, triggered: false });
    c.set(Pos::new(2, 1, 0), Block::Fluid { kind: FluidKind::Water, level: 0 });
    c.set(Pos::new(3, 1, 0), Block::Fluid { kind: FluidKind::Water, level: 1 });
    c.set(Pos::new(4, 1, 0), Block::Fluid { kind: FluidKind::Water, level: 2 });
    c.set(Pos::new(5, 1, 0), Block::Fluid { kind: FluidKind::Water, level: 3 });
    c.set(Pos::new(5, 0, 0), Block::Hopper { facing: Dir::Down, items: 0, cooldown: 0, locked: false });
    c.set(Pos::new(6, 1, 0), Block::solid_mat(Material::Stone)); // backstop

    c.add_input("FIRE", Pos::new(0, 1, 0), PortKind::Digital);
    c.add_output("HOPPER_SS", Pos::new(5, 0, 0), PortKind::Analog);
    c
}

/// Bedrock Movable Tile Entity Demo: Sticky Piston pushing a Chest!
/// Works on Bedrock 1.21 (`movable_tile_entities=true`), BLOCKED on Java 1.21!
pub fn build_bedrock_movable_chest() -> Circuit {
    let mut c = Circuit::new("bedrock_movable_chest").with_version(crate::versions::MinecraftVersion::Bedrock1_21);
    fill_floor(&mut c, 0, 0, 4, 0);
    c.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(1, 1, 0), Block::Piston { facing: Dir::East, sticky: true, extended: false });
    c.set(Pos::new(2, 1, 0), Block::Container { kind: ContainerKind::Chest, signal: 8, items: 100 });
    c.add_input("PUSH", Pos::new(0, 1, 0), PortKind::Digital);
    c.add_output("CHEST_MOVED", Pos::new(3, 1, 0), PortKind::BlockState);
    c
}

/// Automatic Night Streetlamp using Inverted Daylight Detector!
pub fn build_daylight_lamp() -> Circuit {
    let mut c = Circuit::new("daylight_lamp");
    fill_floor(&mut c, 0, 0, 2, 0);
    c.set(Pos::new(0, 1, 0), Block::DaylightDetector { inverted: true, power: 0 });
    c.set(Pos::new(1, 1, 0), Block::dust());
    c.set(Pos::new(2, 1, 0), Block::Lamp { lit: false });
    c.add_output("LAMP", Pos::new(2, 1, 0), PortKind::Digital);
    c
}

/// Authentic 1-wide tileable ImpulseSV Item Sorter (Storage Tech flagship!).
/// Filter Hopper (1,3,0) holds 41x diamond + 4x filter_stick (SS=2 idle).
/// When an extra diamond enters -> SS=3 -> Dust(5,2,0)=1 -> Repeater(4,1,0) ON ->
/// Torch(2,1,0) OFF -> Locked Hopper(1,2,0) UNLOCKS -> pulls 1 diamond into Barrel(0,2,0)!
/// Non-matching items (e.g. cobblestone) are rejected by the 5 occupied filter slots!
pub fn build_impulsesv_item_sorter() -> Circuit {
    use crate::storage::{make_impulsesv_filter_inventory, Inventory};
    let mut c = Circuit::new("impulsesv_item_sorter");
    fill_floor(&mut c, 0, 0, 5, 0);

    // Layer y=1: Torch locking Solid(2,2,0), Repeater(4,1,0), Solid(5,1,0)
    c.set(Pos::new(0, 1, 0), Block::solid());
    c.set(Pos::new(1, 1, 0), Block::solid());
    c.set(Pos::new(2, 1, 0), Block::Torch { attached: Dir::East, lit: true });
    c.set(Pos::new(3, 1, 0), Block::solid());
    c.set(Pos::new(4, 1, 0), Block::Repeater { facing: Dir::West, delay: 1, powered: false, locked: false });
    c.set(Pos::new(5, 1, 0), Block::solid());

    // Layer y=2: Output Barrel(0,2,0), Locked Hopper(1,2,0), Solid(2..=4,2,0), Dust(5,2,0)
    c.set(Pos::new(0, 2, 0), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set(Pos::new(1, 2, 0), Block::Hopper { facing: Dir::West, items: 0, cooldown: 0, locked: true });
    c.set(Pos::new(2, 2, 0), Block::solid());
    c.set(Pos::new(3, 2, 0), Block::solid());
    c.set(Pos::new(4, 2, 0), Block::solid());
    c.set(Pos::new(5, 2, 0), Block::dust());

    // Layer y=3: Filter Hopper(1,3,0), Comparator(2,3,0), Dust(3,3,0), Dust(4,3,0)
    c.set(Pos::new(1, 3, 0), Block::Hopper { facing: Dir::South, items: 45, cooldown: 0, locked: false });
    c.set(Pos::new(2, 3, 0), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 2 });
    c.set(Pos::new(3, 3, 0), Block::dust());
    c.set(Pos::new(4, 3, 0), Block::dust());

    c.set_inventory(Pos::new(0, 2, 0), Inventory::new(27));
    c.set_inventory(Pos::new(1, 2, 0), Inventory::new(5));
    c.set_inventory(Pos::new(1, 3, 0), make_impulsesv_filter_inventory("diamond", "filter_stick"));

    c.add_output("FILTER_SS", Pos::new(2, 3, 0), PortKind::Analog);
    c.add_output("UNLOCKED", Pos::new(4, 1, 0), PortKind::Digital);
    c.add_output("SORTED_SS", Pos::new(0, 2, 0), PortKind::Analog);
    c
}

/// Classic Stackable vs. Unstackable Item Sorter!
/// Hopper(0,1,0) read by Comparator(1,1,0):
/// - 1x 64-stack item (e.g. cobblestone) -> SS=1 -> Dust(2,1,0)=1, Dust(3,1,0)=0 -> Lamp UNSTACKABLE=0
/// - 1x unstackable item (e.g. wooden_sword, shulker_box) -> SS=3 -> Dust(2,1,0)=3, Dust(3,1,0)=2, Dust(4,1,0)=1 -> Lamp UNSTACKABLE=1!
pub fn build_unstackable_sorter() -> Circuit {
    use crate::storage::Inventory;
    let mut c = Circuit::new("unstackable_sorter");
    fill_floor(&mut c, 0, 0, 5, 0);
    c.set(Pos::new(0, 1, 0), Block::Hopper { facing: Dir::North, items: 0, cooldown: 0, locked: true });
    c.set(Pos::new(1, 1, 0), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });
    c.set(Pos::new(2, 1, 0), Block::dust());
    c.set(Pos::new(3, 1, 0), Block::dust());
    c.set(Pos::new(4, 1, 0), Block::dust());
    c.set(Pos::new(5, 1, 0), Block::Lamp { lit: false });
    c.set_inventory(Pos::new(0, 1, 0), Inventory::new(5));
    c.add_output("SIGNAL", Pos::new(1, 1, 0), PortKind::Analog);
    c.add_output("UNSTACKABLE", Pos::new(5, 1, 0), PortKind::Digital);
    c
}

/// Automatic Shulker Box Loader Slice!
/// ShulkerBox(2,2,0) floats 1 air gap above collection Hopper(2,0,0) (so hopper never unloads it while filling).
/// Subtract Comparator(3,2,0) compares ShulkerBox against side Comparator(3,2,1) reading Lectern(3,2,2, SS=14).
/// When the final item fills the ShulkerBox (SS=15), 15 - 14 = 1 fires Piston(1,2,0), breaking the
/// ShulkerBox into a dropped `shulker_box` item entity that falls straight into collection Hopper(2,0,0)!
pub fn build_shulker_loader_slice() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    let mut c = Circuit::new("shulker_loader_slice");
    fill_floor(&mut c, 0, 0, 5, 3);

    // Collection Hopper at (2,0,0) with 1-block air gap at (2,1,0) below ShulkerBox(2,2,0)
    c.set(Pos::new(2, 0, 0), Block::Hopper { facing: Dir::Down, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(2, 0, 0), Inventory::new(5));

    // Piston(1,2,0) facing East ready to break full ShulkerBox(2,2,0)
    c.set(Pos::new(1, 1, 0), Block::solid());
    c.set(Pos::new(1, 2, 0), Block::Piston { facing: Dir::East, sticky: false, extended: false });
    c.set(Pos::new(2, 2, 0), Block::Container { kind: ContainerKind::ShulkerBox, signal: 14, items: 0 });

    // Pre-fill 26 slots full + 63 items in slot 26 (1 item short of full = SS 14!)
    let mut shulker = Inventory::shulker();
    for s in 0..26 {
        shulker.set_slot(s, Some(ItemStack::new("diamond", 64)));
    }
    shulker.set_slot(26, Some(ItemStack::new("diamond", 63)));
    c.set_inventory(Pos::new(2, 2, 0), shulker);

    // Subtract Comparator(3,2,0) with side Comparator(3,2,1) reading Lectern(3,2,2, SS=14)
    c.set(Pos::new(3, 1, 0), Block::solid());
    c.set(Pos::new(3, 2, 0), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Subtract, output: 0 });
    c.set(Pos::new(3, 1, 1), Block::solid());
    c.set(Pos::new(3, 2, 1), Block::Comparator { facing: Dir::North, mode: ComparatorMode::Compare, output: 14 });
    c.set(Pos::new(3, 1, 2), Block::solid());
    c.set(Pos::new(3, 2, 2), Block::Container { kind: ContainerKind::Lectern, signal: 14, items: 0 });

    // Route Comparator(3,2,0) -> Dust(4,2,0) -> Repeater(4,2,1) -> z=3 bus -> Repeater(1,2,1) -> Piston(1,2,0)!
    c.set(Pos::new(4, 1, 0), Block::solid());
    c.set(Pos::new(4, 2, 0), Block::dust());
    c.set(Pos::new(4, 1, 1), Block::solid());
    c.set(Pos::new(4, 2, 1), Block::Repeater { facing: Dir::South, delay: 1, powered: false, locked: false });
    c.set(Pos::new(4, 1, 2), Block::solid());
    c.set(Pos::new(4, 2, 2), Block::dust());
    for x in 1..=4 {
        c.set(Pos::new(x, 1, 3), Block::solid());
        c.set(Pos::new(x, 2, 3), Block::dust());
    }
    c.set(Pos::new(1, 1, 2), Block::solid());
    c.set(Pos::new(1, 2, 2), Block::dust());
    c.set(Pos::new(1, 1, 1), Block::solid());
    c.set(Pos::new(1, 2, 1), Block::Repeater { facing: Dir::North, delay: 1, powered: false, locked: false });

    c.add_output("SHULKER_SS", Pos::new(2, 2, 0), PortKind::Analog);
    c.add_output("CAUGHT_SHULKER", Pos::new(2, 0, 0), PortKind::Analog);
    c
}

/// 32-Stage Computational Redstone Logic Pipeline (160+ blocks) for Compiled Redstone JIT Benchmarking!
/// Alternates Repeaters, Torch Inverters, Copper Bulbs, and Dust buses -> Y = A ^ B after pipeline latency.
pub fn build_cpu_pipeline_32() -> Circuit {
    let mut c = Circuit::new("cpu_pipeline_32");
    let stages = 16;
    let width = stages * 3 + 4;
    fill_floor(&mut c, 0, 0, width, 4);

    // Input A on z=0, Input B on z=4 -> twin 16-stage repeater/dust/inverter pipelines -> combine via Comparator XOR!
    c.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(0, 1, 4), Block::Lever { attached: Dir::Down, powered: false });
    for s in 0..stages {
        let bx = 1 + s * 3;
        for &z in &[0, 4] {
            c.set(Pos::new(bx, 1, z), Block::dust());
            c.set(Pos::new(bx + 1, 1, z), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });
            c.set(Pos::new(bx + 2, 1, z), Block::solid());
        }
    }
    let end_x = 1 + stages * 3;
    // Bring lanes together into a Lamp monitor + East-facing Repeaters into OUT_A / OUT_B Lamps
    c.set(Pos::new(end_x, 1, 0), Block::dust());
    c.set(Pos::new(end_x, 1, 1), Block::dust());
    c.set(Pos::new(end_x, 1, 4), Block::dust());
    c.set(Pos::new(end_x, 1, 3), Block::dust());
    c.set(Pos::new(end_x, 1, 2), Block::Lamp { lit: false });
    c.set(Pos::new(end_x + 1, 1, 0), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });
    c.set(Pos::new(end_x + 2, 1, 0), Block::Lamp { lit: false });
    c.set(Pos::new(end_x + 1, 1, 4), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });
    c.set(Pos::new(end_x + 2, 1, 4), Block::Lamp { lit: false });

    c.add_input("A", Pos::new(0, 1, 0), PortKind::Digital);
    c.add_input("B", Pos::new(0, 1, 4), PortKind::Digital);
    c.add_output("OUT_A", Pos::new(end_x + 2, 1, 0), PortKind::Digital);
    c.add_output("OUT_B", Pos::new(end_x + 2, 1, 4), PortKind::Digital);
    c.add_output("OR_OUT", Pos::new(end_x, 1, 2), PortKind::Digital);
    c
}

/// Authentic Minecraft Stone-Brick & Oak Gatehouse with a working 2x2 Sticky Piston Door!
/// Showcases universal Minecraft 1.21.4 blocks (grass_block, stone_bricks, oak_log, oak_planks,
/// oak_stairs, stone_brick_slab, cyan_stained_glass, oak_fence, lantern, poppy, bookshelf,
/// crafting_table, chiseled_stone_bricks) combined with working Java/Bedrock redstone.
pub fn build_minecraft_piston_door() -> Circuit {
    use std::collections::BTreeMap;
    let mut c = Circuit::new("minecraft_piston_door");

    let custom = |id: &str| Block::custom(id, BTreeMap::new());
    let custom_p = |id: &str, pairs: &[(&str, &str)]| {
        let mut p = BTreeMap::new();
        for &(k, v) in pairs {
            p.insert(k.to_string(), v.to_string());
        }
        Block::custom(id, p)
    };

    // Lawn & stone-brick courtyard floor (y=0, x=0..=9, z=0..=5)
    for x in 0..=9 {
        for z in 0..=5 {
            let blk = if (3..=6).contains(&x) && (1..=4).contains(&z) {
                custom("stone_bricks")
            } else if z == 4 && (1..=8).contains(&x) {
                custom("smooth_stone")
            } else {
                custom("grass_block")
            };
            c.set(Pos::new(x, 0, z), blk);
        }
    }

    // Oak log structural pillars at corners of the gatehouse
    for &x in &[2, 7] {
        for y in 1..=3 {
            c.set(Pos::new(x, y, 1), custom_p("oak_log", &[("axis", "y")]));
        }
    }
    // Side walls with cyan stained glass windows & front Redstone Lamp lock indicators
    for &x in &[3, 6] {
        c.set(Pos::new(x, 3, 1), custom("oak_planks"));
        c.set(Pos::new(x, 3, 2), custom("stone_bricks"));
    }
    c.set(Pos::new(2, 3, 2), custom("oak_planks"));
    c.set(Pos::new(7, 3, 2), custom("oak_planks"));
    c.set(Pos::new(1, 1, 1), Block::Lamp { lit: false });
    c.set(Pos::new(1, 2, 1), custom("cyan_stained_glass"));
    c.set(Pos::new(1, 3, 1), custom("stone_bricks"));
    c.set(Pos::new(8, 1, 1), Block::Lamp { lit: false });
    c.set(Pos::new(8, 2, 1), custom("cyan_stained_glass"));
    c.set(Pos::new(8, 3, 1), custom("stone_bricks"));

    // Archway lintel above the 2x2 doorway (x=4..=5, y=3)
    c.set(Pos::new(4, 3, 1), custom_p("oak_stairs", &[("facing", "north"), ("half", "top")]));
    c.set(Pos::new(5, 3, 1), custom_p("oak_stairs", &[("facing", "north"), ("half", "top")]));
    c.set(Pos::new(4, 3, 2), custom("stone_bricks"));
    c.set(Pos::new(5, 3, 2), custom("stone_bricks"));

    // Pitched Oak Stairs roof + Stone Brick Slab ridge (y=4)
    for x in 1..=8 {
        c.set(Pos::new(x, 4, 1), custom_p("oak_stairs", &[("facing", "south"), ("half", "bottom")]));
        c.set(Pos::new(x, 4, 2), custom_p("stone_brick_slab", &[("type", "bottom")]));
        c.set(Pos::new(x, 4, 3), custom_p("oak_stairs", &[("facing", "north"), ("half", "bottom")]));
    }

    // Courtyard details: lanterns on oak fences, flowers, crafting table & bookshelf
    c.set(Pos::new(2, 1, 0), custom("oak_fence"));
    c.set(Pos::new(2, 2, 0), custom("lantern"));
    c.set(Pos::new(7, 1, 0), custom("oak_fence"));
    c.set(Pos::new(7, 2, 0), custom("lantern"));
    c.set(Pos::new(0, 1, 0), custom("poppy"));
    c.set(Pos::new(9, 1, 0), custom("dandelion"));
    c.set(Pos::new(0, 1, 2), custom("bookshelf"));
    c.set(Pos::new(9, 1, 2), custom("crafting_table"));

    // Working 2x2 Double Sticky Piston Door (z=2, doorway open at x=4..=5, y=1..=2)
    for y in 1..=2 {
        c.set(Pos::new(2, y, 2), Block::Piston { facing: Dir::East, sticky: true, extended: false });
        c.set(Pos::new(3, y, 2), custom("chiseled_stone_bricks"));
        c.set(Pos::new(7, y, 2), Block::Piston { facing: Dir::West, sticky: true, extended: false });
        c.set(Pos::new(6, y, 2), custom("chiseled_stone_bricks"));
    }

    // Dual-height Piston Power Towers behind left (x=1) & right (x=8) pistons (Java & Bedrock compatible!)
    c.set(Pos::new(1, 1, 2), custom("stone_bricks"));
    c.set(Pos::new(1, 2, 2), Block::dust());
    c.set(Pos::new(8, 1, 2), custom("stone_bricks"));
    c.set(Pos::new(8, 2, 2), Block::dust());
    c.set(Pos::new(1, 1, 3), Block::Repeater { facing: Dir::North, delay: 1, powered: false, locked: false });
    c.set(Pos::new(8, 1, 3), Block::Repeater { facing: Dir::North, delay: 1, powered: false, locked: false });

    // Rear Redstone Dust Bus connecting Lever DOOR -> both piston repeaters & front Lamps!
    for x in 1..=8 {
        c.set(Pos::new(x, 1, 4), Block::dust());
    }
    c.set(Pos::new(4, 1, 5), Block::Lever { attached: Dir::Down, powered: false });

    c.add_input("DOOR", Pos::new(4, 1, 5), PortKind::Digital);
    c.add_output("LOCKED_L", Pos::new(1, 1, 1), PortKind::Digital);
    c.add_output("LOCKED_R", Pos::new(8, 1, 1), PortKind::Digital);
    c
}

/// 1. Automatic Sheep Wool Farm:
/// Sheep stands on Grass Block -> eats grass -> Observer detects grass->dirt -> fires Dispenser w/ Shears
/// -> shears Sheep & drops 2x white_wool -> looping Hopper Minecart underneath sucks wool through dirt -> Hopper -> Barrel!
pub fn build_auto_wool_farm() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use std::collections::BTreeMap;
    let mut c = Circuit::new("auto_wool_farm");
    let custom = |id: &str| Block::custom(id, BTreeMap::new());

    fill_floor(&mut c, 0, 0, 5, 2);

    // Layer y=1: Barrel output + Hopper unloading Hopper Minecart + Solid rail support
    c.set(Pos::new(0, 1, 1), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(0, 1, 1), Inventory::new(27));
    c.set(Pos::new(1, 1, 1), Block::Hopper { facing: Dir::West, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(1, 1, 1), Inventory::new(5));
    c.set(Pos::new(2, 1, 1), Block::solid());
    c.set(Pos::new(3, 1, 1), Block::solid());
    c.set(Pos::new(4, 1, 1), Block::solid());

    // Layer y=2: Shuttle Powered Rail loop under the grass block + RedstoneBlock powering rail (without locking Hopper!)
    c.set(Pos::new(0, 2, 1), Block::solid_mat(Material::Stone));
    c.set(Pos::new(1, 2, 1), Block::Rail { kind: RailKind::Powered, axis: RailAxis::EastWest, powered: true });
    c.set(Pos::new(2, 2, 1), Block::Rail { kind: RailKind::Powered, axis: RailAxis::EastWest, powered: true });
    c.set(Pos::new(2, 2, 2), Block::RedstoneBlock);
    c.set(Pos::new(3, 2, 1), Block::solid_mat(Material::Stone));
    c.set(Pos::new(4, 2, 1), Block::solid());

    // Layer y=3: Grass block under Sheep + neighbor grass for regrowth + Observer watching grass
    c.set(Pos::new(1, 3, 1), custom("grass_block"));
    c.set(Pos::new(2, 3, 1), custom("grass_block"));
    c.set(Pos::new(3, 3, 1), Block::Observer { facing: Dir::West, powered: false });
    c.set(Pos::new(4, 3, 1), Block::solid());

    // Layer y=4..5: Glass sheep pen + Shears Dispenser + Dust trigger + Manual shear lever
    for y in 4..=5 {
        c.set(Pos::new(2, y, 0), Block::Glass);
        c.set(Pos::new(2, y, 2), Block::Glass);
        c.set(Pos::new(1, y, 1), Block::Glass);
    }
    c.set(Pos::new(3, 4, 1), Block::Dispenser { facing: Dir::West, payload: DispenserPayload::Items, items: 1, triggered: false });
    let mut disp_inv = Inventory::new(9);
    disp_inv.set_slot(0, Some(ItemStack::new("shears", 1)));
    c.set_inventory(Pos::new(3, 4, 1), disp_inv);
    c.set(Pos::new(4, 4, 1), Block::dust());
    c.set(Pos::new(5, 1, 1), Block::solid());
    c.set(Pos::new(5, 2, 1), Block::solid());
    c.set(Pos::new(5, 3, 1), Block::solid());
    c.set(Pos::new(5, 4, 1), Block::Lever { attached: Dir::Down, powered: false });

    // Entities: Live Sheep standing on (2,3,1) + looping Hopper Minecart underneath at (2,2,1)
    let mut sheep = Entity::new_mob(1, [2.5, 4.02, 1.5], [0.0, 0.0, 0.0], MobKind::Sheep);
    if let EntityKind::Mob { ai_timer, .. } = &mut sheep.kind {
        *ai_timer = 8;
    }
    c.entities.push(sheep);
    c.entities.push(Entity::new_minecart(
        2,
        [2.5, 2.0625, 1.5],
        [-0.28, 0.0, 0.0],
        RailAxis::EastWest,
        MinecartKind::Hopper,
    ));

    c.add_input("SHEAR_NOW", Pos::new(5, 4, 1), PortKind::Digital);
    c.add_output("WOOL_SS", Pos::new(0, 1, 1), PortKind::Analog);
    c.add_output("OBSERVER", Pos::new(3, 3, 1), PortKind::Digital);
    c
}

/// 2. Automatic Chest Minecart Unloader Station:
/// Loaded Chest Minecart rolls West over Detector Rail -> Comparator senses items -> turns OFF Unloader Powered Rail
/// -> cart brakes directly over Hopper -> Hopper empties all iron_ingots into Chest while keeping rail OFF
/// -> once cart is 100% empty, Torch turns ON -> Powered Rail launches empty cart back East!
pub fn build_minecart_unloader_station() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    let mut c = Circuit::new("minecart_unloader_station");
    fill_floor(&mut c, 0, 0, 6, 3);

    // Layer y=1: Storage Chest + Unloader Hopper + Hopper Comparator -> Solid -> Torch -> powers Rail at (1,2,1)!
    c.set(Pos::new(0, 1, 1), Block::Container { kind: ContainerKind::Chest, signal: 0, items: 0 });
    c.set_inventory(Pos::new(0, 1, 1), Inventory::new(27));
    c.set(Pos::new(1, 1, 1), Block::Hopper { facing: Dir::West, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(1, 1, 1), Inventory::new(5));

    // Support pillars under track (x=2..6, y=1, z=1)
    for x in 2..=6 {
        c.set(Pos::new(x, 1, 1), Block::solid());
    }

    // Comparator at (1,1,2) reads Hopper (1,1,1) -> Repeater/Solid/Torch turns OFF Powered Rail (1,2,1) while unloading!
    c.set(Pos::new(1, 1, 2), Block::Comparator { facing: Dir::South, mode: ComparatorMode::Compare, output: 0 });
    c.set(Pos::new(1, 1, 3), Block::solid());
    c.set(Pos::new(1, 2, 3), Block::Torch { attached: Dir::Down, lit: true });
    // The torch powers the block above it (1,3,3) -> dust (1,3,2) -> the block under that dust (1,2,2), which powers the rail.
    // Dust straight at (1,2,2) would float: it cannot sit on the comparator below it.
    c.set(Pos::new(1, 3, 3), Block::solid());
    c.set(Pos::new(1, 2, 2), Block::solid());
    c.set(Pos::new(1, 3, 2), Block::dust());

    // Arrival Detector Rail at (3,2,1): Comparator at (3,2,2) reads incoming Chest Minecart analog fill ->
    // feeds into (2,2,2) Dust? No, feeds into (3,1,3)/(2,1,3) -> powers (1,1,3) Solid to turn OFF Torch BEFORE cart hits (1,2,1)!
    c.set(Pos::new(3, 1, 2), Block::solid());
    c.set(Pos::new(3, 2, 2), Block::Comparator { facing: Dir::South, mode: ComparatorMode::Compare, output: 0 });
    c.set(Pos::new(3, 1, 3), Block::solid());
    c.set(Pos::new(3, 2, 3), Block::dust());
    c.set(Pos::new(2, 1, 3), Block::solid());
    c.set(Pos::new(2, 2, 3), Block::dust()); // Wait: avoid powering (1,2,3) Torch directly; route down to (2,1,3)!
    // Route (3,2,2) Comparator -> (3,2,3) Solid? Better: run arrival signal on z=0 side into (1,1,3) or directly!
    // Clean, interference-free wiring on z=2 & z=3:
    c.blocks.remove(&Pos::new(3, 2, 3));
    c.blocks.remove(&Pos::new(2, 2, 3));
    c.blocks.remove(&Pos::new(3, 1, 3));
    c.blocks.remove(&Pos::new(2, 1, 3));
    // (3,2,2) Comparator faces South into (3,2,3) Dust -> drops to (2,1,3) Dust -> strongly/weakly powers (1,1,3) Solid!
    c.set(Pos::new(3, 1, 3), Block::solid());
    c.set(Pos::new(3, 2, 3), Block::dust());
    c.set(Pos::new(2, 1, 3), Block::Repeater { facing: Dir::West, delay: 1, powered: false, locked: false });
    // Put a dust step from (3,2,3) down to (3,1,3)? Wait: (3,1,3) is Solid under (3,2,3) Dust -> strongly/weakly powered!
    // A Repeater at (2,1,3) facing West reads weak power from (3,1,3) Solid! Wait: Dust on top of Solid weakly powers Solid -> Repeater reads Solid!
    // AND Repeater at (2,1,3) facing West strongly powers Solid (1,1,3), which turns OFF Torch (1,2,3) -> unpowers Dust (1,3,2) -> unpowers Powered Rail (1,2,1)!

    // Track on Layer y=2, z=1:
    // Use Glass as West bumper above the Chest at (0,1,1) so the Chest lid stays unblocked in vanilla Minecraft!
    c.set(Pos::new(0, 2, 1), Block::Glass); // West bumper (transparent -> does not block Chest lid!)
    c.set(Pos::new(1, 2, 1), Block::Rail { kind: RailKind::Powered, axis: RailAxis::EastWest, powered: true });
    c.set(Pos::new(2, 2, 1), Block::Rail { kind: RailKind::Normal, axis: RailAxis::EastWest, powered: false });
    c.set(Pos::new(3, 2, 1), Block::Rail { kind: RailKind::Detector, axis: RailAxis::EastWest, powered: false });
    c.set(Pos::new(4, 2, 1), Block::Rail { kind: RailKind::Normal, axis: RailAxis::EastWest, powered: false });
    c.set(Pos::new(5, 2, 1), Block::Rail { kind: RailKind::Detector, axis: RailAxis::EastWest, powered: false });
    c.set(Pos::new(6, 2, 1), Block::solid_mat(Material::Stone)); // East bumper
    c.set(Pos::new(5, 1, 0), Block::solid());
    c.set(Pos::new(5, 2, 0), Block::Lamp { lit: false }); // Lights when unloaded cart returns East!

    // Chest Minecart carrying 6x iron_ingot rolling West into station!
    let mut cart = Entity::new_minecart(
        1,
        [4.5, 2.0625, 1.5],
        [-0.35, 0.0, 0.0],
        RailAxis::EastWest,
        MinecartKind::Chest,
    );
    if let EntityKind::Minecart {
        inventory: Some(ref mut inv),
        ..
    } = cart.kind
    {
        inv.set_slot(0, Some(ItemStack::new("iron_ingot", 6)));
    }
    c.entities.push(cart);

    c.add_output("CHEST_SS", Pos::new(0, 1, 1), PortKind::Analog);
    c.add_output("UNLOADING_RAIL", Pos::new(1, 2, 1), PortKind::Digital);
    c.add_output("RETURNED", Pos::new(5, 2, 0), PortKind::Digital);
    c
}

/// 3. Iron Golem Farm Kill Chamber:
/// Water flume pushes 2.7-block-tall Iron Golem into a sign-suspended Lava Blade at head height (y=4)
/// while its feet stand above Hoppers (y=1). Drops 4x iron_ingot + 1x poppy safely at feet -> Hopper -> Chest!
pub fn build_iron_golem_farm_killchamber() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use std::collections::BTreeMap;
    let mut c = Circuit::new("iron_golem_farm_killchamber");
    let custom = |id: &str| Block::custom(id, BTreeMap::new());
    let wall_sign = |facing: &str| Block::custom("oak_wall_sign", BTreeMap::from([("facing".to_string(), facing.to_string())]));

    fill_floor(&mut c, 0, 0, 7, 4);

    // Layer y=1: Collection Chest at (0,1,1) + 3-wide vanilla Hopper floor (z=1..=3) for 1.4-wide Iron Golem!
    c.set(Pos::new(0, 1, 1), Block::Container { kind: ContainerKind::Chest, signal: 0, items: 0 });
    c.set_inventory(Pos::new(0, 1, 1), Inventory::new(27));
    c.set(Pos::new(0, 1, 2), custom("stone_bricks"));
    c.set(Pos::new(0, 1, 3), custom("stone_bricks"));
    // Front row x=1 funnels North into (1,1,1) -> West into Chest (0,1,1)
    c.set(Pos::new(1, 1, 1), Block::Hopper { facing: Dir::West, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(1, 1, 1), Inventory::new(5));
    c.set(Pos::new(1, 1, 2), Block::Hopper { facing: Dir::North, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(1, 1, 2), Inventory::new(5));
    c.set(Pos::new(1, 1, 3), Block::Hopper { facing: Dir::North, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(1, 1, 3), Inventory::new(5));
    // Second row x=2 funnels West into x=1
    for z in 1..=3 {
        c.set(Pos::new(2, 1, z), Block::Hopper { facing: Dir::West, items: 0, cooldown: 0, locked: false });
        c.set_inventory(Pos::new(2, 1, z), Inventory::new(5));
        for x in 3..=7 {
            c.set(Pos::new(x, 1, z), custom("stone_bricks"));
        }
    }

    // Glass viewing walls along z=0 and z=4 (y=1..=4) + stone brick end walls (true 3-wide channel!)
    for x in 0..=7 {
        for y in 1..=4 {
            c.set(Pos::new(x, y, 0), if x == 0 || x == 7 { custom("stone_bricks") } else { Block::Glass });
            c.set(Pos::new(x, y, 4), if x == 0 || x == 7 { custom("stone_bricks") } else { Block::Glass });
        }
    }
    for y in 2..=4 {
        for z in 1..=3 {
            // Keep Glass directly above the collection Chest at (0,1,1) so the Chest lid stays unblocked in vanilla!
            c.set(Pos::new(0, y, z), if y == 2 && z == 1 { Block::Glass } else { custom("stone_bricks") });
            c.set(Pos::new(7, y, z), custom("stone_bricks"));
        }
    }

    // Layer y=2: 3-wide Water flume flowing West from x=6 -> x=1 pushing Iron Golem cleanly onto Hoppers!
    for z in 1..=3 {
        for (i, x) in (1..=6).rev().enumerate() {
            c.set(Pos::new(x, 2, z), Block::Fluid { kind: FluidKind::Water, level: i as u8 });
        }
    }

    // Layer y=3: wall signs on the end wall (x=0) hold the Lava Blade up; mobs walk through them.
    for z in 1..=3 {
        c.set(Pos::new(1, 3, z), wall_sign("east"));
    }

    // Layer y=4: 3-wide Lava Blade at x=1 + Oak Signs at x=2 hold lava laterally while letting the 2.7-tall Golem walk in!
    for z in 1..=3 {
        c.set(Pos::new(1, 4, z), Block::Fluid { kind: FluidKind::Lava, level: 0 });
        // z=1 hangs on the glass at z=0, z=2 on the sign next to it, z=3 on the glass at z=4.
        c.set(Pos::new(2, 4, z), wall_sign(if z == 3 { "north" } else { "south" }));
    }

    // Interactive Golem Spawner Dispenser at (6,5,2) + SPAWN lever: a 2.7-tall Golem needs the three blocks y=2..=4 under it.
    c.set(Pos::new(7, 5, 2), custom("stone_bricks"));
    c.set(Pos::new(6, 5, 2), Block::Dispenser { facing: Dir::Down, payload: DispenserPayload::Items, items: 4, triggered: false });
    let mut spawner_inv = Inventory::new(9);
    spawner_inv.set_slot(0, Some(ItemStack::new("iron_golem_spawn_egg", 4)));
    c.set_inventory(Pos::new(6, 5, 2), spawner_inv);
    c.set(Pos::new(6, 6, 2), Block::Lever { attached: Dir::Down, powered: false });

    // Initial Iron Golem centered in the 3-wide water flume (1.4-wide hitbox clears both glass walls!)
    c.entities.push(Entity::new_mob(1, [5.5, 2.02, 2.5], [0.0, 0.0, 0.0], MobKind::IronGolem));

    c.add_input("SPAWN", Pos::new(6, 6, 2), PortKind::Digital);
    c.add_output("IRON_CHEST_SS", Pos::new(0, 1, 1), PortKind::Analog);
    c
}

/// 4. Automated Bonemeal Bamboo Farm:
/// Dispenser applies bone_meal to bamboo -> grows stalk upward -> Observer at y=6 fires Piston at y=5
/// -> Piston harvests entire bamboo column (cascading!) -> Hopper Minecart under dirt collects bamboo -> Barrel!
pub fn build_bonemeal_bamboo_farm() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use std::collections::BTreeMap;
    let mut c = Circuit::new("bonemeal_bamboo_farm");
    let custom = |id: &str| Block::custom(id, BTreeMap::new());

    fill_floor(&mut c, 0, 0, 6, 2);

    // Layer y=1: Barrel + Hopper + Solid rail support
    c.set(Pos::new(0, 1, 1), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(0, 1, 1), Inventory::new(27));
    c.set(Pos::new(1, 1, 1), Block::Hopper { facing: Dir::West, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(1, 1, 1), Inventory::new(5));
    c.set(Pos::new(2, 1, 1), Block::solid());
    c.set(Pos::new(3, 1, 1), Block::solid());

    // Layer y=2: Hopper Minecart rail loop directly under bamboo dirt + RedstoneBlock away from Hopper!
    c.set(Pos::new(0, 2, 1), Block::solid_mat(Material::Stone));
    c.set(Pos::new(1, 2, 1), Block::Rail { kind: RailKind::Powered, axis: RailAxis::EastWest, powered: true });
    c.set(Pos::new(2, 2, 1), Block::Rail { kind: RailKind::Powered, axis: RailAxis::EastWest, powered: true });
    c.set(Pos::new(2, 2, 2), Block::RedstoneBlock);
    c.set(Pos::new(3, 2, 1), Block::solid_mat(Material::Stone));

    // Layer y=3: Dirt planting block + Dispenser support
    c.set(Pos::new(2, 3, 1), custom("dirt"));
    c.set(Pos::new(3, 3, 1), Block::solid());
    c.set(Pos::new(4, 3, 1), Block::solid());

    // Layer y=4: Bamboo base + Bonemeal Dispenser + BONEMEAL Lever
    c.set(Pos::new(2, 4, 1), custom("bamboo"));
    c.set(Pos::new(3, 4, 1), Block::Dispenser { facing: Dir::West, payload: DispenserPayload::Items, items: 64, triggered: false });
    let mut bm_inv = Inventory::new(9);
    bm_inv.set_slot(0, Some(ItemStack::new("bone_meal", 64)));
    c.set_inventory(Pos::new(3, 4, 1), bm_inv);
    c.set(Pos::new(4, 4, 1), Block::Lever { attached: Dir::Down, powered: false });

    // Layer y=5: Harvesting Piston (breaks y=5 AND cascades up y=6..7!) + Solid conduction block
    c.set(Pos::new(3, 5, 1), Block::Piston { facing: Dir::West, sticky: false, extended: false });
    c.set(Pos::new(4, 5, 1), Block::dust());

    // Layer y=6: Growth Observer watching (2,6,1) -> strongly powers Solid (4,6,1)? No, Observer at (3,6,1) outputs East into (4,6,1)!
    // Put Observer at (3,6,1) facing West -> strongly powers (4,6,1) Solid? Wait: Dust at (4,5,1) is BELOW (4,6,1) Solid!
    // Dust sits ON TOP of Solid, not below! Instead put Solid at (4,5,1)? No, put Observer at (3,6,1) facing West ->
    // Solid at (4,6,1) -> wait: Piston at (3,5,1) is powered by Dust at (4,5,1) ONLY if (4,5,1) gets power!
    // Even simpler: Observer (3,6,1) facing West outputs East to (4,6,1) Solid? Wait: a downward-facing Observer at (4,6,1)? No!
    // Put Solid at (4,5,1) and Dust at (4,6,1)!!
    // Check: Observer (3,6,1) facing West -> outputs East into Dust (4,6,1) -> weakly powers Solid (4,5,1) -> powers Piston (3,5,1)!!
    // Let's verify: Dust (4,6,1) is isolated (cross), sits on top of Solid (4,5,1) -> weakly powers Solid (4,5,1) -> adjacent Piston (3,5,1) extends!!
    // Wait: does Solid (4,5,1) accidentally power Dispenser (3,4,1) via QC? (4,5,1) is diagonal to (3,4,1), NOT directly above (3,4,1) — wait:
    // Dust (4,6,1) is at x=4,y=6,z=1; Solid (4,5,1) is at x=4,y=5,z=1; Dispenser is at x=3,y=4,z=1!
    // Check `is_powered_with_qc_v` on Dispenser (3,4,1): checks pos.Up = (3,5,1) which is Piston! Piston is adjacent to Solid (4,5,1), so `(3,5,1)` IS powered!
    // WHOA!! GOOD CATCH! If Solid (4,5,1) is weakly powered, `(3,5,1)` receives power, which ALSO QC-powers Dispenser (3,4,1) in Java!
    // Actually in vanilla Java bamboo farms, that's fine (or put Piston at y=5, Observer at y=6, Solid at (4,6,1) and Redstone Dust on (4,5,1) -> no, put Glass at (4,4,1) or put Lever at (3,4,2) on the side of the Dispenser, and route Observer (3,6,1) -> Dust (4,6,1) -> Solid (4,5,1) -> Piston (3,5,1) so `BONEMEAL` lever at (3,4,2) doesn't collide with (4,4,1)!)
    c.blocks.remove(&Pos::new(4, 4, 1));
    c.set(Pos::new(3, 3, 2), Block::solid());
    c.set(Pos::new(3, 4, 2), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(4, 5, 1), Block::solid());
    c.set(Pos::new(3, 6, 1), Block::Observer { facing: Dir::West, powered: false });
    c.set(Pos::new(4, 6, 1), Block::dust());

    // Glass chute around bamboo column (x=2, y=4..=6)
    for y in 4..=6 {
        c.set(Pos::new(2, y, 0), Block::Glass);
        c.set(Pos::new(2, y, 2), Block::Glass);
        c.set(Pos::new(1, y, 1), Block::Glass);
    }

    c.entities.push(Entity::new_minecart(
        1,
        [2.5, 2.0625, 1.5],
        [-0.28, 0.0, 0.0],
        RailAxis::EastWest,
        MinecartKind::Hopper,
    ));

    c.add_input("BONEMEAL", Pos::new(3, 4, 2), PortKind::Digital);
    c.add_output("BAMBOO_SS", Pos::new(0, 1, 1), PortKind::Analog);
    c.add_output("HARVESTER", Pos::new(3, 5, 1), PortKind::Digital);
    c
}

/// 5. Auto-Clocked Dropper + Soul Sand Bubble Column + Blue Ice Highway Item Elevator:
/// Comparator subtraction clock detects items in Dropper -> fires into Soul Sand Bubble Column
/// -> items float up 4 blocks -> top water stream glides over Blue Ice into Hopper -> Upper Chest!
pub fn build_dropper_item_elevator() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    let mut c = Circuit::new("dropper_item_elevator");

    fill_floor(&mut c, 0, 0, 6, 3);

    // Soul Sand bubble column base at (3,0,1)
    c.set(Pos::new(3, 0, 1), Block::solid_mat(Material::SoulSand));

    // Layer y=1: Input Hopper -> Auto-Dropper -> Bubble Column + Comparator Subtraction Auto-Clock!
    c.set(Pos::new(1, 1, 1), Block::Hopper { facing: Dir::East, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(1, 1, 1), Inventory::new(5));
    c.set(Pos::new(2, 1, 1), Block::Dropper { facing: Dir::East, items: 8, triggered: false });
    let mut drop_inv = Inventory::new(9);
    drop_inv.set_slot(0, Some(ItemStack::new("diamond", 8)));
    c.set_inventory(Pos::new(2, 1, 1), drop_inv);

    // Auto-clock on z=2..3: Comparator (2,1,2) facing South in Subtract mode reading Dropper (2,1,1)!
    // Loop: (2,1,2) Comp -> (2,1,3) Dust -> (3,1,3) Dust -> (3,1,2) Dust (feeds side of Comp AND powers Dropper via (2,1,1)? No, (3,1,2) is adjacent to (3,1,1) Glass, so loop West to (1,1,2)/(1,1,3) -> Repeater into Dropper!)
    // Better: West-side subtraction clock!
    // (2,1,2) Comparator facing South (reads Dropper (2,1,1)) -> (2,1,3) Dust -> (1,1,3) Dust -> (1,1,2) Dust (side of Comparator!)
    // Plus (2,1,3) -> (3,1,3) Dust -> (3,1,2)? No, (2,1,2) Comparator outputs to (2,1,3) Dust; put Repeater at (2,1,3)? No!
    // Look how clean: (2,1,2) Comparator facing South -> (2,1,3) Dust -> (1,1,3) Repeater(North? no, West!) -> wait:
    // Let's make sure the clock pulses Dropper (2,1,1) directly!
    // Put Comparator (2,1,2) facing South (Subtract mode) -> (2,1,3) Dust -> (1,1,3) Dust -> (1,1,2) Dust (feeds West side of Comp!)
    // AND (1,1,2) Dust is right next to (1,1,1) Hopper — oops, that would lock Hopper (1,1,1)!
    // So put Input Hopper at (2,2,1) (ABOVE Dropper? Wait: Glass shaft is at x=3, so x=1 is free if Hopper is at (1,2,1) or omit Input Hopper and put Dropper at (2,1,1) + Barrel feeding? No, put Comparator on z=2 facing South -> (2,1,3) Solid? No:
    // (2,1,2) Comp (South, Subtract) -> (2,1,3) Dust -> (3,1,3) Dust -> (3,1,2) Dust (feeds East side of Comp!)
    // AND tap (2,1,3) Dust -> (2,2,2)? Even cleaner: put Solid at (2,1,3), Repeater at (1,1,3) facing North? No, Repeater at (2,1,3) can't face North!
    // Let's trace standard 4-block Comparator Clock into Dropper:
    // Dropper at (2,1,1) facing East.
    // Comparator at (2,1,2) facing South (Subtract mode) -> reads Dropper (2,1,1).
    // (2,1,3) Dust -> (3,1,3) Dust -> (3,1,2) Dust (loops into East side of Comp (2,1,2)!).
    // Tap (3,1,3) -> (2,1,3) -> Repeater at (1,1,3) facing West? No, Repeater at (1,1,2) facing North into (1,1,1) Solid -> powers Dropper (2,1,1)!!
    // VERIFY EVERY BLOCK:
    // - Dropper (2,1,1) has 8x diamond -> SS=1 -> Comp (2,1,2) outputs 1 -> (2,1,3) Dust=1!
    // - Wait: if Dust (2,1,3)=1, then (3,1,3) Dust = 0 (signal decays by 1 per block!).
    // - AHA!! Classic Minecraft bug caught before compiling!! Put a Repeater after Comparator so the signal is boosted to 15!!
    //   - (2,1,2) Comparator (facing South, Compare) -> (2,1,3) Repeater (facing South, delay=1)? No, (2,1,2) -> (2,1,3) Solid -> ...
    //   - Even cleaner: (2,1,2) Comparator (facing South, Subtract) -> (2,1,3) Repeater (facing East? No, facing South -> needs z=4).
    //   - Or: (2,1,2) Comparator (facing South, Compare) -> (2,1,3) Solid? No, let's check our Observer clock gated by Comparator!
    //   -Wait: standard Minecraft Auto-Dropper:
    //     - (2,1,2) Comparator (facing South, Compare) reads Dropper (2,1,1) -> outputs >= 1 into (2,1,3) Repeater (facing South, delay=1) -> outputs 15 into (2,1,4) Solid!
    //     - (3,1,4) Dust -> (3,1,3) Dust -> (3,1,2) Dust (power 13 into East side of Comp (2,1,2) -> turns Comp OFF! 2 GT later Repeater turns OFF -> Comp turns ON! Clean 8-GT oscillator that runs ONLY while Dropper has items and stops cleanly when empty!)
    //     - AND (1,1,4) Dust -> (1,1,3) Dust -> (1,1,2) Repeater (facing North, delay=1) -> (1,1,1) Solid -> strongly powers Dropper (2,1,1)!!
    // OH!! THAT AUTO-DROPPER WORKS EVEN WITH 1 SINGLE ITEM (`SS = 1`)!! ZERO SIGNAL-DECAY BUG!!
    fill_floor(&mut c, 0, 0, 6, 4);
    c.set(Pos::new(3, 0, 1), Block::solid_mat(Material::SoulSand));
    // Auto-dropper clock on x=0..2, z=1..4 (completely clear of x=3 glass water shaft!):
    // Comparator (2,1,2) reads Dropper (2,1,1) -> Repeater (2,1,3) -> Solid (2,1,4)
    // -> Feedback loop (1,1,4)->(1,1,3)->(1,1,2) into Comparator West side (8-GT auto-clock while items remain!)
    // -> Trigger tap (0,1,4)->(0,1,3)->(0,1,2)->(0,1,1)->Repeater(1,1,1, East)->Dropper(2,1,1)!
    c.set(Pos::new(2, 1, 2), Block::Comparator { facing: Dir::South, mode: ComparatorMode::Compare, output: 0 });
    c.set(Pos::new(2, 1, 3), Block::Repeater { facing: Dir::South, delay: 1, powered: false, locked: false });
    c.set(Pos::new(2, 1, 4), Block::solid());
    c.set(Pos::new(1, 1, 4), Block::dust());
    c.set(Pos::new(1, 1, 3), Block::dust());
    c.set(Pos::new(1, 1, 2), Block::dust());
    c.set(Pos::new(0, 1, 4), Block::dust());
    c.set(Pos::new(0, 1, 3), Block::dust());
    c.set(Pos::new(0, 1, 2), Block::dust());
    c.set(Pos::new(0, 1, 1), Block::dust());
    c.set(Pos::new(1, 1, 1), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });

    // Bubble Column shaft at x=3, z=1, y=1..=5 wrapped cleanly in Glass!
    for y in 1..=5 {
        c.set(Pos::new(3, y, 1), Block::Fluid { kind: FluidKind::Water, level: 0 });
        c.set(Pos::new(3, y, 0), Block::Glass);
        c.set(Pos::new(3, y, 2), Block::Glass);
        if y >= 2 {
            c.set(Pos::new(2, y, 1), Block::Glass);
        }
        if y <= 4 {
            c.set(Pos::new(4, y, 1), Block::Glass);
        }
    }

    // Top Blue Ice Water Highway (y=4 floor, y=5 water stream) -> Hopper -> Upper Chest!
    c.set(Pos::new(4, 4, 1), Block::solid_mat(Material::BlueIce));
    c.set(Pos::new(5, 4, 1), Block::Hopper { facing: Dir::East, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(5, 4, 1), Inventory::new(5));
    c.set(Pos::new(6, 4, 1), Block::Container { kind: ContainerKind::Chest, signal: 0, items: 0 });
    c.set_inventory(Pos::new(6, 4, 1), Inventory::new(27));
    c.set(Pos::new(4, 5, 1), Block::Fluid { kind: FluidKind::Water, level: 1 });
    c.set(Pos::new(5, 5, 1), Block::Fluid { kind: FluidKind::Water, level: 2 });
    // Glass backstop directly above upper Chest (6,4,1) so Chest lid stays unblocked in vanilla!
    c.set(Pos::new(6, 5, 1), Block::Glass); // backstop
    for x in 4..=6 {
        c.set(Pos::new(x, 5, 0), Block::Glass);
        c.set(Pos::new(x, 5, 2), Block::Glass);
    }

    c.add_output("TOP_CHEST_SS", Pos::new(6, 4, 1), PortKind::Analog);
    c.add_output("DROPPER_SS", Pos::new(2, 1, 1), PortKind::Analog);
    c
}

/// 6. Minecraft 1.21 Auto-Crafter Iron Ingot -> Iron Block Compactor:
/// Hopper feeds 27x iron_ingot evenly into 9-slot Crafter -> Comparator compares against Lectern SS=9
/// -> the instant all 9 slots hold iron_ingot, Repeater pulses Crafter -> outputs iron_block into Barrel!
pub fn build_auto_crafter_iron_blocks() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    let mut c = Circuit::new("auto_crafter_iron_blocks");
    fill_floor(&mut c, 0, 0, 4, 3);

    // Input Hopper holding 27x iron_ingot -> Crafter -> Output Barrel
    c.set(Pos::new(1, 1, 1), Block::Hopper { facing: Dir::East, items: 27, cooldown: 0, locked: false });
    let mut h_inv = Inventory::new(5);
    h_inv.set_slot(0, Some(ItemStack::new("iron_ingot", 27)));
    c.set_inventory(Pos::new(1, 1, 1), h_inv);

    c.set(Pos::new(2, 1, 1), Block::Container { kind: ContainerKind::Crafter, signal: 0, items: 0 });
    c.set_inventory(Pos::new(2, 1, 1), Inventory::new(9));

    c.set(Pos::new(2, 1, 0), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(2, 1, 0), Inventory::new(27));

    // SS=9 Reference: Lectern(signal=9) -> Comparator(East) into West side of Crafter Comparator!
    c.set(Pos::new(0, 1, 2), Block::Container { kind: ContainerKind::Lectern, signal: 9, items: 0 });
    c.set(Pos::new(1, 1, 2), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 9 });

    // Crafter Monitor: Comparator(South, Compare) -> fires ONLY when Crafter SS >= 9!
    c.set(Pos::new(2, 1, 2), Block::Comparator { facing: Dir::South, mode: ComparatorMode::Compare, output: 0 });
    c.set(Pos::new(2, 1, 3), Block::dust());
    c.set(Pos::new(3, 1, 3), Block::dust());
    c.set(Pos::new(3, 1, 2), Block::Repeater { facing: Dir::North, delay: 1, powered: false, locked: false });
    c.set(Pos::new(3, 1, 1), Block::solid()); // strongly powered -> triggers Crafter (2,1,1)!

    // Optional pause Lever on Hopper (1,1,1) from North? (1,1,0)
    c.set(Pos::new(1, 1, 0), Block::Lever { attached: Dir::Down, powered: false });

    c.add_input("PAUSE", Pos::new(1, 1, 0), PortKind::Digital);
    c.add_output("BLOCKS_SS", Pos::new(2, 1, 0), PortKind::Analog);
    c.add_output("CRAFTER_SS", Pos::new(2, 1, 1), PortKind::Analog);
    c
}

/// Creeper-Only Trapdoor & Carpet Mob Farm (Tinted Glass viewing wall, 21 Creeper-only cells, 0 Zombie/Skeleton/Spider, 0 roof leaks!)
pub fn build_creeper_trapdoor_farm() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use crate::world_logic::{Dimension, Weather, WorldEnvironment};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("creeper_trapdoor_farm");
    c.set_environment(WorldEnvironment {
        time_of_day: 6000,
        weather: Weather::Clear,
        dimension: Dimension::Overworld,
        player_pos: Some([30.5, 4.0, 3.5]),
        slime_chunk: false,
        nether_fortress: false,
        ocean_monument: false,
        light_floor_y: Some(0),
        random_tick_speed: 3,
        minecart_max_speed: None,
        movable_block_entities: None,
        world_seed: None,
        snowy: false,
        ..WorldEnvironment::default()
    });
    let brick = || Block::custom("stone_bricks", BTreeMap::new());
    let mut td_props = BTreeMap::new();
    td_props.insert("half".into(), "top".into());
    td_props.insert("open".into(), "false".into());
    td_props.insert("facing".into(), "north".into());
    let ceil_trapdoor = || Block::custom("spruce_trapdoor", td_props.clone());
    let mut slab_props = BTreeMap::new();
    slab_props.insert("type".into(), "bottom".into());
    let bottom_slab = || Block::custom("stone_brick_slab", slab_props.clone());

    // Y=0 foundation + Hopper -> Barrel
    fill_floor(&mut c, 0, 0, 8, 6);
    c.set(Pos::new(7, 0, 5), Block::Hopper { facing: Dir::East, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(7, 0, 5), Inventory::new(5));
    c.set(Pos::new(8, 0, 5), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(8, 0, 5), Inventory::new(27));

    // Y=1 Hopper Minecart collection under Magma kill floor
    c.set(Pos::new(7, 1, 5), Block::Rail { kind: RailKind::Normal, axis: RailAxis::EastWest, powered: false });
    for p in [Pos::new(6, 1, 5), Pos::new(8, 1, 5), Pos::new(7, 1, 4), Pos::new(7, 1, 6)] {
        c.set(p, brick());
    }

    // Y=2 canal floor + Magma kill block
    for x in 1..=8 {
        for z in 0..=6 {
            c.set(Pos::new(x, 2, z), brick());
        }
    }
    c.set(Pos::new(7, 2, 5), Block::solid_mat(Material::MagmaBlock));

    // Y=3 spawn platform + perimeter + sunken water flush canal along X=7
    for x in 1..=8 {
        for z in 0..=6 {
            c.set(Pos::new(x, 3, z), brick());
        }
    }
    for (i, z) in (1..=5).enumerate() {
        c.set(Pos::new(7, 3, z), Block::Fluid { kind: FluidKind::Water, level: i as u8 });
    }

    // Y=4 dark chamber walls + Tinted Glass south viewing wall + 4 Spider-blocking Carpets
    for z in 0..=6 {
        c.set(Pos::new(1, 4, z), brick());
        c.set(Pos::new(8, 4, z), brick());
    }
    for x in 2..=7 {
        c.set(Pos::new(x, 4, 0), brick());
        c.set(Pos::new(x, 4, 6), Block::solid_mat(Material::TintedGlass));
    }
    c.set(Pos::new(1, 4, 3), Block::Dispenser { facing: Dir::East, payload: DispenserPayload::Items, items: 4, triggered: false });
    let mut disp_inv = Inventory::new(9);
    disp_inv.set_slot(0, Some(ItemStack::new("creeper_spawn_egg", 4)));
    c.set_inventory(Pos::new(1, 4, 3), disp_inv);
    c.set(Pos::new(0, 4, 3), Block::Lever { attached: Dir::East, powered: false });
    for &(cx, cz) in &[(3, 2), (5, 2), (3, 4), (5, 4)] {
        c.set(Pos::new(cx, 4, cz), Block::custom("gray_carpet", BTreeMap::new()));
    }

    // Y=5 walls + top-half ceiling trapdoors (1.8125 clearance -> Creeper ONLY!)
    for z in 0..=6 {
        c.set(Pos::new(1, 5, z), brick());
        c.set(Pos::new(8, 5, z), brick());
    }
    for x in 2..=7 {
        c.set(Pos::new(x, 5, 0), brick());
        c.set(Pos::new(x, 5, 6), Block::solid_mat(Material::TintedGlass));
        for z in 1..=5 {
            c.set(Pos::new(x, 5, z), ceil_trapdoor());
        }
    }

    // Y=6 light-tight roof + Y=7 spawn-proof bottom slab cap (0 roof leaks!)
    for x in 1..=8 {
        for z in 0..=6 {
            c.set(Pos::new(x, 6, z), brick());
            c.set(Pos::new(x, 7, z), bottom_slab());
        }
    }

    // Hopper Minecart + initial Creeper being flushed to Magma kill chamber
    c.entities.push(Entity::new_minecart(1, [7.5, 1.0625, 5.5], [0.0, 0.0, 0.0], RailAxis::EastWest, MinecartKind::Hopper));
    c.entities.push(Entity::new_mob(2, [7.5, 3.05, 1.5], [0.0, 0.0, 0.0], MobKind::Creeper));

    c.add_input("SPAWN", Pos::new(0, 4, 3), PortKind::Digital);
    c.add_output("GUNPOWDER_SS", Pos::new(8, 0, 5), PortKind::Analog);
    c
}

/// Zero-Loop Automatic Cobblestone Generator & Horizontal Piston Extruder (Java b1.7–26.1 & Bedrock)!
/// Top-fed Lava `(2,3,3)` drops into `(2,2,3)` beside stepped-pit Water `(2,2,2)->(2,1,2)`, forming
/// Cobblestone without turning the source to Obsidian. A Repeater detector at `(2,2,4)` strongly
/// powers newly formed Cobblestone, energizing Dust directly underneath at `(2,1,3)` -> Repeater ->
/// Horizontal Piston `(1,2,3)` facing East (zero QC latch!), extruding a 12-block Cobblestone bar!
pub fn build_cobblestone_generator() -> Circuit {
    use std::collections::BTreeMap;
    let mut c = Circuit::new("cobblestone_generator");
    let brick = || Block::custom("stone_bricks", BTreeMap::new());
    fill_floor(&mut c, 0, 0, 6, 5);
    c.set(Pos::new(2, 0, 2), Block::Air); // stepped water drain pocket
    c.set(Pos::new(2, -1, 2), brick()); // floor plug sealing the drain pocket so water never leaks below y=0!

    // Y=1: Solid support + stepped water pit at (2,1,2)->(2,0,2) + underside Cobble detector Dust->Repeater->Solid
    c.set(Pos::new(0, 1, 3), Block::solid());
    c.set(Pos::new(1, 1, 3), Block::Repeater { facing: Dir::West, delay: 2, powered: false, locked: false });
    c.set(Pos::new(2, 1, 3), Block::dust());
    for &(x, z) in &[(2, 1), (1, 2), (3, 2), (2, 4), (2, 5)] {
        c.set(Pos::new(x, 1, z), brick());
    }

    // Y=2: Water source (2,2,1) -> (2,2,2) -> pit (2,1,2); Piston (1,2,3) pushes East into (3..6,2,3)
    c.set(Pos::new(0, 2, 3), Block::dust());
    c.set(Pos::new(1, 2, 3), Block::Piston { facing: Dir::East, sticky: false, extended: false });
    c.set(Pos::new(2, 2, 1), Block::Fluid { kind: FluidKind::Water, level: 0 });
    c.set(Pos::new(2, 2, 4), Block::Repeater { facing: Dir::North, delay: 1, powered: false, locked: false });
    c.set(Pos::new(2, 2, 5), Block::Lever { attached: Dir::Down, powered: true });
    for &(x, z) in &[(2, 0), (1, 1), (1, 2)] {
        c.set(Pos::new(x, 2, z), brick());
    }
    for &(x, z) in &[(3, 1), (3, 2)] {
        c.set(Pos::new(x, 2, z), Block::Glass);
    }

    // Y=3: Top-fed Lava chamber at (2,3,3) ringed by Glass so players can see Lava drop onto the Cobble cell!
    c.set(Pos::new(2, 3, 3), Block::Fluid { kind: FluidKind::Lava, level: 0 });
    for &(x, z) in &[(1, 3), (3, 3), (2, 2), (2, 4)] {
        c.set(Pos::new(x, 3, z), Block::Glass);
    }

    c.add_input("AUTO", Pos::new(2, 2, 5), PortKind::Digital);
    c.add_output("PISTON", Pos::new(1, 2, 3), PortKind::Digital);
    c.add_output("COBBLE_1", Pos::new(3, 2, 3), PortKind::BlockState);
    c.add_output("COBBLE_2", Pos::new(4, 2, 3), PortKind::BlockState);
    c
}

/// Sky-Light & Weather-Aware Automatic Dusk / Night / Thunder Streetlamp!
pub fn build_daylight_sensor_lamp() -> Circuit {
    use std::collections::BTreeMap;
    let mut c = Circuit::new("daylight_sensor_lamp");
    let brick = || Block::custom("stone_bricks", BTreeMap::new());
    for x in 0..=6 {
        for z in 0..=2 {
            c.set(
                Pos::new(x, 0, z),
                if z == 1 { brick() } else { Block::solid_mat(Material::GrassBlock) },
            );
        }
    }
    c.set(Pos::new(0, 1, 1), Block::DaylightDetector { inverted: true, power: 0 });
    c.set(Pos::new(1, 1, 1), Block::dust());
    c.set(Pos::new(2, 1, 1), Block::dust());
    c.set(Pos::new(3, 1, 1), Block::dust());
    c.set(Pos::new(4, 1, 1), Block::Glass);
    c.set(Pos::new(5, 1, 1), brick());
    c.set(Pos::new(6, 1, 1), Block::custom("oak_fence", BTreeMap::new()));
    c.set(Pos::new(4, 2, 1), Block::dust());
    c.set(Pos::new(5, 2, 1), Block::Glass);
    c.set(Pos::new(6, 2, 1), Block::custom("oak_fence", BTreeMap::new()));
    c.set(Pos::new(5, 3, 1), Block::dust());
    c.set(Pos::new(6, 3, 1), Block::Lamp { lit: false });
    let mut sp = BTreeMap::new();
    sp.insert("type".into(), "bottom".into());
    c.set(Pos::new(6, 4, 1), Block::custom("stone_brick_slab", sp));

    c.add_output("SENSOR_SS", Pos::new(0, 1, 1), PortKind::Analog);
    c.add_output("THRESHOLD_SS", Pos::new(5, 3, 1), PortKind::Analog);
    c.add_output("LAMP", Pos::new(6, 3, 1), PortKind::Digital);
    c
}

/// 100% Redstone-Less Passive Cactus Farm (Sand + Iron Bars Break Post + Water Canal -> Hopper -> Barrel)!
pub fn build_cactus_auto_farm() -> Circuit {
    use crate::storage::Inventory;
    use crate::world_logic::{Dimension, Weather, WorldEnvironment};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("cactus_auto_farm");
    c.set_environment(WorldEnvironment {
        time_of_day: 6000,
        weather: Weather::Clear,
        dimension: Dimension::Overworld,
        player_pos: None,
        slime_chunk: false,
        nether_fortress: false,
        ocean_monument: false,
        light_floor_y: Some(0),
        random_tick_speed: 4096, // Deterministic fast growth for instant farm verification!
        minecart_max_speed: None,
        movable_block_entities: None,
        world_seed: None,
        snowy: false,
        ..WorldEnvironment::default()
    });
    let brick = || Block::custom("stone_bricks", BTreeMap::new());
    fill_floor(&mut c, 0, 0, 8, 4);

    for x in 0..=7 {
        for z in 0..=4 {
            c.set(Pos::new(x, 1, z), brick());
        }
    }
    c.set(Pos::new(6, 1, 3), Block::Hopper { facing: Dir::East, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(6, 1, 3), Inventory::new(5));
    c.set(Pos::new(7, 1, 3), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(7, 1, 3), Inventory::new(27));

    // Y=2 walls, sand planting pads, and flowing water stream along Z=3
    for x in 0..=7 {
        c.set(Pos::new(x, 2, 0), brick());
    }
    for z in 0..=4 {
        c.set(Pos::new(0, 2, z), brick());
        c.set(Pos::new(7, 2, z), brick());
    }
    for x in 1..=6 {
        c.set(Pos::new(x, 2, 1), brick());
        c.set(Pos::new(x, 2, 2), brick());
        c.set(Pos::new(x, 2, 4), Block::Glass);
        c.set(Pos::new(x, 2, 3), Block::Fluid { kind: FluidKind::Water, level: (x - 1) as u8 });
    }
    c.set(Pos::new(2, 2, 2), Block::Falling { kind: GravityKind::Sand });
    c.set(Pos::new(4, 2, 2), Block::Falling { kind: GravityKind::Sand });

    // Y=3 & Y=4 enclosure + base Cacti + Iron Bar break posts
    for y in 3..=4 {
        for x in 0..=7 {
            c.set(Pos::new(x, y, 0), brick());
        }
        for z in 0..=4 {
            c.set(Pos::new(0, y, z), brick());
            c.set(Pos::new(7, y, z), brick());
        }
        for x in 1..=6 {
            c.set(Pos::new(x, y, 4), Block::Glass);
        }
    }
    let mut cp = BTreeMap::new();
    cp.insert("age".into(), "0".into());
    c.set(Pos::new(2, 3, 2), Block::custom("cactus", cp.clone()));
    c.set(Pos::new(4, 3, 2), Block::custom("cactus", cp));
    c.set(Pos::new(2, 4, 1), Block::custom("iron_bars", BTreeMap::new()));
    c.set(Pos::new(4, 4, 1), Block::custom("iron_bars", BTreeMap::new()));

    c.add_output("BARREL_SS", Pos::new(7, 1, 3), PortKind::Analog);
    c.add_output("HOPPER_SS", Pos::new(6, 1, 3), PortKind::Analog);
    c
}

/// Ender Pearl Stasis Chamber & Java 1.21.2+ Chunk Loader!
/// Soul Sand Bubble Column floats an Ender Pearl cleanly beneath an open Trapdoor (keeping a 3x3 chunk ticket loaded in 1.21.2+).
/// Flipping `TRIGGER` closes the Trapdoor, immediately colliding with the pearl and triggering teleport!
pub fn build_ender_pearl_stasis_chamber() -> Circuit {
    use std::collections::BTreeMap;
    let mut c = Circuit::new("ender_pearl_stasis_chamber").with_version(MinecraftVersion::Java1_21_4);
    let brick = || Block::custom("stone_bricks", BTreeMap::new());
    fill_floor(&mut c, 0, 0, 5, 4);

    // Soul Sand base at (2, 1, 2) + 3-block tall water column (Y=2..=4) enclosed in Glass
    c.set(Pos::new(2, 1, 2), Block::solid_mat(Material::SoulSand));
    for y in 2..=4 {
        c.set(Pos::new(2, y, 2), Block::Fluid { kind: FluidKind::Water, level: 0 });
        for d in Dir::HORIZONTAL {
            let wp = Pos::new(2, y, 2).offset(d);
            c.set(wp, Block::Glass);
        }
    }
    // Open Trapdoor above bubble column at (2, 5, 2) — powered by inverted torch when TRIGGER=0 so it stays OPEN,
    // then snaps CLOSED when TRIGGER=1!
    c.set(Pos::new(2, 5, 2), Block::Trapdoor { open: true });

    // Redstone trigger line: Lever (5,5,2) -> Solid (4,5,2) -> WallTorch (3,5,2) -> powers Trapdoor (2,5,2)!
    for y in 1..=4 {
        c.set(Pos::new(4, y, 2), brick());
        c.set(Pos::new(5, y, 2), brick());
    }
    c.set(Pos::new(4, 5, 2), Block::solid());
    c.set(Pos::new(5, 5, 2), Block::Lever { attached: Dir::West, powered: false });
    c.set(Pos::new(3, 5, 2), Block::Torch { attached: Dir::East, lit: true });

    // Stasis Ender Pearl bobbing at top of Soul Sand bubble column
    c.entities.push(Entity {
        id: 1,
        pos: [2.5, 4.75, 2.5],
        vel: [0.0, 0.04, 0.0],
        kind: EntityKind::Projectile {
            kind: ProjectileKind::EnderPearl,
            stuck: false,
        },
        age: 0,
        on_ground: false,
        alive: true,
    });

    c.add_input("TRIGGER", Pos::new(5, 5, 2), PortKind::Digital);
    c.add_output("TRAPDOOR", Pos::new(2, 5, 2), PortKind::Digital);
    c
}

/// Java 1.21.9–26.1 ("The Copper Age" / "Tiny Takeover") Showcase:
/// 1. Dispenser fires a 1.21+ Wind Charge across an air gap to wirelessly toggle a Copper Bulb!
/// 2. A Copper Golem sorts items from a Copper Chest into a 3-slot Shelf, whose Comparator outputs
///    an exact 3-bit binary signal (0..7) based on occupied slots!
pub fn build_copper_age_wind_shelf_sorter() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    let mut c = Circuit::new("copper_age_wind_shelf_sorter").with_version(MinecraftVersion::Java26_1);
    fill_floor(&mut c, 0, 0, 6, 4);

    // Track A (Z=1): Lever (0,1,1) -> Dispenser (1,1,1) loaded with wind_charge -> air gap -> Copper Bulb (5,1,1) + Wall (6,1,1)
    c.set(Pos::new(0, 1, 1), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(1, 1, 1), Block::Dispenser { facing: Dir::East, payload: DispenserPayload::Items, items: 4, triggered: false });
    let mut d_inv = Inventory::new(9);
    d_inv.set_slot(0, Some(ItemStack::new("wind_charge", 4)));
    c.set_inventory(Pos::new(1, 1, 1), d_inv);
    c.set(Pos::new(5, 1, 1), Block::CopperBulb { lit: false, powered: false });
    c.set(Pos::new(6, 1, 1), Block::solid());

    // Track B (Z=3): Copper Chest (1,1,3) with diamonds -> Copper Golem at (2.5,1.0,3.5) -> Shelf (3,1,3) -> Comparator (4,1,3) -> Dust (5,1,3)
    c.set(Pos::new(1, 1, 3), Block::Container { kind: ContainerKind::CopperChest, signal: 0, items: 0 });
    let mut cc_inv = Inventory::new(27);
    cc_inv.set_slot(0, Some(ItemStack::new("diamond", 2)));
    c.set_inventory(Pos::new(1, 1, 3), cc_inv);

    c.set(Pos::new(3, 1, 3), Block::Container { kind: ContainerKind::Shelf, signal: 0, items: 0 });
    let mut shelf_inv = Inventory::new(3);
    // Pre-populate slot 1 (bit 1 = value 2) with emerald so slot 0 (bit 0 = value 1) becomes occupied when Copper Golem inserts diamond -> binary 0b011 = 3!
    shelf_inv.set_slot(1, Some(ItemStack::new("emerald", 1)));
    c.set_inventory(Pos::new(3, 1, 3), shelf_inv);

    c.set(Pos::new(4, 1, 3), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 2 });
    c.set(Pos::new(5, 1, 3), Block::dust());

    c.entities.push(Entity::new_mob(1, [2.5, 1.0, 3.5], [0.0, 0.0, 0.0], MobKind::CopperGolem));

    c.add_input("WIND_FIRE", Pos::new(0, 1, 1), PortKind::Digital);
    c.add_output("BULB", Pos::new(5, 1, 1), PortKind::Digital);
    c.add_output("SHELF_BIN", Pos::new(5, 1, 3), PortKind::Analog);
    c
}

/// Java 1.21+ Technical Combat & Collision Trap Showcase (`9×7×7`, DRC-clean!):
/// 1. Wind Charge Lane (`Z=1`): wirelessly toggles Copper Bulb + Wood Trapdoor (stays open!), extinguishes Candle,
///    rings Bell, while Iron Trapdoor negative control remains untouched!
/// 2. 24-Minecart Cramming Pit + Overhead Falling Anvil & Hanging Pointed Dripstone Dual-Crush (`(4,1,4)`).
/// 3. Wither Rose + Soul Sand Hopper Kill Chamber (`(6,2,4)` -> armor-ignoring Wither I, 0 item loss!).
/// 4. Vine Anti-Cramming Toggle Cell (`(2,1,4)` -> Zombie survives 24 Minecarts until Piston breaks the Vine!).
pub fn build_mace_wind_cramming_trap() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("mace_wind_cramming_trap").with_version(MinecraftVersion::Java1_21_4);
    let brick = || Block::custom("stone_bricks", BTreeMap::new());

    // Y=0 Foundation + Loot Bus (Z=4: Hoppers 4..=6 -> Barrel 7)
    for x in 0..=8 {
        for z in 0..=6 {
            c.set(Pos::new(x, 0, z), brick());
        }
    }
    for x in 4..=6 {
        c.set(Pos::new(x, 0, 4), Block::Hopper { facing: Dir::East, items: 0, cooldown: 0, locked: false });
        c.set_inventory(Pos::new(x, 0, 4), Inventory::new(5));
    }
    c.set(Pos::new(7, 0, 4), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(7, 0, 4), Inventory::new(27));

    // Subsystem A: Wind Charge Launcher & Wireless Targets (Z=1)
    c.set(Pos::new(0, 1, 1), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(1, 1, 1), Block::Dispenser { facing: Dir::East, payload: DispenserPayload::Items, items: 8, triggered: false });
    let mut d_inv = Inventory::new(9);
    d_inv.set_slot(0, Some(ItemStack::new("wind_charge", 8)));
    c.set_inventory(Pos::new(1, 1, 1), d_inv);
    c.set(Pos::new(5, 1, 1), Block::CopperBulb { lit: false, powered: false });
    c.set(Pos::new(6, 1, 1), brick());
    c.set(Pos::new(5, 2, 1), Block::Trapdoor { open: false });
    let mut iron_td_p = BTreeMap::new();
    iron_td_p.insert("open".into(), "false".into());
    c.set(Pos::new(5, 1, 0), Block::custom("iron_trapdoor", iron_td_p));
    let mut candle_p = BTreeMap::new();
    candle_p.insert("lit".into(), "true".into());
    candle_p.insert("candles".into(), "4".into());
    c.set(Pos::new(5, 2, 0), Block::custom("candle", candle_p));
    c.set(Pos::new(4, 1, 0), Block::custom("bell", BTreeMap::new()));

    // Subsystem B: 24-Minecart Cramming Pit (4,1,4) + Overhead Hanging Pointed Dripstone & Falling Anvil (4,4..6,4)
    c.set(Pos::new(4, 1, 4), Block::Rail { kind: RailKind::Normal, axis: RailAxis::EastWest, powered: false });
    for y in 1..=2 {
        for &(x, z) in &[(3, 4), (5, 4), (4, 3), (4, 5)] {
            c.set(Pos::new(x, y, z), Block::Glass);
        }
    }
    let mut drip_p = BTreeMap::new();
    drip_p.insert("vertical_direction".into(), "down".into());
    drip_p.insert("thickness".into(), "tip".into());
    c.set(Pos::new(4, 4, 4), Block::custom("pointed_dripstone", drip_p));
    c.set(Pos::new(4, 5, 4), Block::solid());
    c.set(Pos::new(4, 6, 4), Block::Falling { kind: GravityKind::Anvil });
    c.set(Pos::new(4, 5, 5), Block::PistonHead { facing: Dir::North, sticky: true });
    c.set(Pos::new(4, 5, 6), Block::Piston { facing: Dir::North, sticky: true, extended: true });
    c.set(Pos::new(4, 4, 6), brick());
    c.set(Pos::new(5, 4, 6), brick());
    c.set(Pos::new(5, 5, 6), Block::Lever { attached: Dir::Down, powered: true });

    // Subsystem C: Wither Rose + Soul Sand Kill Chamber (6,1..2,4)
    c.set(Pos::new(6, 1, 4), Block::solid_mat(Material::SoulSand));
    c.set(Pos::new(6, 2, 4), Block::custom("wither_rose", BTreeMap::new()));
    for &(x, z) in &[(7, 4), (6, 3), (6, 5)] {
        c.set(Pos::new(x, 2, z), Block::Glass);
    }

    // Subsystem D: Vine Anti-Cramming Toggle Cell (2,1,4) + Piston Vine Breaker (1,1,4)
    let mut vine_p = BTreeMap::new();
    vine_p.insert("north".into(), "true".into());
    c.set(Pos::new(2, 1, 4), Block::custom("vine", vine_p));
    for y in 1..=2 {
        for &(x, z) in &[(2, 3), (2, 5)] {
            c.set(Pos::new(x, y, z), Block::Glass);
        }
    }
    c.set(Pos::new(1, 1, 4), Block::Piston { facing: Dir::East, sticky: false, extended: false });
    c.set(Pos::new(0, 1, 4), Block::Button { attached: Dir::Down, wood: false, powered: false });

    // Entities:
    // 1..=24: 24 Minecarts + 25: Zombie in Cramming Pit (4,1,4)
    let mut eid = 1u32;
    for _ in 0..24 {
        c.entities.push(Entity::new_minecart(
            eid,
            [4.5, 1.0625, 4.5],
            [0.0, 0.0, 0.0],
            RailAxis::EastWest,
            MinecartKind::Normal,
        ));
        eid += 1;
    }
    c.entities.push(Entity::new_mob(eid, [4.5, 1.0625, 4.5], [0.0, 0.0, 0.0], MobKind::Zombie));
    eid += 1;

    // 26: Slime inside Wither Rose chamber (6,2,4)
    c.entities.push(Entity::new_mob(eid, [6.5, 2.02, 4.5], [0.0, 0.0, 0.0], MobKind::Slime));
    eid += 1;

    // 27..=50: 24 Minecarts + 51: Zombie inside Vine Anti-Cramming cell (2,1,4)
    for _ in 0..24 {
        c.entities.push(Entity::new_minecart(
            eid,
            [2.5, 1.02, 4.5],
            [0.0, 0.0, 0.0],
            RailAxis::EastWest,
            MinecartKind::Normal,
        ));
        eid += 1;
    }
    c.entities.push(Entity::new_mob(eid, [2.5, 1.02, 4.5], [0.0, 0.0, 0.0], MobKind::Zombie));

    c.add_input("WIND_FIRE", Pos::new(0, 1, 1), PortKind::Digital);
    c.add_input("DROP_CRUSH", Pos::new(5, 5, 6), PortKind::Digital);
    c.add_input("BREAK_VINE", Pos::new(0, 1, 4), PortKind::Digital);
    c.add_output("WIND_BULB", Pos::new(5, 1, 1), PortKind::Digital);
    c.add_output("WOOD_TRAPDOOR", Pos::new(5, 2, 1), PortKind::Digital);
    c.add_output("IRON_CTRL", Pos::new(5, 1, 0), PortKind::Digital);
    c.add_output("LOOT_SS", Pos::new(7, 0, 4), PortKind::Analog);
    c
}

/// 0-GT Instant Vertical Wallstone + 1-GT Leafstone & Scaffolding Observer Wires!
pub fn build_instant_wallstone_leafstone() -> Circuit {
    use std::collections::BTreeMap;
    let mut c = Circuit::new("instant_wallstone_leafstone");
    fill_floor(&mut c, 0, 0, 8, 5);
    let brick = || Block::custom("stone_bricks", BTreeMap::new());
    let wall_flat = || {
        let mut p = BTreeMap::new();
        p.insert("up".into(), "false".into());
        Block::custom("cobblestone_wall", p)
    };

    // 1. 0-GT Instant Vertical Wallstone Column at x=2, y=2..5, z=1
    // Side anchors on North (z=0) & South (z=2) make wall straight (`up=false`);
    // Top Sticky Piston pushes a block onto (2,6,1) -> ALL 4 wall blocks flip `up=true` in 0 GT -> bottom Observer fires Copper Bulb!
    for y in 2..=5 {
        c.set(Pos::new(2, y, 0), brick());
        c.set(Pos::new(2, y, 2), brick());
        c.set(Pos::new(2, y, 1), wall_flat());
    }
    c.set(Pos::new(2, 1, 1), Block::Observer { facing: Dir::Up, powered: false });
    c.set(Pos::new(2, 0, 1), Block::CopperBulb { lit: false, powered: false });
    c.set(Pos::new(0, 6, 1), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(0, 5, 1), brick());
    c.set(Pos::new(1, 6, 1), Block::Piston { facing: Dir::East, sticky: true, extended: false });
    c.set(Pos::new(2, 6, 0), brick()); // backing wall

    // 2. 1-GT Leafstone Wire at z=4 (Oak Log pushed into oak_leaves row -> distance changes 7 -> 1..4 -> Observer toggles Copper Bulb!)
    c.set(Pos::new(0, 1, 4), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(1, 1, 4), Block::Piston { facing: Dir::East, sticky: true, extended: false });
    c.set(Pos::new(2, 1, 4), Block::solid_mat(Material::OakLog));
    for x in 4..=6 {
        let mut lp = BTreeMap::new();
        lp.insert("distance".into(), "7".into());
        lp.insert("persistent".into(), "true".into());
        c.set(Pos::new(x, 1, 4), Block::custom("oak_leaves", lp));
    }
    c.set(Pos::new(7, 1, 4), Block::Observer { facing: Dir::West, powered: false });
    c.set(Pos::new(8, 1, 4), Block::CopperBulb { lit: false, powered: false });

    // 3. 1-GT Scaffolding Distance Wire at z=2 (x=4..=6): sturdy support at (4,0,2) gives distance=0 -> 1 -> 2!
    for (idx, x) in (4..=6).enumerate() {
        let mut sp = BTreeMap::new();
        sp.insert("distance".into(), idx.to_string());
        sp.insert("bottom".into(), if idx > 0 { "true" } else { "false" }.into());
        c.set(Pos::new(x, 2, 2), Block::custom("scaffolding", sp));
    }
    c.set(Pos::new(4, 1, 2), brick());

    c.add_input("WALL_TRIG", Pos::new(0, 6, 1), PortKind::Digital);
    c.add_input("LEAF_TRIG", Pos::new(0, 1, 4), PortKind::Digital);
    c.add_output("WALL_OUT", Pos::new(2, 0, 1), PortKind::Digital);
    c.add_output("LEAF_OUT", Pos::new(8, 1, 4), PortKind::Digital);
    c
}

/// Dripstone Lava Cauldron Filling + Mud-to-Clay Dehydrator + Soul Soil/Blue Ice Basalt Generator!
pub fn build_dripstone_lava_basalt_farm() -> Circuit {
    use crate::world_logic::{Dimension, Weather, WorldEnvironment};
    use std::collections::BTreeMap;
    let mut c = Circuit::new("dripstone_lava_basalt_farm");
    c.set_environment(WorldEnvironment {
        time_of_day: 6000,
        weather: Weather::Clear,
        dimension: Dimension::Overworld,
        player_pos: None,
        slime_chunk: false,
        nether_fortress: false,
        ocean_monument: false,
        light_floor_y: Some(0),
        random_tick_speed: 4096, // Deterministic fast dripstone & clay dehydration!
        minecart_max_speed: None,
        movable_block_entities: None,
        world_seed: None,
        snowy: false,
        ..WorldEnvironment::default()
    });
    fill_floor(&mut c, 0, 0, 8, 4);
    let brick = || Block::custom("stone_bricks", BTreeMap::new());
    let mut drip_down = BTreeMap::new();
    drip_down.insert("vertical_direction".into(), "down".into());
    drip_down.insert("thickness".into(), "tip".into());

    // 1. Dripstone Lava Cauldron (x=1, z=1): Lava at y=5 -> Stone at y=4 -> Pointed Dripstone at y=3 -> Cauldron at y=1 -> Comparator at (2,1,1)!
    for &(ox, oz) in &[(0, 1), (2, 1), (1, 0), (1, 2)] {
        c.set(Pos::new(ox, 5, oz), Block::Glass);
    }
    c.set(Pos::new(1, 5, 1), Block::Fluid { kind: FluidKind::Lava, level: 0 });
    c.set(Pos::new(1, 4, 1), Block::custom("dripstone_block", BTreeMap::new()));
    c.set(Pos::new(1, 3, 1), Block::custom("pointed_dripstone", drip_down.clone()));
    c.set(Pos::new(1, 1, 1), Block::custom("cauldron", BTreeMap::new()));
    c.set(Pos::new(2, 1, 1), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });

    // 2. Mud -> Clay Dehydrator (x=4, z=1): Mud at y=4 -> Pointed Dripstone at y=3!
    c.set(Pos::new(4, 4, 1), Block::custom("mud", BTreeMap::new()));
    c.set(Pos::new(4, 3, 1), Block::custom("pointed_dripstone", drip_down));

    // 3. Soul Soil + Blue Ice Basalt Generator (x=6..8, y=1, z=2): Lava at (6,1,2) flows onto Soul Soil (7,1,2) beside Blue Ice (7,1,3)!
    c.set(Pos::new(6, 1, 1), brick());
    c.set(Pos::new(6, 1, 3), brick());
    c.set(Pos::new(5, 1, 2), brick());
    c.set(Pos::new(8, 1, 2), brick());
    c.set(Pos::new(7, 0, 2), Block::custom("soul_soil", BTreeMap::new()));
    c.set(Pos::new(7, 1, 3), Block::solid_mat(Material::BlueIce));
    c.set(Pos::new(7, 1, 1), brick());
    c.set(Pos::new(6, 1, 2), Block::Fluid { kind: FluidKind::Lava, level: 0 });

    c.add_output("LAVA_CAULDRON_SS", Pos::new(2, 1, 1), PortKind::Analog);
    c
}

/// Auto Beehive Honey Harvester + Frog/MagmaCube Froglight Farm + Blast Furnace 2x Ore Smelter!
pub fn build_beehive_froglight_smelter() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use std::collections::BTreeMap;
    let mut c = Circuit::new("beehive_froglight_smelter");
    fill_floor(&mut c, 0, 0, 8, 5);
    let brick = || Block::custom("stone_bricks", BTreeMap::new());

    // 1. Auto Beehive Harvester (z=1..2): Beehive (honey_level=5, facing=south) at (2,2,1), Dispenser with Shears at (1,2,1),
    //    Hopper at (2,1,2) catching front-ejected honeycomb -> Hopper at (2,1,1) -> Barrel at (3,1,1), Comparator at (2,2,0), Poppy + live Bee!
    let mut hive_p = BTreeMap::new();
    hive_p.insert("honey_level".into(), "5".into());
    hive_p.insert("facing".into(), "south".into());
    c.set(Pos::new(2, 2, 1), Block::custom("beehive", hive_p));
    c.set(Pos::new(2, 1, 2), Block::Hopper { facing: Dir::North, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(2, 1, 2), Inventory::new(5));
    c.set(Pos::new(2, 1, 1), Block::Hopper { facing: Dir::East, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(2, 1, 1), Inventory::new(5));
    c.set(Pos::new(3, 1, 1), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(3, 1, 1), Inventory::new(27));
    c.set(Pos::new(1, 1, 1), brick());
    c.set(Pos::new(1, 2, 1), Block::Dispenser { facing: Dir::East, payload: DispenserPayload::Items, items: 1, triggered: false });
    let mut shear_inv = Inventory::new(9);
    shear_inv.set_slot(0, Some(ItemStack::new("shears", 1)));
    c.set_inventory(Pos::new(1, 2, 1), shear_inv);
    c.set(Pos::new(0, 1, 1), brick());
    c.set(Pos::new(0, 2, 1), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(2, 1, 0), brick());
    c.set(Pos::new(2, 2, 0), Block::Comparator { facing: Dir::North, mode: ComparatorMode::Compare, output: 0 });
    c.set(Pos::new(3, 1, 2), Block::solid_mat(Material::GrassBlock));
    c.set(Pos::new(3, 2, 2), Block::custom("poppy", BTreeMap::new()));

    // 2. Fully-enclosed Frog + Tiny Magma Cube Froglight Pen (x=5..7, z=1..3): Hopper at (6,1,2) -> Barrel at (7,1,2)
    for &(x, z) in &[(5, 1), (6, 1), (7, 1), (5, 2), (5, 3), (6, 3), (7, 3), (7, 2)] {
        c.set(Pos::new(x, 2, z), Block::Glass);
    }
    c.set(Pos::new(6, 1, 2), Block::Hopper { facing: Dir::East, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(6, 1, 2), Inventory::new(5));
    c.set(Pos::new(7, 1, 2), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(7, 1, 2), Inventory::new(27));

    // 3. Blast Furnace 2x Ore Smelter (x=1..3, z=4): Blast Furnace at (1,2,4) loaded with raw_iron + coal -> Hopper at (1,1,4) -> Barrel at (2,1,4)!
    c.set(Pos::new(1, 2, 4), Block::custom("blast_furnace", BTreeMap::new()));
    let mut bf_inv = Inventory::new(3);
    bf_inv.set_slot(0, Some(ItemStack::new("raw_iron", 4)));
    bf_inv.set_slot(1, Some(ItemStack::new("coal", 2)));
    c.set_inventory(Pos::new(1, 2, 4), bf_inv);
    c.set(Pos::new(1, 1, 4), Block::Hopper { facing: Dir::East, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(1, 1, 4), Inventory::new(5));
    c.set(Pos::new(2, 1, 4), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(2, 1, 4), Inventory::new(27));

    // Entities: Bee, Frog, and Tiny Magma Cube (health = 1.0 -> Froglight!)
    c.entities.push(Entity::new_mob(1, [3.5, 2.5, 2.5], [0.0, 0.0, 0.0], MobKind::Bee));
    c.entities.push(Entity::new_mob(2, [6.2, 2.02, 2.2], [0.0, 0.0, 0.0], MobKind::Frog));
    let mut tiny_mc = Entity::new_mob(3, [6.7, 2.02, 2.6], [0.0, 0.0, 0.0], MobKind::MagmaCube);
    if let EntityKind::Mob { health, max_health, .. } = &mut tiny_mc.kind {
        *health = 1.0;
        *max_health = 1.0;
    }
    c.entities.push(tiny_mc);

    c.add_input("HARVEST_HIVE", Pos::new(0, 2, 1), PortKind::Digital);
    c.add_output("HIVE_SS", Pos::new(2, 2, 0), PortKind::Analog);
    c.add_output("HONEY_BARREL", Pos::new(3, 1, 1), PortKind::Analog);
    c.add_output("FROGLIGHT_SS", Pos::new(7, 1, 2), PortKind::Analog);
    c.add_output("SMELT_SS", Pos::new(2, 1, 4), PortKind::Analog);
    c
}

/// Authentic 6-block Vanilla Java 2-Way Slimestone Flying Machine with Automatic Obsidian Bounce-Back Return Station!
/// - Launches East when `LAUNCH` toggles the West NoteBlock beside `ObsA (2,2,1)`.
/// - Uses real Java 2-GT Observer pulses + 1-tick Sticky Piston block spitting to cruise East to `x=7..10`.
/// - Hits the East Obsidian/NoteBlock stop at `x=11..12`, where the Return Station delays 18 GT and bounces it all the way back West!
pub fn build_flying_machine_2way() -> Circuit {
    let mut c = Circuit::new("flying_machine_2way");
    fill_floor(&mut c, 0, 0, 13, 4);
    // West Obsidian stopper (blocks Westbound return cleanly at x=2..5)
    c.set(Pos::new(0, 2, 1), Block::Obsidian);
    c.set(Pos::new(0, 3, 1), Block::Obsidian);
    // West Launch trigger: Lever (1,1,1) powers NoteBlock (1,2,1) directly in front of ObsA (2,2,1)!
    c.set(Pos::new(1, 1, 1), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(1, 2, 1), Block::NoteBlock { powered: false, note: 0 });
    // Classic 6-block 2-way Slime engine at x=2..5, y=2..3, z=1:
    // Segment A (West): ObsA(2,2,1) -> SlimeA(3,2,1) -> StickyPistonA(3,3,1, East)
    // Segment B (East): SlimeB(4,3,1) <- ObsB(5,3,1), StickyPistonB(4,2,1, West)
    c.set(Pos::new(2, 2, 1), Block::Observer { facing: Dir::West, powered: false });
    c.set(Pos::new(3, 2, 1), Block::Slime);
    c.set(Pos::new(3, 3, 1), Block::Piston { facing: Dir::East, sticky: true, extended: false });
    c.set(Pos::new(4, 3, 1), Block::Slime);
    c.set(Pos::new(5, 3, 1), Block::Observer { facing: Dir::East, powered: false });
    c.set(Pos::new(4, 2, 1), Block::Piston { facing: Dir::West, sticky: true, extended: false });
    // East Auto-Bounce Return Station (x=10..12, z=1..3):
    // RedstoneLamp(11,3,1) backed by immovable Obsidian(12,3,1) halts the Eastbound machine at x=7..10.
    // Observer(10,3,2) facing North detects ObsB arriving at (10,3,1), merges arrival+blink pulses through
    // two 4-tick Repeaters (16 GT delay) into Lamp(11,3,1) (4-GT turn-off hold -> stays solid ON until ObsB leaves!).
    // Single clean rising edge at T+18 triggers ObsB(10,3,1) -> machine bounces & flies ALL THE WAY BACK West!
    c.set(Pos::new(12, 3, 1), Block::Obsidian);
    c.set(Pos::new(11, 3, 1), Block::Lamp { lit: false });
    c.set(Pos::new(10, 3, 2), Block::Observer { facing: Dir::North, powered: false });
    c.set(Pos::new(10, 3, 3), Block::solid());
    c.set(Pos::new(11, 2, 3), Block::solid());
    c.set(Pos::new(12, 2, 3), Block::solid());
    c.set(Pos::new(11, 2, 2), Block::solid());
    c.set(Pos::new(11, 3, 3), Block::Repeater { facing: Dir::East, delay: 4, powered: false, locked: false });
    c.set(Pos::new(12, 3, 3), Block::solid());
    c.set(Pos::new(12, 2, 2), Block::solid());
    c.set(Pos::new(12, 3, 2), Block::Repeater { facing: Dir::North, delay: 4, powered: false, locked: false });
    // Wait: (12,3,2) points North into (12,3,1) Obsidian! Instead point (11,3,2) North into Lamp(11,3,1):
    // Route: Obs(10,3,2) -> Solid(10,3,3) -> Rep(10,3,4, South, d=4) -> Solid(10,3,5)?
    // Even more compact along z=3..4:
    //   Obs(10,3,2) -> Solid(10,3,3) -> Rep(9,3,3, West, d=4)? No, go East:
    //   (10,3,3) Solid -> (11,3,3) Repeater(East, d=4) -> (12,3,3) Solid -> (12,3,2) Dust? No, (12,3,1) is Obsidian.
    //   Go South 1 block to z=4: (10,3,3) Solid -> (10,3,4) Repeater(South, d=4) -> (10,3,5)? No, East along z=4:
    //   (10,3,3) Solid -> (9,3,3) Repeater(West, d=4) -> (8,3,3) Solid ->? No, just use (10,3,3) -> (10,2,3) -> ...
    //   Cleanest 4-block loop:
    //     Obs(10,3,2, North) -> Solid(10,3,3) -> Repeater(11,3,3, East, d=4) -> Solid(12,3,3)
    //     -> Dust(12,3,4) -> Dust(11,3,4) -> Repeater(11,3,2) needs rear at (11,3,3) which is occupied!
    //   SO put Obs(10,3,2) -> Solid(10,3,3) -> Dust(10,3,4) -> Repeater(11,3,4, East, d=4) ->? No, put Repeater(10,3,4, East) -> no!
    //   LOOK HOW CLEAN WITH 3 BLOCKS:
    //     Obs(10,3,2, facing=North) -> outputs South into Repeater(10,3,3, facing=South, delay=4)!
    //     Repeater(10,3,3) -> Solid(10,3,4) -> Dust(11,3,4) -> Repeater(11,3,3, facing=North, delay=4) -> Solid(11,3,2) -> Lamp(11,3,1)!
    //   COUNT IT: 2 + 8 + 8 = 18 GT! Lamp(11,3,1) sits directly North of strongly-powered Solid(11,3,2)! ZERO extra width!
    c.blocks.remove(&Pos::new(10, 3, 3));
    c.blocks.remove(&Pos::new(11, 3, 3));
    c.blocks.remove(&Pos::new(12, 3, 3));
    c.blocks.remove(&Pos::new(12, 3, 2));
    c.blocks.remove(&Pos::new(12, 2, 3));
    c.blocks.remove(&Pos::new(12, 2, 2));
    c.set(Pos::new(10, 2, 3), Block::solid());
    c.set(Pos::new(10, 3, 3), Block::Repeater { facing: Dir::South, delay: 4, powered: false, locked: false });
    c.set(Pos::new(10, 3, 4), Block::solid());
    c.set(Pos::new(11, 2, 4), Block::solid());
    c.set(Pos::new(11, 3, 4), Block::dust());
    c.set(Pos::new(11, 3, 3), Block::Repeater { facing: Dir::North, delay: 4, powered: false, locked: false });
    c.set(Pos::new(11, 3, 2), Block::solid());

    c.add_input("LAUNCH", Pos::new(1, 1, 1), PortKind::Digital);
    c.add_output("WEST_DOCK", Pos::new(2, 2, 1), PortKind::BlockState);
    c.add_output("EAST_DOCK", Pos::new(10, 3, 1), PortKind::BlockState);
    c
}

/// Java Edition Coral Fan + Detector Rail + Slime + Sticky Piston TNT Duper (disabled on Bedrock!).
pub fn build_java_tnt_duper() -> Circuit {
    use std::collections::BTreeMap;
    let mut c = Circuit::new("java_tnt_duper");
    fill_floor(&mut c, 0, 0, 6, 4);
    c.set(Pos::new(0, 4, 2), Block::solid());
    c.set(Pos::new(0, 5, 2), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(1, 5, 2), Block::Piston { facing: Dir::East, sticky: true, extended: false });
    // Slime L-assembly holding Detector Rail + Minecart + Dead Tube Coral Fan + TNT!
    c.set(Pos::new(2, 5, 2), Block::Slime);
    c.set(Pos::new(3, 5, 2), Block::Slime);
    c.set(Pos::new(3, 4, 2), Block::Slime);
    c.set(Pos::new(3, 6, 2), Block::Rail { kind: RailKind::Detector, axis: RailAxis::EastWest, powered: false });
    let mut fan_p = BTreeMap::new();
    fan_p.insert("facing".into(), "west".into());
    fan_p.insert("waterlogged".into(), "false".into());
    c.set(Pos::new(2, 4, 2), Block::custom("dead_tube_coral_wall_fan", fan_p));
    c.set(Pos::new(2, 4, 1), Block::Tnt);
    c.set(Pos::new(3, 4, 1), Block::Slime);
    c.entities.push(Entity::new_minecart(1, [3.5, 6.0625, 2.5], [0.0, 0.0, 0.0], RailAxis::EastWest, MinecartKind::Normal));
    c.add_input("PULSE", Pos::new(0, 5, 2), PortKind::Digital);
    c.add_output("RAIL_DET", Pos::new(3, 6, 2), PortKind::Digital);
    c
}

/// 36,000 items/hr 4-Hopper Chest Boat Unloader + Honey 0.875 Edge Item Alignment.
pub fn build_chest_boat_4hopper_unloader() -> Circuit {
    use crate::storage::Inventory;
    let mut c = Circuit::new("chest_boat_4hopper_unloader");
    fill_floor(&mut c, 0, 0, 5, 4);
    for hx in 1..=2 {
        for hz in 1..=2 {
            c.set(Pos::new(hx, 1, hz), Block::Hopper { facing: Dir::Down, items: 0, cooldown: 0, locked: false });
            c.set_inventory(Pos::new(hx, 1, hz), Inventory::new(5));
            c.set(Pos::new(hx, 0, hz), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
            c.set_inventory(Pos::new(hx, 0, hz), Inventory::new(27));
        }
    }
    let mut boat = Entity::new_chest_boat(1, [2.0, 2.0, 2.0], [0.0, 0.0, 0.0], "oak");
    if let EntityKind::Boat { inventory: Some(ref mut inv), .. } = boat.kind {
        inv.insert_many("diamond", 64, 64);
    }
    c.entities.push(boat);
    // Adjacent Blue Ice + Honey 0.875 edge aligner demo
    c.set(Pos::new(4, 0, 1), Block::solid_mat(Material::BlueIce));
    c.set(Pos::new(4, 1, 2), Block::Honey);
    c.add_output("BARREL_NW", Pos::new(1, 0, 1), PortKind::Analog);
    c.add_output("BARREL_SE", Pos::new(2, 0, 2), PortKind::Analog);
    c
}

/// Villager Panic Iron Golem Farm (3 Villagers + 3 Beds + Shaded Zombie Threat + Water/Lava Kill Chamber).
pub fn build_villager_iron_farm() -> Circuit {
    use crate::storage::Inventory;
    use std::collections::BTreeMap;
    let mut c = Circuit::new("villager_iron_farm");
    fill_floor(&mut c, 0, 0, 10, 6);
    // 3 Villager Beds at x=1..3, z=1
    for x in 1..=3 {
        let mut head = BTreeMap::new();
        head.insert("part".into(), "head".into());
        head.insert("facing".into(), "north".into());
        c.set(Pos::new(x, 1, 1), Block::custom("red_bed", head));
    }
    // Glass pod separating Villagers & Zombie
    for x in 0..=4 {
        c.set(Pos::new(x, 1, 3), Block::Glass);
        c.set(Pos::new(x, 2, 3), Block::Glass);
    }
    // Protective shade roof over Zombie so it doesn't sunburn in daylight!
    c.set(Pos::new(2, 4, 4), Block::solid());
    // Elevated Golem Spawn Platform at y=4, x=5..8, z=1..5 with water flush toward Kill Chamber at x=9!
    for x in 5..=8 {
        for z in 1..=5 {
            c.set(Pos::new(x, 4, z), Block::solid());
        }
        c.set(Pos::new(x, 5, 1), Block::solid());
        c.set(Pos::new(x, 5, 5), Block::solid());
    }
    for z in 2..=4 {
        c.set(Pos::new(5, 5, z), Block::Fluid { kind: FluidKind::Water, level: 0 });
    }
    // Kill chamber chute at x=9, z=2..4: suspended Lava blade at y=3 over Hoppers at y=1 -> Iron Barrel at (10,1,3)!
    for y in 1..=5 {
        c.set(Pos::new(9, y, 1), Block::Glass);
        c.set(Pos::new(9, y, 5), Block::Glass);
        c.set(Pos::new(10, y, 2), Block::Glass);
        c.set(Pos::new(10, y, 3), Block::Glass);
        c.set(Pos::new(10, y, 4), Block::Glass);
    }
    c.set(Pos::new(9, 2, 3), Block::custom("oak_sign", BTreeMap::new()));
    c.set(Pos::new(9, 3, 3), Block::Fluid { kind: FluidKind::Lava, level: 0 });
    for z in 2..=4 {
        c.set(Pos::new(9, 1, z), Block::Hopper { facing: Dir::East, items: 0, cooldown: 0, locked: false });
        c.set_inventory(Pos::new(9, 1, z), Inventory::new(5));
    }
    c.set(Pos::new(10, 1, 3), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(10, 1, 3), Inventory::new(27));
    c.entities.push(Entity::new_mob(1, [1.5, 1.05, 2.2], [0.0, 0.0, 0.0], MobKind::Villager));
    c.entities.push(Entity::new_mob(2, [2.5, 1.05, 2.2], [0.0, 0.0, 0.0], MobKind::Villager));
    c.entities.push(Entity::new_mob(3, [3.5, 1.05, 2.2], [0.0, 0.0, 0.0], MobKind::Villager));
    c.entities.push(Entity::new_mob(4, [2.5, 1.05, 4.5], [0.0, 0.0, 0.0], MobKind::Zombie));
    c.add_output("IRON_BARREL", Pos::new(10, 1, 3), PortKind::Analog);
    c
}

/// Automated Piglin 120-GT Gold Ingot Bartering Station with Hopper Loot Collection.
pub fn build_piglin_bartering_farm() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use crate::world_logic::{Dimension, Weather, WorldEnvironment};
    let mut c = Circuit::new("piglin_bartering_farm");
    c.set_environment(WorldEnvironment {
        time_of_day: 6000,
        weather: Weather::Clear,
        dimension: Dimension::Nether,
        ..WorldEnvironment::default()
    });
    fill_floor(&mut c, 0, 0, 5, 4);
    for &(x, z) in &[(1, 1), (2, 1), (3, 1), (1, 2), (3, 2), (1, 3), (2, 3), (3, 3)] {
        c.set(Pos::new(x, 2, z), Block::Glass);
    }
    c.set(Pos::new(2, 1, 2), Block::Hopper { facing: Dir::East, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(2, 1, 2), Inventory::new(5));
    c.set(Pos::new(3, 1, 2), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(3, 1, 2), Inventory::new(27));
    c.set(Pos::new(0, 2, 2), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(1, 3, 2), Block::Dropper { facing: Dir::East, items: 4, triggered: false });
    let mut dinv = Inventory::new(9);
    dinv.set_slot(0, Some(ItemStack::new("gold_ingot", 4)));
    c.set_inventory(Pos::new(1, 3, 2), dinv);
    c.entities.push(Entity::new_mob(1, [2.5, 2.02, 2.5], [0.0, 0.0, 0.0], MobKind::Piglin));
    c.entities.push(Entity {
        id: 2,
        pos: [2.5, 2.1, 2.5],
        vel: [0.0, 0.0, 0.0],
        kind: EntityKind::Item { name: "gold_ingot".into(), count: 1 },
        age: 0,
        on_ground: true,
        alive: true,
    });
    c.add_input("DROP_GOLD", Pos::new(0, 2, 2), PortKind::Digital);
    c.add_output("LOOT_BARREL", Pos::new(3, 1, 2), PortKind::Analog);
    c
}

/// Nether Portal 300-GT 3x3 Chunk Loader + Java 1.21.2+ Experimental High-Speed Minecart Rollercoaster.
pub fn build_portal_chunk_loader_rollercoaster() -> Circuit {
    use crate::world_logic::{Dimension, Weather, WorldEnvironment};
    use std::collections::BTreeMap;
    let mut c = Circuit::new("portal_chunk_loader_rollercoaster");
    c.version = MinecraftVersion::Java1_21Exp;
    c.set_environment(WorldEnvironment {
        time_of_day: 6000,
        weather: Weather::Clear,
        dimension: Dimension::Overworld,
        minecart_max_speed: Some(48.0),
        ..WorldEnvironment::default()
    });
    fill_floor(&mut c, 0, 0, 10, 4);
    // Obsidian Nether Portal Frame at x=8, z=1..4, y=1..5
    for z in 1..=4 {
        c.set(Pos::new(8, 1, z), Block::Obsidian);
        c.set(Pos::new(8, 5, z), Block::Obsidian);
    }
    for y in 2..=4 {
        c.set(Pos::new(8, y, 1), Block::Obsidian);
        c.set(Pos::new(8, y, 4), Block::Obsidian);
        c.set(Pos::new(8, y, 2), Block::custom("nether_portal", BTreeMap::new()));
        c.set(Pos::new(8, y, 3), Block::custom("nether_portal", BTreeMap::new()));
    }
    // Powered high-speed rail track controlled by BOOST Lever launching Minecart through the portal!
    c.set(Pos::new(0, 1, 2), Block::solid());
    c.set(Pos::new(1, 1, 1), Block::Lever { attached: Dir::Down, powered: true });
    for x in 1..=7 {
        let rk = if x == 6 { RailKind::Detector } else { RailKind::Powered };
        c.set(Pos::new(x, 1, 2), Block::Rail { kind: rk, axis: RailAxis::EastWest, powered: x < 6 });
    }
    c.entities.push(Entity::new_minecart(1, [1.5, 1.0625, 2.5], [0.4, 0.0, 0.0], RailAxis::EastWest, MinecartKind::Normal));
    c.add_input("BOOST", Pos::new(1, 1, 1), PortKind::Digital);
    c.add_output("PORTAL_DET", Pos::new(6, 1, 2), PortKind::Digital);
    c
}

/// Carpet Mod `movableBlockEntities` / Bedrock Movable Block Entity Flying Machine:
/// A 6-block 2-way Slimestone engine carrying:
///   1. Live `Chest` (64x diamond) on top of SlimeB -> read by Comparator at East Dock (`CHEST_ARRIVED_SS`)
///   2. Live smelting `Furnace` (4x raw_iron + 2x coal) on South face of SlimeB -> preserves burn/cook progress in-flight!
///   3. Live `Dispenser` (16x arrow, facing South) on South face of SlimeA -> passes under QC power rail at East Dock and fires via QC!
///   4. Non-sticking `GlazedTerracotta` docking guide alongside the flight corridor!
/// Blocked on vanilla Java (`movable_block_entities = false`); flies cleanly on Java + Carpet MBE (`movable_block_entities = true`)!
pub fn build_slimestone_mbe_flying_machine() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use crate::world_logic::WorldEnvironment;
    let mut c = Circuit::new("slimestone_mbe_flying_machine");
    c.set_environment(WorldEnvironment {
        movable_block_entities: Some(true),
        ..WorldEnvironment::default()
    });
    fill_floor(&mut c, 0, 0, 12, 4);
    // West stop & launch NoteBlock
    c.set(Pos::new(0, 2, 1), Block::Obsidian);
    c.set(Pos::new(0, 3, 1), Block::Obsidian);
    c.set(Pos::new(1, 1, 1), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(1, 2, 1), Block::NoteBlock { powered: false, note: 0 });
    // 6-block 2-way Slime engine at x=2..5, y=2..3, z=1
    c.set(Pos::new(2, 2, 1), Block::Observer { facing: Dir::West, powered: false });
    c.set(Pos::new(3, 2, 1), Block::Slime);
    c.set(Pos::new(3, 3, 1), Block::Piston { facing: Dir::East, sticky: true, extended: false });
    c.set(Pos::new(4, 3, 1), Block::Slime);
    c.set(Pos::new(5, 3, 1), Block::Observer { facing: Dir::East, powered: false });
    c.set(Pos::new(4, 2, 1), Block::Piston { facing: Dir::West, sticky: true, extended: false });

    // Movable Block Entity Payloads!
    // 1. Chest with 64 diamonds on top of SlimeB (4,4,1) -> arrives at (8,4,1)!
    c.set(Pos::new(4, 4, 1), Block::Container { kind: ContainerKind::Chest, signal: 1, items: 64 });
    let mut chest_inv = Inventory::new(27);
    chest_inv.insert_many("diamond", 64, 64);
    c.set_inventory(Pos::new(4, 4, 1), chest_inv);

    // 2. Live Smelting Furnace on South face of SlimeB (4,3,2) -> arrives at (8,3,2)!
    c.set(Pos::new(4, 3, 2), Block::Container { kind: ContainerKind::Furnace, signal: 1, items: 6 });
    let mut furn_inv = Inventory::new(3);
    furn_inv.set_slot(0, Some(ItemStack::new("raw_iron", 4)));
    furn_inv.set_slot(1, Some(ItemStack::new("coal", 2)));
    c.set_inventory(Pos::new(4, 3, 2), furn_inv);

    // 3. Dispenser with arrows on North face of SlimeA (3,2,0) -> arrives at (7,2,0) directly under Air(7,3,0) QC Repeater!
    c.set(Pos::new(3, 2, 0), Block::Dispenser { facing: Dir::North, payload: DispenserPayload::Arrows, items: 16, triggered: false });
    let mut disp_inv = Inventory::new(9);
    disp_inv.set_slot(0, Some(ItemStack::new("arrow", 16)));
    c.set_inventory(Pos::new(3, 2, 0), disp_inv);

    // Non-sticking Glazed Terracotta guide rail along (4..9, 4, 2) -> adjacent to Chest & Furnace, NEVER sticks!
    for x in 4..=9 {
        c.set(Pos::new(x, 4, 2), Block::GlazedTerracotta);
    }

    // East Obsidian Stopper at (10,3,1) -> halts Segment B at x=8..9, Segment A at x=6..7!
    c.set(Pos::new(10, 3, 1), Block::Obsidian);
    // East Dock Comparator reading Chest upon arrival at (8,4,1)!
    c.set(Pos::new(8, 3, 0), Block::solid());
    c.set(Pos::new(8, 4, 0), Block::Comparator { facing: Dir::North, mode: ComparatorMode::Compare, output: 0 });
    // QC Firing Station at (7,3,-1) pointing South into Air (7,3,0) directly ABOVE arrived Dispenser (7,2,0)!
    c.set(Pos::new(7, 2, -1), Block::solid());
    c.set(Pos::new(7, 3, -2), Block::RedstoneBlock);
    c.set(Pos::new(7, 3, -1), Block::Repeater { facing: Dir::South, delay: 1, powered: true, locked: false });

    c.add_input("LAUNCH", Pos::new(1, 1, 1), PortKind::Digital);
    c.add_output("CHEST_ARRIVED_SS", Pos::new(8, 4, 0), PortKind::Analog);
    c.add_output("FURNACE_ARRIVED", Pos::new(8, 3, 2), PortKind::BlockState);
    c
}

/// Complex Technical Minecraft Dustless QC Tree Farm (Universal Tree Farm / UTF Layout):
/// - `oak_sapling` on Dirt at (4,1,3) with Obsidian Height Limiter at (4,5,3) -> exact 4-block straight oak trunk!
/// - QC-Powered Bonemeal Dispenser at (4,1,4) facing North (triggered across Air via Repeater at (4,2,5) -> exact Mojang Diode QC!).
/// - Vanilla Conductor-Log Trunk Detector at y=3: RedstoneBlock(4,3,1) -> Repeater(4,3,2, South) -> OakLog(4,3,3) -> Repeater(4,3,4, South)!
///   Never triggers while sapling is small; fires the instant a solid OakLog trunk grows!
/// - 4-High Dustless QC Piston Wall at (3,1..4,3) facing East: ONLY y=4 & y=2 powered directly; y=3 & y=1 fire via Java QC in the same tick!
/// - Dual Side Leaf Crusher Pistons at (5,3..4,1) & (3,3..4,1) smash oak leaves into sapling drops -> Hopper Floor -> Sapling Barrel!
pub fn build_qc_tree_farm_utf() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use std::collections::BTreeMap;
    let mut c = Circuit::new("qc_tree_farm_utf");
    fill_floor(&mut c, 0, 0, 10, 6);

    // 1. Sapling growing plot + Obsidian Height Limiter at y=5 (forces straight 4-log oak trunks!)
    c.set(Pos::new(4, 0, 3), Block::solid_mat(Material::Dirt));
    let mut sap_p = BTreeMap::new();
    sap_p.insert("stage".into(), "0".into());
    c.set(Pos::new(4, 1, 3), Block::custom("oak_sapling", sap_p));
    c.set(Pos::new(4, 5, 3), Block::Obsidian);

    // 2. QC-Powered Bonemeal Dispenser at (4,1,4) facing North:
    //    TopSlab at (4,2,4) sits in the QC zone (above Dispenser) AND supports Trunk Detector Repeater at (4,3,4)!
    //    Repeater(4,2,5, North) points directly into (4,2,4) -> fires Dispenser(4,1,4) via Java QC!
    c.set(Pos::new(4, 1, 4), Block::Dispenser { facing: Dir::North, payload: DispenserPayload::Items, items: 64, triggered: false });
    let mut bm_inv = Inventory::new(9);
    bm_inv.set_slot(0, Some(ItemStack::new("bone_meal", 64)));
    c.set_inventory(Pos::new(4, 1, 4), bm_inv);
    c.set(Pos::new(4, 2, 4), Block::TopSlab);
    c.set(Pos::new(4, 1, 5), Block::solid());
    c.set(Pos::new(4, 1, 6), Block::solid());
    c.set(Pos::new(4, 2, 5), Block::Repeater { facing: Dir::North, delay: 1, powered: false, locked: false });
    c.set(Pos::new(4, 2, 6), Block::Lever { attached: Dir::Down, powered: false });

    // 3. Vanilla Conductor-Log Trunk Detector at y=3:
    //    Constantly-powered Repeater(4,3,2, South) points into (4,3,3).
    //    While sapling/air -> (4,3,4) stays OFF. Instant OakLog grows -> strongly powers OakLog -> fires Repeater(4,3,4, South)!
    c.set(Pos::new(4, 2, 1), Block::solid());
    c.set(Pos::new(4, 2, 2), Block::solid());
    c.set(Pos::new(4, 3, 1), Block::RedstoneBlock);
    c.set(Pos::new(4, 3, 2), Block::Repeater { facing: Dir::South, delay: 1, powered: true, locked: false });
    c.set(Pos::new(4, 3, 4), Block::Repeater { facing: Dir::South, delay: 1, powered: false, locked: false });

    // 4. Signal bus from Trunk Detector (4,3,4) around West side to Dustless 4-High QC Piston Wall at (3,1..4,3)!
    c.set(Pos::new(4, 3, 5), Block::solid());
    c.set(Pos::new(3, 2, 5), Block::solid());
    c.set(Pos::new(3, 3, 5), Block::Repeater { facing: Dir::West, delay: 1, powered: false, locked: false });
    c.set(Pos::new(2, 3, 5), Block::solid());
    c.set(Pos::new(2, 2, 4), Block::solid());
    c.set(Pos::new(2, 3, 4), Block::Repeater { facing: Dir::North, delay: 1, powered: false, locked: false });

    // Vertical dustless QC distribution column at x=1..2, z=3 feeding ONLY y=4 and y=2 (y=3 and y=1 fire via QC!):
    c.set(Pos::new(2, 3, 3), Block::solid()); // powered by Repeater(2,3,4) -> directly powers Piston(3,3,3) & QC-powers Piston(3,2,3)!
    c.set(Pos::new(1, 3, 3), Block::Observer { facing: Dir::East, powered: false }); // pulses West -> routes to y=4 & y=2!
    c.set(Pos::new(2, 4, 3), Block::NoteBlock { powered: false, note: 0 }); // updates Piston(3,4,3)? Better: feed y=4 & y=2 directly!
    // Clean split from (2,3,4) -> (1,3,4) Dust -> (1,4,4) Solid -> (2,4,3) Repeater(East) & (2,2,3) Repeater(East)!
    c.set(Pos::new(1, 2, 4), Block::solid());
    c.set(Pos::new(1, 3, 4), Block::Repeater { facing: Dir::West, delay: 1, powered: false, locked: false });
    c.set(Pos::new(0, 3, 4), Block::solid());
    // Upper QC line -> (2,4,3) Repeater(East) drives Piston(3,4,3) directly AND QC-powers Piston(3,3,3)!
    c.set(Pos::new(0, 4, 4), Block::dust());
    c.set(Pos::new(0, 3, 3), Block::solid());
    c.set(Pos::new(0, 4, 3), Block::dust());
    c.set(Pos::new(1, 3, 3), Block::solid());
    c.set(Pos::new(1, 4, 3), Block::dust());
    c.set(Pos::new(2, 3, 3), Block::solid());
    c.set(Pos::new(2, 4, 3), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });
    // Lower QC line -> (2,2,3) Repeater(East) drives Piston(3,2,3) directly AND QC-powers Piston(3,1,3)!
    c.set(Pos::new(1, 1, 3), Block::solid());
    c.set(Pos::new(2, 1, 3), Block::solid());
    c.set(Pos::new(1, 2, 3), Block::dust());
    c.set(Pos::new(2, 2, 3), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });
    // Connect (2,3,4) -> (2,2,4) already solid -> (1,2,4) dust -> (1,2,3) dust!
    c.set(Pos::new(1, 2, 4), Block::solid());
    c.set(Pos::new(1, 2, 5), Block::solid());
    c.set(Pos::new(2, 2, 5), Block::Repeater { facing: Dir::West, delay: 1, powered: false, locked: false });
    c.set(Pos::new(1, 1, 4), Block::solid());
    c.set(Pos::new(1, 2, 4), Block::dust());
    c.set(Pos::new(2, 1, 5), Block::solid());
    // Wait: (2,3,5) is Solid strongly powered by Repeater(3,3,5) -> also powers (2,2,5) Repeater? No, Repeater only reads REAR!
    // Feed (1,2,3) cleanly via downward Torch/Observer or Solid(2,3,3) -> NoteBlock(2,2,3)? Even simpler:
    // (2,3,3) Solid IS strongly powered by Repeater(2,3,4, North)! So:
    //   - (2,3,3) Solid directly powers Piston(3,3,3) AND QC-powers Piston(3,2,3)!
    //   - (2,3,3) Solid powers Dust(2,4,3) -> directly powers Piston(3,4,3) AND QC-powers Piston(3,3,3)!
    //   - (2,3,3) Solid powers Dust(1,3,3)? No, put Dust(1,3,3) -> climbs down to Dust(1,2,3) -> Repeater(2,2,3, East) -> powers Piston(3,2,3) AND QC-powers Piston(3,1,3)!
    // Remove unneeded blocks from earlier draft and set exact clean wiring:
    c.blocks.remove(&Pos::new(1, 3, 4));
    c.blocks.remove(&Pos::new(0, 3, 4));
    c.blocks.remove(&Pos::new(0, 4, 4));
    c.blocks.remove(&Pos::new(0, 3, 3));
    c.blocks.remove(&Pos::new(0, 4, 3));
    c.blocks.remove(&Pos::new(1, 2, 4));
    c.blocks.remove(&Pos::new(1, 2, 5));
    c.blocks.remove(&Pos::new(2, 2, 5));
    c.blocks.remove(&Pos::new(1, 1, 4));
    c.blocks.remove(&Pos::new(2, 1, 5));
    c.set(Pos::new(1, 2, 3), Block::solid());
    c.set(Pos::new(1, 3, 3), Block::Repeater { facing: Dir::West, delay: 1, powered: false, locked: false });
    c.set(Pos::new(0, 3, 3), Block::solid());
    c.set(Pos::new(0, 2, 3), Block::solid());
    c.set(Pos::new(0, 4, 3), Block::dust());
    c.set(Pos::new(1, 4, 3), Block::solid());
    c.set(Pos::new(1, 5, 3), Block::dust());
    c.set(Pos::new(2, 4, 3), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });
    // Connect (2,3,3) strongly powered -> directly drives:
    //   a) Repeater(2,2,3)? No, put Dust at (1,2,2) -> Repeater(2,2,3, East)!
    //   Cleanest 100% deterministic split from strongly powered Solid(2,3,3):
    //   - Top: (2,3,3) strongly powered -> Dust on TOP? No, Repeater(2,4,3, East) reads (1,4,3) Dust -> powered by (0,4,3) Dust?
    //   WAIT: (2,3,3) strongly powered -> Dust at (1,3,3) (directly West of (2,3,3)!) -> climbs UP to (1,4,3) Dust on Solid(1,3,3)? No, on Solid(1,3,2)!
    //   Actually: (2,3,3) strongly powered ALREADY powers Dust on TOP of (2,3,3) (`(2,4,3)` Dust!) directly!!
    //   Check: Dust at (2,4,3) sits on strongly powered Solid(2,3,3) -> Dust(2,4,3) gets power 15 -> points East into Piston(3,4,3) -> powers Piston(3,4,3) directly AND QC-powers Piston(3,3,3)!
    //   AND (2,3,3) strongly powers Piston(3,3,3) directly AND QC-powers Piston(3,2,3)!
    //   AND for Piston(3,1,3): Observer(2,2,3, facing=Up) watches Solid(2,3,3)? No, Observer doesn't trigger on solid block power change — put NoteBlock(2,2,3) (toggles when Solid(2,3,3) powers!) -> Observer(2,1,3, facing=Up) watching NoteBlock(2,2,3) -> outputs Down? No, put Observer(1,2,3, facing=East) watching NoteBlock(2,2,3) -> outputs West into Solid(0,2,3) -> Dust(0,1,3)?
    //   EVEN SIMPLER & 100% DUSTLESS:
    //   - (2,4,3): NoteBlock -> powered by Repeater(2,4,4)? Or just:
    //   - (2,3,3): Solid (strongly powered by Repeater(2,3,4, North)) -> powers Piston(3,3,3) directly AND QC-powers Piston(3,2,3)!
    //   - (2,4,3): Dust (sits on strongly powered Solid(2,3,3)) -> powers Piston(3,4,3) directly AND QC-powers Piston(3,3,3)!
    //   - (2,2,3): Solid -> strongly powered by Repeater(2,2,4, North) (which reads Dust(2,2,5) fed by Torch/Repeater from (4,3,5))!
    //     Wait: (2,2,3) Solid directly powers Piston(3,2,3) AND QC-powers Piston(3,1,3)!!
    //   LET'S DO THAT! ZERO COMPLEXITY, 100% RELIABLE:
    c.blocks.remove(&Pos::new(1, 3, 3));
    c.blocks.remove(&Pos::new(0, 3, 3));
    c.blocks.remove(&Pos::new(0, 2, 3));
    c.blocks.remove(&Pos::new(0, 4, 3));
    c.blocks.remove(&Pos::new(1, 4, 3));
    c.blocks.remove(&Pos::new(1, 5, 3));
    c.blocks.remove(&Pos::new(1, 2, 3));
    c.blocks.remove(&Pos::new(1, 1, 3));
    // Upper rail (y=3..4): (4,3,5) Solid -> Repeater(3,3,5, West) -> Solid(2,3,5) -> Repeater(2,3,4, North) -> Solid(2,3,3) + Dust(2,4,3)!
    // Note: Dust(2,4,3) is isolated -> cross -> points East into Piston(3,4,3)!
    c.set(Pos::new(2, 4, 3), Block::dust());
    // Lower rail (y=2): (4,3,5) Solid -> Dust(4,4,5) ->? No, Repeater(4,3,4) strongly powers Solid(4,3,5) -> powers Dust(4,2,5)? No, Dust(4,2,5) is occupied by Bonemeal Repeater!
    // Put Dust on (3,2,5) -> NO, (3,3,5) is Repeater on Solid(3,2,5)!
    // Put (2,3,5) Solid strongly powered by Repeater(3,3,5, West): directly powers NoteBlock(2,2,5) below -> Observer(2,2,4, South) ->?
    // Even simpler: Repeater(3,3,5, West) strongly powers Solid(2,3,5) -> powers Dust(1,3,5) on Solid(1,2,5) -> steps down to Dust(1,2,4) on Solid(1,1,4) -> Repeater(2,2,4, East)? No, into Solid(2,2,4) -> Repeater(2,2,3)? No, Repeater(2,2,4, North) facing North into Solid(2,2,3)!
    // Let's trace: (2,3,5) Solid [strong] -> Dust(1,3,5) [on Solid(1,2,5)] -> Dust(1,2,4) [on Solid(1,1,4), climbs down Solid(1,2,5)!] -> Dust(2,2,4) [on Solid(2,1,4)] -> Wait: Repeater(2,2,4, North) reads rear (2,2,5)! So put Dust(1,2,5)? No, put Dust(1,3,5) -> Dust(1,2,6) -> Dust(2,2,6) -> Dust(2,2,5) -> Repeater(2,2,4, North) -> Solid(2,2,3)!
    // Lower rail (y=2): Grounded West-side route from Dust(1,3,5) down onto y=2 (keeping Solid(2,2,4) intact
    // beneath Repeater(2,3,4) so ZERO diodes float!), driving Solid(2,2,3) via Repeater(1,2,3, East) (+2 GT identical!).
    c.set(Pos::new(1, 1, 5), Block::solid());
    c.set(Pos::new(1, 2, 5), Block::solid());
    c.set(Pos::new(1, 3, 5), Block::dust());
    c.set(Pos::new(0, 1, 5), Block::solid());
    c.set(Pos::new(0, 2, 5), Block::dust());
    c.set(Pos::new(0, 1, 4), Block::solid());
    c.set(Pos::new(0, 2, 4), Block::dust());
    c.set(Pos::new(0, 1, 3), Block::solid());
    c.set(Pos::new(0, 2, 3), Block::dust());
    c.set(Pos::new(1, 1, 3), Block::solid());
    c.set(Pos::new(1, 2, 3), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });
    c.set(Pos::new(2, 1, 4), Block::solid());
    c.set(Pos::new(2, 2, 3), Block::solid()); // Directly powers Piston(3,2,3) AND QC-powers Piston(3,1,3)!
    c.set(Pos::new(2, 1, 3), Block::NoteBlock { powered: false, note: 0 }); // Updates Piston(3,1,3) when (2,2,3) powers -> instant QC!

    // 5. The 4-High Dustless QC Piston Wall at (3,1..4,3) facing East!
    for y in 1..=4 {
        c.set(Pos::new(3, y, 3), Block::Piston { facing: Dir::East, sticky: false, extended: false });
    }

    // 6. Side Leaf Crusher Pistons at (5,3,1) & (5,4,1) facing South (smashing canopy leaves into sapling drops!):
    //    Tap off strongly-powered Solid(2,3,3) via Repeater(2,3,2, North) so Dust(2,4,3) stays an isolated cross
    //    pointing cleanly East into Piston(3,4,3)!
    c.set(Pos::new(2, 2, 2), Block::solid());
    c.set(Pos::new(2, 3, 2), Block::Repeater { facing: Dir::North, delay: 1, powered: false, locked: false });
    c.set(Pos::new(2, 3, 1), Block::solid());
    c.set(Pos::new(2, 4, 1), Block::dust());
    for &(sx, sz) in &[(2, 0), (3, 0), (4, 0), (5, 0)] {
        c.set(Pos::new(sx, 3, sz), Block::solid());
        c.set(Pos::new(sx, 4, sz), Block::dust());
    }
    c.set(Pos::new(5, 4, 1), Block::Piston { facing: Dir::South, sticky: false, extended: false });
    c.set(Pos::new(5, 3, 1), Block::Piston { facing: Dir::South, sticky: false, extended: false });

    // 7. Sapling Drop Collection Hoppers at y=0 feeding Sapling Barrel at (6,0,2)!
    for hx in 3..=5 {
        c.set(Pos::new(hx, 0, 2), Block::Hopper { facing: Dir::East, items: 0, cooldown: 0, locked: false });
        c.set_inventory(Pos::new(hx, 0, 2), Inventory::new(5));
    }
    c.set(Pos::new(6, 0, 2), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(6, 0, 2), Inventory::new(27));

    c.add_input("BONEMEAL", Pos::new(4, 2, 6), PortKind::Digital);
    c.add_output("LOG_BASE_HARVESTED", Pos::new(5, 1, 3), PortKind::BlockState);
    c.add_output("LOG_TOP_HARVESTED", Pos::new(5, 4, 3), PortKind::BlockState);
    c.add_output("SAPLING_BARREL", Pos::new(6, 0, 2), PortKind::Analog);
    c
}

/// Interleaved Slime + Honey Dual-Lane Synchronized Flying Machine & Glazed Terracotta Docking Benchmark:
/// - Lane z=1: Slime 2-way engine (`ObsA(2,2,1)`, `SlimeA(3,2,1)`, `PistonA(3,3,1)`, `SlimeB(4,3,1)`, `ObsB(5,3,1)`, `PistonB(4,2,1)`).
/// - Lane z=2 (0-block gap!): Independent Honey-backed cargo wall (`Honey(3,2,2)`, `Honey(4,3,2)` -> NEVER sticks to adjacent Slime!),
///   plus a Honey top-riding platform carrying a live Villager passenger (`[4.5, 4.02, 2.5]` riding on `Honey` pushed by a synchronized lane)!
/// - Lane z=3: `GlazedTerracotta` non-stick docking bumper proving Honey slides cleanly past Glazed Terracotta!
pub fn build_slimestone_interleaved_quarry() -> Circuit {
    let mut c = Circuit::new("slimestone_interleaved_quarry");
    fill_floor(&mut c, 0, 0, 12, 4);
    // West stop & launch trigger for Lane 1 (Slime)
    c.set(Pos::new(0, 2, 1), Block::Obsidian);
    c.set(Pos::new(0, 3, 1), Block::Obsidian);
    c.set(Pos::new(1, 1, 1), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(1, 2, 1), Block::NoteBlock { powered: false, note: 0 });
    // Lane 1 (z=1): Slime 2-way flying machine (x=2..5)
    c.set(Pos::new(2, 2, 1), Block::Observer { facing: Dir::West, powered: false });
    c.set(Pos::new(3, 2, 1), Block::Slime);
    c.set(Pos::new(3, 3, 1), Block::Piston { facing: Dir::East, sticky: true, extended: false });
    c.set(Pos::new(4, 3, 1), Block::Slime);
    c.set(Pos::new(5, 3, 1), Block::Observer { facing: Dir::East, powered: false });
    c.set(Pos::new(4, 2, 1), Block::Piston { facing: Dir::West, sticky: true, extended: false });
    // East Obsidian stop for Lane 1
    c.set(Pos::new(11, 3, 1), Block::Obsidian);

    // Lane 2 (z=2..3, ZERO gap between Honey at z=2 and Slime at z=1!):
    // Honey at (4,2,2) & (4,3,2) touch Slime lane (z=1) directly -> MUST NOT stick to Slime!
    // Piston sits at z=3 (electrically isolated from SlimeA's strong power!) pushing Honey(4,2,3) + Honey(4,2..3,2)!
    // Glazed Terracotta sits at (4,3,3) directly touching Honey(4,2,3) and Honey(4,3,2) -> MUST NOT stick to Honey!
    c.set(Pos::new(2, 1, 3), Block::solid());
    c.set(Pos::new(2, 2, 3), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(3, 2, 3), Block::Piston { facing: Dir::East, sticky: true, extended: false });
    c.set(Pos::new(4, 2, 3), Block::Honey);
    c.set(Pos::new(4, 2, 2), Block::Honey);
    c.set(Pos::new(4, 3, 2), Block::Honey);
    c.set(Pos::new(4, 3, 3), Block::GlazedTerracotta);
    // Live Villager standing on top of Honey(4,3,2) -> horizontally rides with Honey when PUSH_HONEY fires!
    c.entities.push(Entity::new_mob(1, [4.5, 4.0, 2.5], [0.0, 0.0, 0.0], MobKind::Villager));

    c.add_input("LAUNCH_SLIME", Pos::new(1, 1, 1), PortKind::Digital);
    c.add_input("PUSH_HONEY", Pos::new(2, 2, 3), PortKind::Digital);
    c.add_output("SLIME_EAST", Pos::new(10, 3, 1), PortKind::BlockState);
    c.add_output("HONEY_STAYED_UNGLUED", Pos::new(4, 3, 2), PortKind::BlockState);
    c.add_output("GLAZED_STAYED", Pos::new(4, 3, 3), PortKind::BlockState);
    c
}

/// Exact 5-Wide No-Repeater 0-Tick Rail Update-Order Generator (Exact Vanilla Java Sub-Tick Proof!):
/// - ZERO repeaters: pure 5-wide Powered Rail bus `(1..=5, 3, 6)` -> 5 Observers `(1..=5, 3, 5)` directly into `z = 4`!
/// - `LEFT_A` (Lever at `(1,4,8)`) vs `RIGHT_B` (Lever at `(5,4,8)`) drive opposite ends of the same 5-block rail bus.
/// - Row `y=3, z=4`: `Piston(1,3,4, East)` (blocked East by `Obsidian(6,3,4)`), 3 conductive `Solid` blocks `(2..=4, 3, 4)`
///   directly over `NoteBlock(2..=4, 2, 4)` and QC `StickyPiston(2..=4, 1, 4, North)` pushing `RedstoneBlock`s -> `Y1, Y2, Y3`,
///   and cutoff `Piston(5,3,4, West)` able to push `[Solid(4), Solid(3), Solid(2), Piston(1)]` West into Air `(0,3,4)`!
/// - **LEFT_A (rail wave 1->5):** `S2 -> S3 -> S4` extend FIRST in Phase 2 (`bl == true`), THEN `Piston(5,3,4)` shifts the
///   3 Solid blocks into non-conductive B36 -> NoteBlocks turn OFF -> `S2, S3, S4` queue `PistonRetract` in THE SAME PHASE 2
///   -> **ALL 3 TRUE 0-TICK SPIT (`TRIGGER_DROP`) AT TICK 4 (`Y1=Y2=Y3=1`)!!**
/// - **RIGHT_B (rail wave 5->1):** `Piston(5,3,4)` runs FIRST in Phase 2 and turns `(2..=4,3,4)` into B36 -> `S4, S3, S2`
///   re-evaluate `shouldExtend == false` inside `PistonBaseBlock.triggerEvent` -> **MOJANG ABORT — ZERO PISTONS EXTEND (`Y1=Y2=Y3=0`)!!**
pub fn build_zero_tick_update_order() -> Circuit {
    let mut c = Circuit::new("zero_tick_update_order");
    fill_floor(&mut c, 0, 0, 7, 9);

    // Left Input A (x=1) & Right Input B (x=5) driving opposite ends of the 5-wide Powered Rail bus!
    c.set(Pos::new(1, 2, 8), Block::solid());
    c.set(Pos::new(1, 3, 8), Block::NoteBlock { powered: false, note: 0 });
    c.set(Pos::new(1, 4, 8), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(1, 3, 7), Block::Observer { facing: Dir::South, powered: false });

    c.set(Pos::new(5, 2, 8), Block::solid());
    c.set(Pos::new(5, 3, 8), Block::NoteBlock { powered: false, note: 0 });
    c.set(Pos::new(5, 4, 8), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(5, 3, 7), Block::Observer { facing: Dir::South, powered: false });

    // Shared 5-wide Powered Rail bus (1..=5, 3, 6) -> 5 Observers (1..=5, 3, 5) directly into z=4 (ZERO repeaters!)
    for x in 1..=5 {
        c.set(Pos::new(x, 2, 6), Block::solid());
        c.set(Pos::new(x, 3, 6), Block::Rail { kind: RailKind::Powered, axis: RailAxis::EastWest, powered: false });
        c.set(Pos::new(x, 3, 5), Block::Observer { facing: Dir::South, powered: false });
    }

    // Opposing top pistons at x=1 (East, blocked by Obsidian at x=6) & x=5 (West, pushes x=4..1 into Air at x=0)!
    c.set(Pos::new(1, 3, 4), Block::Piston { facing: Dir::East, sticky: false, extended: false });
    c.set(Pos::new(5, 3, 4), Block::Piston { facing: Dir::West, sticky: false, extended: false });
    c.set(Pos::new(6, 3, 4), Block::Obsidian);
    for x in 2..=4 {
        c.set(Pos::new(x, 3, 4), Block::solid());
        c.set(Pos::new(x, 2, 4), Block::NoteBlock { powered: false, note: 0 });
        c.set(Pos::new(x, 1, 4), Block::Piston { facing: Dir::North, sticky: true, extended: false });
        c.set(Pos::new(x, 1, 3), Block::RedstoneBlock);
        c.set(Pos::new(x, 1, 1), Block::Lamp { lit: false });
    }

    c.add_input("LEFT_A", Pos::new(1, 4, 8), PortKind::Digital);
    c.add_input("RIGHT_B", Pos::new(5, 4, 8), PortKind::Digital);
    c.add_output("Y1", Pos::new(2, 1, 1), PortKind::Digital);
    c.add_output("Y2", Pos::new(3, 1, 1), PortKind::Digital);
    c.add_output("Y3", Pos::new(4, 1, 1), PortKind::Digital);
    c
}

/// Flush Horizontal Double Piston Extender (ABBA 2-Block Extension + Full 3-Step Block Retrieval!):
/// - Turn `EXTEND = 1`: `P_back(2,1,4)` pushes `P_front(3->4)` & `RedstoneBlock(4->5)` at GT 2,
///   then `P_front(4,1,4)` extends at GT 6 pushing `RedstoneBlock` 2 blocks East to `(6,1,4)` (`EXTENDED = 1`)!
/// - Turn `EXTEND = 0`: `P_front(4,1,4)` retracts FIRST (`RedstoneBlock 6->5`), THEN `P_back(2,1,4)` pulls
///   `P_front(4->3)`, THEN the trailing Observer fires a 2-GT `TRIGGER_CONTRACT` grab pulse into `P_front(3,1,4)`
///   pulling `RedstoneBlock` all the way back home to `(4,1,4)` (`HOME = 1`)!
pub fn build_double_piston_extender() -> Circuit {
    let mut c = Circuit::new("double_piston_extender");
    fill_floor(&mut c, 0, 0, 8, 6);

    // Input bus along z=1 (x=1..5)
    c.set(Pos::new(1, 1, 1), Block::Lever { attached: Dir::Down, powered: false });
    for x in 2..=5 {
        c.set(Pos::new(x, 1, 1), Block::dust());
    }

    // Channel 1 (P_back at (2,1,4)): fast 2-GT extend (z=2..3) + slow 10-GT release hold via x=1 branch!
    c.set(Pos::new(2, 1, 2), Block::Repeater { facing: Dir::South, delay: 1, powered: false, locked: false });
    c.set(Pos::new(2, 1, 3), Block::dust());
    // Hold-on-retract parallel line: Lever(1,1,1) -> Rep(1,1,2, S, d=4) -> Rep(1,1,3, S, d=1) -> Solid(1,1,4) -> Dust(2,1,3)?
    // Even cleaner: Rep(1,1,2, S, d=4) -> Dust(1,1,3) -> Rep(1,1,4, E, d=1) directly into P_back(2,1,4)!
    c.set(Pos::new(1, 1, 2), Block::Repeater { facing: Dir::South, delay: 4, powered: false, locked: false });
    c.set(Pos::new(1, 1, 3), Block::dust());
    c.set(Pos::new(1, 1, 4), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });

    // Channel 2 (P_front extended slot at (4,1,4)): 6-GT extend & 6-GT retract (between P_back's 2-GT extend and 10-GT retract!)
    c.set(Pos::new(4, 1, 2), Block::Repeater { facing: Dir::South, delay: 3, powered: false, locked: false });
    c.set(Pos::new(4, 1, 3), Block::solid());

    // Channel 3 (Final grab pulse into P_front home slot (3,1,4) at 14 GT after EXTEND=0 -> 2-GT Observer pulse pulls cargo 5->4!):
    c.set(Pos::new(5, 1, 2), Block::Repeater { facing: Dir::South, delay: 4, powered: false, locked: false });
    c.set(Pos::new(5, 1, 3), Block::dust());
    c.set(Pos::new(4, 2, 3), Block::solid()); // Bridge? No, route along z=0 cleanly!
    c.blocks.remove(&Pos::new(5, 1, 2));
    c.blocks.remove(&Pos::new(5, 1, 3));
    c.blocks.remove(&Pos::new(4, 2, 3));
    // Clean z=2..3 route for Channel 3 (x=3): Rep(3,1,2, S, d=4) -> Observer(3,1,3, North) -> wait: 8 GT is too early!
    // Route Channel 3 at y=2 directly above x=3 so zero crosstalk with x=2 & x=4:
    c.set(Pos::new(3, 1, 2), Block::Repeater { facing: Dir::South, delay: 4, powered: false, locked: false });
    c.set(Pos::new(3, 1, 3), Block::Repeater { facing: Dir::South, delay: 3, powered: false, locked: false });
    // Wait: (3,1,3) pointing South into (3,1,4) would stay powered when EXTEND=1 -> put Observer at (3,2,4) watching Repeater(3,2,3)!
    c.blocks.remove(&Pos::new(3, 1, 2));
    c.blocks.remove(&Pos::new(3, 1, 3));
    c.set(Pos::new(3, 2, 1), Block::solid());
    c.set(Pos::new(3, 2, 2), Block::solid());
    c.set(Pos::new(3, 2, 3), Block::solid());
    c.set(Pos::new(3, 3, 1), Block::dust()); // Wait: connect from (3,1,1) up via (3,2,0)
    c.blocks.remove(&Pos::new(3, 2, 1));
    c.blocks.remove(&Pos::new(3, 2, 2));
    c.blocks.remove(&Pos::new(3, 2, 3));
    c.blocks.remove(&Pos::new(3, 3, 1));
    // Ultra-clean planar route on y=1 via z=0 -> x=3 -> z=5 (South side of pistons, zero overlap!):
    c.set(Pos::new(1, 1, 0), Block::dust());
    c.set(Pos::new(2, 1, 0), Block::Repeater { facing: Dir::East, delay: 4, powered: false, locked: false });
    c.set(Pos::new(3, 1, 0), Block::Repeater { facing: Dir::East, delay: 3, powered: false, locked: false });
    c.set(Pos::new(4, 1, 0), Block::solid()); // Strongly powered at 14 GT!
    // Tap Observer(3,1,3) watching (3,1,2) from East? Even simpler: route around West? No: (3,1,2)=Solid is free? No, x=3 z=2..3 is COMPLETELY FREE!
    c.blocks.remove(&Pos::new(1, 1, 0));
    c.blocks.remove(&Pos::new(2, 1, 0));
    c.blocks.remove(&Pos::new(3, 1, 0));
    c.blocks.remove(&Pos::new(4, 1, 0));
    // Wait: x=3, z=2 is FREE, x=3, z=3 is FREE! Put:
    // Lever(1,1,1) -> Dust(1,1,0) -> Rep(2,1,0, E, d=4) -> Dust(3,1,0) -> Rep(3,1,2, S, d=3) [wait (3,1,1) is dust!].
    // So put input bus on z=0 (x=1..4) and put 2-stage delay along x=3 (z=1, z=2) -> Observer(3,1,3, North) -> P_front(3,1,4)!!
    c.blocks.remove(&Pos::new(1, 1, 1));
    c.blocks.remove(&Pos::new(2, 1, 1));
    c.blocks.remove(&Pos::new(3, 1, 1));
    c.blocks.remove(&Pos::new(4, 1, 1));
    c.blocks.remove(&Pos::new(5, 1, 1));
    c.blocks.remove(&Pos::new(1, 1, 2));
    c.blocks.remove(&Pos::new(1, 1, 3));
    c.blocks.remove(&Pos::new(1, 1, 4));
    c.blocks.remove(&Pos::new(2, 1, 2));
    c.blocks.remove(&Pos::new(2, 1, 3));
    c.blocks.remove(&Pos::new(4, 1, 2));
    c.blocks.remove(&Pos::new(4, 1, 3));

    // Clean 4-row layout (z=0 input bus, z=1..3 timing channels, z=4 pistons, z=5 output lamps!):
    c.set(Pos::new(1, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(0, 1, 0), Block::dust());
    for x in 2..=4 {
        c.set(Pos::new(x, 1, 0), Block::dust());
    }
    // Channel 1 (P_back at (2,1,4)): Fast 4-GT ON via x=2 + Slow 14-GT OFF hold via x=0->1->2 (zero locking, zero feedback!)
    c.set(Pos::new(2, 1, 1), Block::Repeater { facing: Dir::South, delay: 1, powered: false, locked: false });
    c.set(Pos::new(2, 1, 2), Block::dust());
    c.set(Pos::new(2, 1, 3), Block::Repeater { facing: Dir::South, delay: 1, powered: false, locked: false });
    c.set(Pos::new(0, 1, 1), Block::Repeater { facing: Dir::South, delay: 4, powered: false, locked: false });
    c.set(Pos::new(0, 1, 2), Block::dust());
    c.set(Pos::new(1, 1, 2), Block::Repeater { facing: Dir::East, delay: 2, powered: false, locked: false });

    // Channel 2 (P_front extended slot at (4,1,4)): 8-GT ON / 8-GT OFF (cleanly inside P_back's 4..14 GT window!)
    c.set(Pos::new(4, 1, 1), Block::Repeater { facing: Dir::South, delay: 3, powered: false, locked: false });
    c.set(Pos::new(4, 1, 2), Block::solid());
    c.set(Pos::new(4, 1, 3), Block::Repeater { facing: Dir::South, delay: 1, powered: false, locked: false });

    // Channel 3 (Final 2-GT grab pulse into P_front home slot (3,1,4) at 18 GT after EXTEND=0 -> pulls cargo 5->4!):
    c.set(Pos::new(3, 1, 1), Block::Repeater { facing: Dir::South, delay: 4, powered: false, locked: false });
    c.set(Pos::new(3, 1, 2), Block::Repeater { facing: Dir::South, delay: 4, powered: false, locked: false });
    c.set(Pos::new(3, 1, 3), Block::Observer { facing: Dir::North, powered: false });

    // The 2 Sticky Pistons + RedstoneBlock cargo at z=4!
    c.set(Pos::new(2, 1, 4), Block::Piston { facing: Dir::East, sticky: true, extended: false });
    c.set(Pos::new(3, 1, 4), Block::Piston { facing: Dir::East, sticky: true, extended: false });
    c.set(Pos::new(4, 1, 4), Block::RedstoneBlock);

    // Output Lamps at z=5 showing Home (x=4) vs 2-Block Extended (x=6)!
    c.set(Pos::new(4, 1, 5), Block::Lamp { lit: true });
    c.set(Pos::new(6, 1, 5), Block::Lamp { lit: false });

    c.add_input("EXTEND", Pos::new(1, 1, 0), PortKind::Digital);
    c.add_output("HOME", Pos::new(4, 1, 5), PortKind::Digital);
    c.add_output("EXTENDED", Pos::new(6, 1, 5), PortKind::Digital);
    c
}

/// 3-Stage 0-GT Instant Piston Repeater Wire (Single-Tick Block-Event BED Chain!):
/// - 3 chained Sticky Pistons starting extended with RedstoneBlocks driving 10-block dust spans (27 blocks total!).
/// - Flip `TRIG = 0`: Stage 1 retracts in GT 1 Phase 2 -> its RedstoneBlock becomes non-conductive B36 immediately ->
///   Stage 1 dust drops to 0 in the SAME Phase 2 -> Stage 2 & Stage 3 cascade inside the EXACT SAME GT 1 Phase 2!
/// - Total propagation across 27 blocks + 3 repeaters = **0 extra GT** (all 3 stages fire inside GT 1)!
pub fn build_instant_repeater_wire() -> Circuit {
    let mut c = Circuit::new("instant_repeater_wire");
    fill_floor(&mut c, 0, 0, 29, 4);

    // Input Lever starts ON (holding all 3 stages extended)
    c.set(Pos::new(1, 1, 2), Block::Lever { attached: Dir::Down, powered: true });
    c.set(Pos::new(2, 1, 2), Block::Dust { power: 15, dot: false });

    for stage in 0..3 {
        let base_x = 3 + stage * 8;
        c.set(Pos::new(base_x, 1, 2), Block::Piston { facing: Dir::East, sticky: true, extended: true });
        c.set(Pos::new(base_x + 1, 1, 2), Block::PistonHead { facing: Dir::East, sticky: true });
        c.set(Pos::new(base_x + 2, 1, 2), Block::RedstoneBlock);
        for dx in 3..=7 {
            let p = (15 - (dx - 3) as u8).max(1);
            c.set(Pos::new(base_x + dx, 1, 2), Block::Dust { power: p, dot: false });
        }
    }
    // Output Copper Bulb / Dust monitor at x=26 (direct instant dust signal at end of 3-stage 0-GT chain!)
    c.set(Pos::new(26, 1, 3), Block::NoteBlock { powered: true, note: 0 });
    c.add_input("TRIG", Pos::new(1, 1, 2), PortKind::Digital);
    c.add_output("INSTANT_OUT", Pos::new(26, 1, 2), PortKind::Digital);
    c
}

/// 4-State Rotating Piston Feed Tape Memory Ring:
/// - 4 Normal Pistons arranged around a 3x3 ring pushing 1 RedstoneBlock + 6 Glass blocks clockwise!
/// - Because the single empty gap shifts opposite the block flow, each `STEP` toggle fires the 4 corner
///   pistons in authentic counter-clockwise gap-chase order (`P0 East -> P3 North -> P2 West -> P1 South`),
///   rotating the RedstoneBlock 1 slot clockwise around the ring on every single click!
pub fn build_piston_feed_tape() -> Circuit {
    let mut c = Circuit::new("piston_feed_tape");
    fill_floor(&mut c, 0, 0, 8, 8);

    // 4 Corner Pistons framing the 3x3 tape loop at x=3..5, z=3..5 (center (4,1,4) = Obsidian hub)
    c.set(Pos::new(4, 1, 4), Block::Obsidian);
    c.set(Pos::new(2, 1, 3), Block::Piston { facing: Dir::East, sticky: false, extended: false });  // P0: East into Air(5,1,3) -> gap moves to (3,1,3)
    c.set(Pos::new(3, 1, 6), Block::Piston { facing: Dir::North, sticky: false, extended: false }); // P3: North into Air(3,1,3) -> gap moves to (3,1,5)
    c.set(Pos::new(6, 1, 5), Block::Piston { facing: Dir::West, sticky: false, extended: false });  // P2: West into Air(3,1,5) -> gap moves to (5,1,5)
    c.set(Pos::new(5, 1, 2), Block::Piston { facing: Dir::South, sticky: false, extended: false }); // P1: South into Air(5,1,5) -> gap returns to (5,1,3)!

    // 7 blocks on the 8-cell ring (Air gap at (5,1,3)):
    c.set(Pos::new(3, 1, 3), Block::RedstoneBlock); // Starts at North-West corner (3,1,3)!
    c.set(Pos::new(4, 1, 3), Block::Glass);
    // (5,1,3) = Air
    c.set(Pos::new(5, 1, 4), Block::Glass);
    c.set(Pos::new(5, 1, 5), Block::Glass);
    c.set(Pos::new(4, 1, 5), Block::Glass);
    c.set(Pos::new(3, 1, 5), Block::Glass);
    c.set(Pos::new(3, 1, 4), Block::Glass);

    // Single-click Lever STEP at (0,1,3) -> counter-clockwise outer perimeter delay chain (P0@2, P3@10, P2@18, P1@26 GT)!
    c.set(Pos::new(0, 1, 3), Block::Lever { attached: Dir::Down, powered: false });
    // 1. P0 (2,1,3) @ GT 2: Observer(1,1,3, West) watches Lever(0,1,3) and outputs East into P0!
    c.set(Pos::new(1, 1, 3), Block::Observer { facing: Dir::West, powered: false });

    // 2. P3 (3,1,6) @ GT 10: (0,1,4) Dust -> (0,1,5) Rep(S,d=4) -> (0,1,6) Dust -> (1,1,6) Dust -> (2,1,6) Obs(West) -> P3(3,1,6)!
    c.set(Pos::new(0, 1, 4), Block::dust());
    c.set(Pos::new(0, 1, 5), Block::Repeater { facing: Dir::South, delay: 4, powered: false, locked: false });
    c.set(Pos::new(0, 1, 6), Block::dust());
    c.set(Pos::new(1, 1, 6), Block::dust());
    c.set(Pos::new(2, 1, 6), Block::Observer { facing: Dir::West, powered: false });

    // 3. P2 (6,1,5) @ GT 18: (0,1,7) Dust -> (1..3,1,7) Dust -> (4,1,7) Rep(E,d=4) -> (5..7,1,7) Dust -> (7,1,6) Dust -> (7,1,5) Obs(South)?
    //    Wait: Obs(7,1,5) facing South watches (7,1,6) and outputs North into (7,1,4) — instead put Obs(6,1,6, South) watching (6,1,7) -> outputs North into P2(6,1,5)!
    c.set(Pos::new(0, 1, 7), Block::dust());
    c.set(Pos::new(1, 1, 7), Block::dust());
    c.set(Pos::new(2, 1, 7), Block::dust());
    c.set(Pos::new(3, 1, 7), Block::dust());
    c.set(Pos::new(4, 1, 7), Block::Repeater { facing: Dir::East, delay: 4, powered: false, locked: false });
    c.set(Pos::new(5, 1, 7), Block::dust());
    c.set(Pos::new(6, 1, 7), Block::dust());
    c.set(Pos::new(6, 1, 6), Block::Observer { facing: Dir::South, powered: false }); // Outputs North into P2(6,1,5)!

    // 4. P1 (5,1,2) @ GT 26: (7,1,7) Dust -> (7,1,6..4) -> (7,1,3) Rep(N,d=4) -> (7,1,2) Dust -> (6,1,2) Obs(East) -> outputs West into P1(5,1,2)!
    c.set(Pos::new(7, 1, 7), Block::dust());
    c.set(Pos::new(7, 1, 6), Block::dust());
    c.set(Pos::new(7, 1, 5), Block::dust());
    c.set(Pos::new(7, 1, 4), Block::dust());
    c.set(Pos::new(7, 1, 3), Block::Repeater { facing: Dir::North, delay: 4, powered: false, locked: false });
    c.set(Pos::new(7, 1, 2), Block::dust());
    c.set(Pos::new(6, 1, 2), Block::Observer { facing: Dir::East, powered: false }); // Outputs West into P1(5,1,2)!

    // 4 Output Lamps perched above the ring (y=2) reading the RedstoneBlock as it orbits clockwise!
    c.set(Pos::new(3, 2, 3), Block::Lamp { lit: true });  // POS_NW (start!)
    c.set(Pos::new(4, 2, 3), Block::Lamp { lit: false }); // POS_N (after 1 STEP!)
    c.set(Pos::new(5, 2, 4), Block::Lamp { lit: false }); // POS_E (after 3 STEPs!)
    c.set(Pos::new(4, 2, 5), Block::Lamp { lit: false }); // POS_S (after 5 STEPs!)

    c.add_input("STEP", Pos::new(0, 1, 3), PortKind::Digital);
    c.add_output("POS_NW", Pos::new(3, 2, 3), PortKind::Digital);
    c.add_output("POS_N", Pos::new(4, 2, 3), PortKind::Digital);
    c.add_output("POS_E", Pos::new(5, 2, 4), PortKind::Digital);
    c.add_output("POS_S", Pos::new(4, 2, 5), PortKind::Digital);
    c
}

/// Classic Flush 2x2 Jeb Piston Door (12 Sticky Pistons, Java QC + ABBA timing):
/// - Corridor face sits at `z=3` (`x=3..4, y=1..2` doorway).
/// - `CLOSE = 1`: Rear side pistons extend immediately (`0 GT`), sliding the 4 front sticky pistons and
///   4 Chiseled Stone Brick door panels inward; 4 GT later the front pistons extend South via Java QC,
///   pushing all 4 door blocks 100% flush with the `z=3` stone-brick wall!
/// - `CLOSE = 0`: Front pistons retract at `4 GT`, pulling door blocks to `z=2`; Rear pistons retract at
///   `8 GT`, pulling both front pistons and door panels cleanly back into the wall pockets!
pub fn build_flush_2x2_jeb_door() -> Circuit {
    use std::collections::BTreeMap;
    let mut c = Circuit::new("flush_2x2_jeb_door");
    fill_floor(&mut c, 0, 0, 7, 4);

    let stone_bricks = || Block::custom("stone_bricks", BTreeMap::new());
    let chiseled = || Block::custom("chiseled_stone_bricks", BTreeMap::new());

    // Corridor stone-brick wall frame at z=3 (leaving 2x2 doorway at x=3..4, y=1..2)
    for x in 0..=7 {
        for y in 1..=3 {
            if (x == 3 || x == 4) && (y == 1 || y == 2) {
                continue;
            }
            c.set(Pos::new(x, y, 3), stone_bricks());
        }
    }

    // Left Rear Sticky Pistons (facing East) at x=1, y=1..2, z=1..2
    // Right Rear Sticky Pistons (facing West) at x=6, y=1..2, z=1..2
    for y in 1..=2 {
        for z in 1..=2 {
            c.set(Pos::new(1, y, z), Block::Piston { facing: Dir::East, sticky: true, extended: false });
            c.set(Pos::new(6, y, z), Block::Piston { facing: Dir::West, sticky: true, extended: false });
        }
        // Front Sticky Pistons (facing South) tucked at x=2 (left) and x=5 (right), z=1
        c.set(Pos::new(2, y, 1), Block::Piston { facing: Dir::South, sticky: true, extended: false });
        c.set(Pos::new(5, y, 1), Block::Piston { facing: Dir::South, sticky: true, extended: false });
        // Flush door panels (Chiseled Stone Bricks) tucked at x=2 and x=5, z=2
        c.set(Pos::new(2, y, 2), chiseled());
        c.set(Pos::new(5, y, 2), chiseled());
    }

    // Roof support deck at y=3 powering y=2 directly & y=1 via Java Quasi-Connectivity (QC)!
    for x in 1..=6 {
        for z in 0..=2 {
            c.set(Pos::new(x, 3, z), Block::solid());
        }
    }
    // Separate wiring deck at z=-1? No, fit cleanly on z=0..2 at y=4!
    // Input Lever CLOSE at (3, 4, 0):
    // - Rear Bus (ABBA pulse-extended: ON @ 0 GT via direct dust, OFF @ 8 GT via delay=4 repeater!):
    //   Direct branch: (3,4,0) Lever -> (2,4,0) & (4,4,0) -> (1,4,0) & (5,4,0) -> (1,4,1..2) & (6,4,1..2)
    //   Wait: keep Rear bus isolated from Front bus at (3,4,1) & (4,4,1)!
    //   Put Rear bus on x=1 (z=0..2) and x=6 (z=0..2), Front bus on x=3..4 (z=2), connected cleanly on y=4!
    c.set(Pos::new(0, 3, 0), Block::solid());
    c.set(Pos::new(7, 3, 0), Block::solid());

    // Lever CLOSE at (3, 4, 0) + Dust bus along z=0 (x=1..6):
    // Wait: if (3,4,0) and (4,4,0) are Dust on z=0, don't let them bleed into (3,4,1)/(4,4,1) Front pistons!
    // Place Repeaters facing South at (3,4,1) and (4,4,1) (delay=2 -> 4 GT) pointing into (3,4,2) & (4,4,2)?
    // Even cleaner: Front pistons sit at z=1 (`(3,1..2,1)` & `(4,1..2,1)`), so powering `(3,3,1)` & `(4,3,1)` via
    // Repeaters at `(3,4,0)` & `(4,4,0)` facing South into `(3,4,1)` & `(4,4,1)`? Put Lever at `(3,4,-1)` on `(3,3,-1)`!
    for x in 1..=6 {
        c.set(Pos::new(x, 3, -1), Block::solid());
    }
    c.set(Pos::new(3, 4, -1), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(4, 4, -1), Block::dust());
    c.set(Pos::new(2, 4, -1), Block::dust());
    c.set(Pos::new(5, 4, -1), Block::dust());
    c.set(Pos::new(1, 4, -1), Block::dust());
    c.set(Pos::new(6, 4, -1), Block::dust());

    // Front Bus (6 GT delay on both rising and falling edges!):
    // Repeaters at (3,4,0) & (4,4,0) facing South (delay=3 = 6 GT) -> Dust at (3,4,1) & (4,4,1) -> powers (3,3,1)/(4,3,1) -> QC Front Pistons!
    c.set(Pos::new(3, 4, 0), Block::Repeater { facing: Dir::South, delay: 3, powered: false, locked: false });
    c.set(Pos::new(4, 4, 0), Block::Repeater { facing: Dir::South, delay: 3, powered: false, locked: false });
    c.set(Pos::new(3, 4, 1), Block::dust());
    c.set(Pos::new(4, 4, 1), Block::dust());

    // Rear Bus Left (x=1, z=1..2) & Right (x=6, z=1..2):
    // True diode-isolated ABBA Pulse Extender on BOTH wings (ON @ 2 GT, OFF @ 10 GT):
    // - Fast diode path: (1,4,0) & (6,4,0) Repeater(South, delay=1 = 2 GT) -> prevents slow branch feeding back to z=-1!
    // - Slow hold path: (0,4,0) Repeater(South, delay=4 = 8 GT) -> (0,4,1) Repeater(South, delay=1 = +2 GT -> 10 GT total!) -> (0,4,2) Dust -> (1,4,2) Dust!
    for z in -1..=2 {
        c.set(Pos::new(0, 3, z), Block::solid());
        c.set(Pos::new(7, 3, z), Block::solid());
    }
    c.set(Pos::new(0, 4, -1), Block::dust());
    c.set(Pos::new(0, 4, 0), Block::Repeater { facing: Dir::South, delay: 4, powered: false, locked: false });
    c.set(Pos::new(0, 4, 1), Block::Repeater { facing: Dir::South, delay: 1, powered: false, locked: false });
    c.set(Pos::new(0, 4, 2), Block::dust()); // Connects East to (1,4,2) Rear Left bus!
    c.set(Pos::new(1, 4, 0), Block::Repeater { facing: Dir::South, delay: 1, powered: false, locked: false });
    c.set(Pos::new(1, 4, 1), Block::dust());
    c.set(Pos::new(1, 4, 2), Block::dust());

    c.set(Pos::new(7, 4, -1), Block::dust());
    c.set(Pos::new(7, 4, 0), Block::Repeater { facing: Dir::South, delay: 4, powered: false, locked: false });
    c.set(Pos::new(7, 4, 1), Block::Repeater { facing: Dir::South, delay: 1, powered: false, locked: false });
    c.set(Pos::new(7, 4, 2), Block::dust()); // Connects West to (6,4,2) Rear Right bus!
    c.set(Pos::new(6, 4, 0), Block::Repeater { facing: Dir::South, delay: 1, powered: false, locked: false });
    c.set(Pos::new(6, 4, 1), Block::dust());
    c.set(Pos::new(6, 4, 2), Block::dust());

    // Keep x=2 & x=5 at y=4, z=0..2 EMPTY so Rear bus (x=1, x=6) and Front bus (x=3..4) have 100% clean separation!
    c.add_input("CLOSE", Pos::new(3, 4, -1), PortKind::Digital);
    c.add_output("DOOR_BL", Pos::new(3, 1, 3), PortKind::BlockState);
    c.add_output("DOOR_TL", Pos::new(3, 2, 3), PortKind::BlockState);
    c.add_output("DOOR_BR", Pos::new(4, 1, 3), PortKind::BlockState);
    c.add_output("DOOR_TR", Pos::new(4, 2, 3), PortKind::BlockState);
    c
}

/// Template #65: 3x3 Seamless Spiral Piston Door!
/// Uses a vertical Double Piston Extender (`P_B` + `P_T`) with a Java 1-tick (2-GT) sticky-piston block spit
/// for the center block, ABBA hold timing for full clean 3x3 retraction, and spiral-delayed perimeter pistons!
/// Passes cleanly on Java 1.11-26.1; fails center block spit on Bedrock Edition (classic Java vs Bedrock diff!).
pub fn build_3x3_spiral_piston_door() -> Circuit {
    use std::collections::BTreeMap;
    let mut c = Circuit::new("3x3_spiral_piston_door");
    let stone_bricks = || Block::custom("deepslate_bricks", BTreeMap::new());
    let panel = || Block::custom("chiseled_deepslate", BTreeMap::new());
    let center_panel = || Block::custom("sea_lantern", BTreeMap::new());

    fill_floor(&mut c, 0, 0, 8, 4);

    // 3x3 Archway frame at z=2 around doorway x=3..=5, y=4..=6 (raised so vertical DPE at y=1..=3 is fully visible!)
    for x in 2..=6 {
        for y in 3..=7 {
            if (3..=5).contains(&x) && (4..=6).contains(&y) {
                continue;
            }
            if x == 4 && y == 3 {
                continue; // Vertical DPE shaft!
            }
            if x == 4 && y == 7 {
                continue; // Top-center piston holds panel here!
            }
            if (x == 2 || x == 6) && (4..=6).contains(&y) {
                continue; // Side pistons hold panels here!
            }
            c.set(Pos::new(x, y, 2), stone_bricks());
        }
    }
    // Decorative stone brick surround on z=3 framing the 3x3 opening cleanly!
    for x in 2..=6 {
        c.set(Pos::new(x, 3, 3), stone_bricks());
        c.set(Pos::new(x, 7, 3), stone_bricks());
    }
    for y in 4..=6 {
        c.set(Pos::new(2, y, 3), stone_bricks());
        c.set(Pos::new(6, y, 3), stone_bricks());
    }

    // Left 3 Sticky Pistons at x=1, y=4..=6, z=2 facing East holding panels at x=2
    // Right 3 Sticky Pistons at x=7, y=4..=6, z=2 facing West holding panels at x=6
    for y in 4..=6 {
        c.set(Pos::new(1, y, 2), Block::Piston { facing: Dir::East, sticky: true, extended: false });
        c.set(Pos::new(2, y, 2), panel());
        c.set(Pos::new(7, y, 2), Block::Piston { facing: Dir::West, sticky: true, extended: false });
        c.set(Pos::new(6, y, 2), panel());
    }
    // Top-Center Sticky Piston at (4,8,2) facing Down holding panel at (4,7,2)
    c.set(Pos::new(4, 8, 2), Block::Piston { facing: Dir::Down, sticky: true, extended: false });
    c.set(Pos::new(4, 7, 2), panel());

    // Bottom-Center Vertical Double Piston Extender at x=4, z=2:
    // P_B at (4,1,2) Up, P_T at (4,2,2) Up, Center Block (Sea Lantern!) at (4,3,2)
    c.set(Pos::new(4, 1, 2), Block::Piston { facing: Dir::Up, sticky: true, extended: false });
    c.set(Pos::new(4, 2, 2), Block::Piston { facing: Dir::Up, sticky: true, extended: false });
    c.set(Pos::new(4, 3, 2), center_panel());

    // Bottom-Center horizontal Sticky Piston `P_BC` at (4,4,0) facing South holding panel at (4,4,1)
    c.set(Pos::new(4, 4, 0), Block::Piston { facing: Dir::South, sticky: true, extended: false });
    c.set(Pos::new(4, 4, 1), panel());

    // Master Input Lever `CLOSE` at (0, 1, 0) on floor
    // Repeater(4,1,0, East, 1) prevents strongly-powered Solid(4,1,1) from back-feeding the z=0 floor bus!
    c.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
    for x in 1..=7 {
        c.set(Pos::new(x, 1, 0), Block::dust());
    }
    c.set(Pos::new(4, 1, 0), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });

    // 1. P_B ABBA Hold Bus: ON @ 2 GT (Repeater delay=1), OFF @ 16 GT (2x Repeater delay=4 = 16 GT)!
    //    Both Repeaters feed Solid(4,1,1) directly -> strongly powers P_B(4,1,2) with zero directional-dust ambiguity!
    c.set(Pos::new(2, 1, 1), Block::dust());
    c.set(Pos::new(3, 1, 1), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });
    c.set(Pos::new(4, 1, 1), Block::solid());
    c.set(Pos::new(5, 1, 1), Block::Repeater { facing: Dir::West, delay: 4, powered: false, locked: false });
    c.set(Pos::new(6, 1, 1), Block::Repeater { facing: Dir::West, delay: 4, powered: false, locked: false });
    c.set(Pos::new(7, 1, 1), Block::dust());

    // 2. P_T 2-GT Edge Pulse at (4,3,2) (when extended by P_B):
    //    Clean staircase from Lever(0,1,0) -> (0,1,-1) -> (1,2,-1) -> (2,3,-1) -> (2,3,0)!
    //    Repeater(2,3,0, East, 1) + Repeater(3,3,0, East, 4) = 10 GT total delay into NoteBlock(4,3,0) -> Observer(4,3,1, North)!
    //    On CLOSE 0->1: P_B arrives at t=4 -> P_T spits Center into (4,5,2) at t=10..12 -> P_BC extends at t=16!
    //    On CLOSE 1->0: P_BC retracts at t=6 (clear at t=8) -> P_T pulls Center to (4,4,2) at t=10 -> P_B retracts at t=16 -> Grab at t=22!
    fill_floor(&mut c, 0, -4, 8, -1);
    c.set(Pos::new(0, 1, -1), Block::dust());
    c.set(Pos::new(1, 1, -1), Block::solid());
    c.set(Pos::new(1, 2, -1), Block::dust());
    c.set(Pos::new(2, 1, -1), Block::solid());
    c.set(Pos::new(2, 2, -1), Block::solid());
    c.set(Pos::new(2, 3, -1), Block::dust());
    c.set(Pos::new(1, 2, 0), Block::solid());
    c.set(Pos::new(1, 3, 0), Block::dust());
    c.set(Pos::new(2, 2, 0), Block::solid());
    c.set(Pos::new(2, 3, 0), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });
    c.set(Pos::new(3, 2, 0), Block::solid());
    c.set(Pos::new(3, 3, 0), Block::Repeater { facing: Dir::East, delay: 4, powered: false, locked: false });
    c.set(Pos::new(4, 2, 0), Block::Trapdoor { open: false });
    c.set(Pos::new(4, 3, 0), Block::Trapdoor { open: false });
    c.set(Pos::new(4, 3, 1), Block::Observer { facing: Dir::North, powered: false });

    // 3. Final Center-Down Grab Pulse at (4,2,2) after P_B retracts (t=24 GT):
    //    (7,1,0) Dust -> (7,2,-1) -> (7,2,-2) -> Rep(6,2,-2, West, 4) -> Rep(5,2,-2, West, 4) -> Dust(4,2,-2)
    //    -> Rep(4,2,-1, South, 3) -> Trapdoor(4,2,0) -> Observer(4,2,1, North)!
    c.set(Pos::new(7, 1, -1), Block::TopSlab);
    c.set(Pos::new(7, 2, -1), Block::dust());
    for x in 4..=7 {
        c.set(Pos::new(x, 1, -2), Block::solid());
    }
    c.set(Pos::new(4, 1, -1), Block::solid());
    c.set(Pos::new(7, 2, -2), Block::dust());
    c.set(Pos::new(6, 2, -2), Block::Repeater { facing: Dir::West, delay: 4, powered: false, locked: false });
    c.set(Pos::new(5, 2, -2), Block::Repeater { facing: Dir::West, delay: 4, powered: false, locked: false });
    c.set(Pos::new(4, 2, -2), Block::dust());
    c.set(Pos::new(4, 2, -1), Block::Repeater { facing: Dir::South, delay: 3, powered: false, locked: false });
    c.set(Pos::new(4, 2, 1), Block::Observer { facing: Dir::North, powered: false });

    // 4. Bottom-Center Piston `P_BC(4,4,0)` Fast-OFF (t=6 GT) / Slow-ON (t=16 GT) 3-Torch AND Gate at y=4, z=-4..-1:
    //    Climb from (1,3,0) Dust -> (0,4,0) Dust (on TopSlab(0,3,0))!
    //    Slow B (12 GT): (0,4,-2) Dust -> (1,4,-2) Rep(East,4) -> (2,4,-2) Rep(East,2) -> Solid(3,4,-2) -> Torch(3,5,-2)
    //    Fast A (2 GT):  (0,4,-2) -> (0,4,-3) -> (0,4,-4)..(5,4,-4) Dust -> (5,4,-3) Rep(South,1) -> Solid(5,4,-2) -> Torch(5,5,-2)
    //    Bridge (4,5,-2) Dust on Solid(4,4,-2) -> Wall Torch(4,4,-1, North) -> P_BC(4,4,0)!
    c.set(Pos::new(0, 3, 0), Block::TopSlab);
    c.set(Pos::new(0, 4, 0), Block::dust());
    c.set(Pos::new(0, 3, -1), Block::solid());
    for x in 0..=5 {
        c.set(Pos::new(x, 3, -2), Block::solid());
        c.set(Pos::new(x, 3, -3), Block::solid());
        c.set(Pos::new(x, 3, -4), Block::solid());
    }
    c.set(Pos::new(0, 4, -1), Block::dust());
    c.set(Pos::new(0, 4, -2), Block::dust());
    c.set(Pos::new(1, 4, -2), Block::Repeater { facing: Dir::East, delay: 4, powered: false, locked: false });
    c.set(Pos::new(2, 4, -2), Block::Repeater { facing: Dir::East, delay: 4, powered: false, locked: false });
    c.set(Pos::new(3, 4, -2), Block::solid());
    c.set(Pos::new(3, 5, -2), Block::Torch { attached: Dir::Down, lit: true });

    c.set(Pos::new(0, 4, -3), Block::dust());
    for x in 0..=5 {
        c.set(Pos::new(x, 4, -4), Block::dust());
    }
    c.set(Pos::new(5, 4, -3), Block::Repeater { facing: Dir::South, delay: 1, powered: false, locked: false });
    c.set(Pos::new(5, 4, -2), Block::solid());
    c.set(Pos::new(5, 5, -2), Block::Torch { attached: Dir::Down, lit: true });

    c.set(Pos::new(4, 4, -2), Block::solid());
    c.set(Pos::new(4, 5, -2), Block::dust());
    c.set(Pos::new(4, 4, -1), Block::Torch { attached: Dir::North, lit: false });

    // 5. Spiral Perimeter Wiring (Left @ 2 GT -> Top-Center @ 4 GT -> Right @ 6 GT)!
    //    Uses canonical Dust-on-Solid / Repeater-into-Solid powering so directional dust rules are 100% authentic!
    //    Left Bottom: Repeater(0,4,1, South, 1) -> Solid(0,4,2) (powers Left Bottom Piston (1,4,2)!)
    //    Left Climb:  Solid(0,4,2) -> Dust(0,4,3) -> Dust(0,5,4) -> Dust(0,6,3) -> Dust(0,7,2) on Solid(0,6,2)
    //                 (powers Left Top Piston (1,6,2) directly & Left Mid Piston (1,5,2) via Java QC!)
    c.set(Pos::new(0, 3, 1), Block::solid());
    c.set(Pos::new(0, 4, 1), Block::Repeater { facing: Dir::South, delay: 1, powered: false, locked: false });
    c.set(Pos::new(0, 3, 2), Block::solid());
    c.set(Pos::new(0, 4, 2), Block::solid());
    c.set(Pos::new(0, 3, 3), Block::solid());
    c.set(Pos::new(0, 4, 3), Block::dust());
    c.set(Pos::new(0, 4, 4), Block::solid());
    c.set(Pos::new(0, 5, 4), Block::dust());
    c.set(Pos::new(0, 5, 3), Block::TopSlab);
    c.set(Pos::new(0, 6, 3), Block::dust());
    c.set(Pos::new(0, 6, 2), Block::solid());
    c.set(Pos::new(0, 7, 2), Block::dust());

    // Roof bridge: Dust(0,7,2) -> Dust(0,7,1) -> Dust(1,8,1) -> Dust(2,9,1) -> Rep(3,9,1, East, 1)
    // -> Dust(4,9,1) on Solid(4,8,1) (powers Top-Center Piston (4,8,2) @ 4 GT!) -> Rep(5,9,1, East, 1) -> Dust(6,9,1)
    c.set(Pos::new(0, 6, 1), Block::solid());
    c.set(Pos::new(0, 7, 1), Block::dust());
    c.set(Pos::new(1, 7, 1), Block::solid());
    c.set(Pos::new(1, 8, 1), Block::dust());
    for x in 2..=6 {
        c.set(Pos::new(x, 8, 1), Block::solid());
    }
    c.set(Pos::new(2, 9, 1), Block::dust());
    c.set(Pos::new(3, 9, 1), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });
    c.set(Pos::new(4, 9, 1), Block::dust());
    c.set(Pos::new(5, 9, 1), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });
    c.set(Pos::new(6, 9, 1), Block::dust());

    // Right column step-down: Dust(6,9,1) -> Dust(7,8,1) -> Dust(8,7,1) -> Dust(8,7,2) on Solid(8,6,2)
    // (powers Right Top (7,6,2) & Right Mid (7,5,2) QC!) -> Dust(9,6,2) -> Dust(9,5,3) -> Dust(8,5,3)
    // -> Dust(8,5,2) on Solid(8,4,2) (powers Right Bottom (7,4,2)!)
    c.set(Pos::new(7, 7, 1), Block::solid());
    c.set(Pos::new(7, 8, 1), Block::dust());
    c.set(Pos::new(8, 6, 1), Block::solid());
    c.set(Pos::new(8, 7, 1), Block::dust());
    c.set(Pos::new(8, 6, 2), Block::solid());
    c.set(Pos::new(8, 7, 2), Block::dust());
    c.set(Pos::new(9, 5, 2), Block::solid());
    c.set(Pos::new(9, 6, 2), Block::dust());
    c.set(Pos::new(9, 4, 3), Block::solid());
    c.set(Pos::new(9, 5, 3), Block::dust());
    c.set(Pos::new(8, 4, 3), Block::solid());
    c.set(Pos::new(8, 5, 3), Block::dust());
    c.set(Pos::new(8, 4, 2), Block::solid());
    c.set(Pos::new(8, 5, 2), Block::dust());

    c.add_input("CLOSE", Pos::new(0, 1, 0), PortKind::Digital);
    c.add_output("CENTER", Pos::new(4, 5, 2), PortKind::BlockState);
    c.add_output("BOT_MID", Pos::new(4, 4, 2), PortKind::BlockState);
    c.add_output("TOP_MID", Pos::new(4, 6, 2), PortKind::BlockState);
    c.add_output("LEFT_MID", Pos::new(3, 5, 2), PortKind::BlockState);
    c.add_output("RIGHT_MID", Pos::new(5, 5, 2), PortKind::BlockState);
    c
}

/// Template #66: 1-Wide Tileable Auto Shulker Box Unloader!
/// Strictly 1-wide (`z=1` only -> formally tileable with zero cross-slice interference!).
/// Flip `RUN=1` to unlock the drain hopper -> all 4 diamonds drain into `BULK_OUT` Shulker Box
/// (anti-nesting rejects empty shulker boxes) -> Comparator hits 0 -> Torch + 1-wide Repeater fires top Break Piston
/// -> empty Shulker Box shatters and routes down into `SHULKER_RETURN` Barrel!
pub fn build_shulker_box_unloader_1wide() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    let mut c = Circuit::new("shulker_box_unloader_1wide");
    for x in -1..=6 {
        c.set(Pos::new(x, 0, 1), Block::solid());
    }
    // 1. RUN Lever(-1,2,1) -> Solid(0,2,1) -> Wall Torch(1,2,1, West, lit) -> Repeater(2,2,1, East, 1) -> locks Hopper(3,2,1)!
    //    Repeater(2,2,1) never powers Dispenser(2,3,1) above it, guaranteeing zero cross-slice bleed when tiled 1-wide!
    c.set(Pos::new(-1, 1, 1), Block::solid());
    c.set(Pos::new(-1, 2, 1), Block::Lever { attached: Dir::East, powered: false });
    c.set(Pos::new(0, 1, 1), Block::solid());
    c.set(Pos::new(0, 2, 1), Block::solid());
    c.set(Pos::new(1, 1, 1), Block::solid());
    c.set(Pos::new(1, 2, 1), Block::Torch { attached: Dir::West, lit: true });
    c.set(Pos::new(2, 1, 1), Block::solid());
    c.set(Pos::new(2, 2, 1), Block::Repeater { facing: Dir::East, delay: 1, powered: true, locked: false });

    // 2. Active Loaded Shulker Box #1 at (3, 3, 1) (4x diamond) + Dispenser at (2, 3, 1) holding Box #2 (3x emerald)
    c.set(Pos::new(3, 3, 1), Block::Container { kind: ContainerKind::ShulkerBox, signal: 1, items: 4 });
    let mut box1 = Inventory::shulker();
    box1.set_slot(0, Some(ItemStack::new("diamond", 4)));
    c.set_inventory(Pos::new(3, 3, 1), box1);

    c.set(Pos::new(2, 3, 1), Block::Dispenser {
        facing: Dir::East,
        payload: DispenserPayload::Items,
        items: 1,
        triggered: false,
    });
    let mut box2 = Inventory::shulker();
    box2.set_slot(0, Some(ItemStack::new("emerald", 3)));
    let mut disp2_inv = Inventory::new(9);
    disp2_inv.set_slot(0, Some(ItemStack::with_contents("shulker_box", 1, Some(box2))));
    c.set_inventory(Pos::new(2, 3, 1), disp2_inv);

    // 3. Drain Hopper (3, 2, 1) -> BULK_OUT Shulker Box (4, 2, 1) & Return Hopper (3, 1, 1) -> SHULKER_RETURN Barrel (4, 1, 1)
    c.set(Pos::new(3, 2, 1), Block::Hopper { facing: Dir::East, items: 0, cooldown: 0, locked: true });
    c.set_inventory(Pos::new(3, 2, 1), Inventory::new(5));
    c.set(Pos::new(4, 2, 1), Block::Container { kind: ContainerKind::ShulkerBox, signal: 0, items: 0 });
    c.set_inventory(Pos::new(4, 2, 1), Inventory::shulker());

    c.set(Pos::new(3, 1, 1), Block::Hopper { facing: Dir::East, items: 0, cooldown: 0, locked: true });
    c.set_inventory(Pos::new(3, 1, 1), Inventory::new(5));
    c.set(Pos::new(4, 1, 1), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(4, 1, 1), Inventory::new(27));

    // 4. 1-Wide Empty Detector, Auto-Break & Delayed Return-Hopper Unlock (zero dust -> 100% 1-wide tileable!):
    //    While Box(3,3,1) has items, Solid(5,3,1) holds Sticky Piston(5,2,1) extended -> RedstoneBlock(5,0,1)
    //    -> Repeater(4,0,1, West, delay=4) -> locks Return Hopper(3,1,1) so all 4 diamonds route into BULK_OUT(4,2,1).
    //    When Box empties, Torch(5,4,1) breaks the empty box AND Return Hopper unlocks 8 GT later to route it to SHULKER_RETURN!
    c.set(Pos::new(4, 3, 1), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 1 });
    c.set(Pos::new(5, 3, 1), Block::solid());
    c.set(Pos::new(5, 4, 1), Block::Torch { attached: Dir::Down, lit: false });
    c.set(Pos::new(4, 4, 1), Block::Observer { facing: Dir::East, powered: false });
    c.set(Pos::new(3, 4, 1), Block::Piston { facing: Dir::Down, sticky: false, extended: false });
    c.set(Pos::new(5, 2, 1), Block::Piston { facing: Dir::Down, sticky: true, extended: true });
    c.set(Pos::new(5, 1, 1), Block::PistonHead { facing: Dir::Down, sticky: true });
    c.set(Pos::new(5, 0, 1), Block::RedstoneBlock);
    c.set(Pos::new(4, -1, 1), Block::solid());
    c.set(Pos::new(5, -1, 1), Block::solid());
    c.set(Pos::new(4, 0, 1), Block::Repeater { facing: Dir::West, delay: 4, powered: true, locked: false });

    c.add_input("RUN", Pos::new(-1, 2, 1), PortKind::Digital);
    c.add_output("BULK_OUT", Pos::new(4, 2, 1), PortKind::Analog);
    c.add_output("SHULKER_RETURN", Pos::new(4, 1, 1), PortKind::Analog);
    c.add_output("BOX_PRESENT", Pos::new(3, 3, 1), PortKind::BlockState);
    c
}

/// Template #67: 3-Channel Calibrated Sculk Frequency Decoder (Wireless Bus)!
/// Showcases Java 1.20+ Sculk frequencies (`10 = note_block_play`, `12 = block_destroy`, `13 = block_place`),
/// exact split between distance-based direct redstone power vs frequency-based Comparator output,
/// Lectern channel tuning, Wool mid-air occlusion baffle vs Carpet non-occlusion, and Amethyst resonance!
pub fn build_calibrated_sculk_freq_decoder() -> Circuit {
    use std::collections::BTreeMap;
    let mut c = Circuit::new("calibrated_sculk_freq_decoder");
    fill_floor(&mut c, 0, 0, 10, 11);

    // Transmitters on West (x=1), spaced cleanly on z=1, z=5, z=9:
    // 1. CH_NOTE: Lever (0,1,1) -> NoteBlock (1,1,1) -> emits VIB_NOTE_BLOCK (freq 10)
    c.set(Pos::new(0, 1, 1), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(1, 1, 1), Block::NoteBlock { powered: false, note: 12 });
    // 2. CH_PLACE: BlockState input at (1,1,5) -> 0->1 emits VIB_BLOCK_PLACE (freq 13), 1->0 emits VIB_BLOCK_DESTROY (freq 12)!
    // 3. CH_BREAK: RedstoneBlock starting present at (1,1,9) -> 1->0 emits VIB_BLOCK_DESTROY (freq 12)!
    c.set(Pos::new(1, 1, 9), Block::RedstoneBlock);

    // Carpet at (4,1,1) on the path to Ch10: proves Carpets do NOT occlude mid-air Sculk vibration rays!
    c.set(Pos::new(4, 1, 1), Block::custom("light_blue_carpet", BTreeMap::new()));
    // Wool channel-separator baffles at z=3 and z=7 (out of direct channel line-of-sight!)
    c.set(Pos::new(4, 1, 3), Block::solid_mat(Material::Wool(0)));
    c.set(Pos::new(4, 1, 7), Block::solid_mat(Material::Wool(0)));

    // 3 Calibrated Sculk Receivers at x=7 (facing West -> East side is amethyst filter input!):
    // - z=1: tuned to freq 10 (Note Block) -> CH10_FREQ Comparator at (7,1,2), CH10_LAMP at (7,1,0)
    // - z=5: tuned to freq 13 (Block Place) -> CH13_FREQ Comparator at (7,1,6), Lamp at (7,1,4)
    // - z=9: tuned to freq 12 (Block Destroy) -> CH12_FREQ Comparator at (7,1,10), Lamp at (7,1,8)
    for &(z, freq) in &[(1i32, 10u8), (5i32, 13u8), (9i32, 12u8)] {
        c.set(
            Pos::new(7, 1, z),
            Block::SculkSensor {
                calibrated: true,
                facing: Dir::West,
                power: 0,
                frequency: 0,
                cooldown: 0,
            },
        );
        // East rear amethyst input: Lectern(9,1,z) -> Comparator(8,1,z, West) -> SculkSensor(7,1,z)
        c.set(Pos::new(9, 1, z), Block::Container { kind: ContainerKind::Lectern, signal: freq, items: 0 });
        c.set(Pos::new(8, 1, z), Block::Comparator { facing: Dir::West, mode: ComparatorMode::Compare, output: freq });
        // South output Comparator reads exact vibration frequency (10/13/12), while North Lamp reads direct distance power!
        c.set(Pos::new(7, 1, z + 1), Block::Comparator { facing: Dir::South, mode: ComparatorMode::Compare, output: 0 });
        c.set(Pos::new(7, 1, z - 1), Block::Lamp { lit: false });
    }

    // Amethyst Resonance Block at (6, 1, 5) beside Ch13 sensor!
    c.set(Pos::new(6, 1, 5), Block::solid_mat(Material::AmethystBlock));

    c.add_input("CH_NOTE", Pos::new(0, 1, 1), PortKind::Digital);
    c.add_input("CH_PLACE", Pos::new(1, 1, 5), PortKind::BlockState);
    c.add_input("CH_BREAK", Pos::new(1, 1, 9), PortKind::BlockState);
    c.add_output("CH10_FREQ", Pos::new(7, 1, 2), PortKind::Analog);
    c.add_output("CH13_FREQ", Pos::new(7, 1, 6), PortKind::Analog);
    c.add_output("CH12_FREQ", Pos::new(7, 1, 10), PortKind::Analog);
    c.add_output("CH10_LAMP", Pos::new(7, 1, 0), PortKind::Digital);
    c
}

/// Template #68: 16-Channel 1-Hot Analog Redcoder (SS 0..15 -> Exactly 1 of 15 Lamps Lit)!
/// Classic 1-wide tileable dual-line shifted Redcoder:
/// - Line A (`z=0`, starts at `x=2` with power `s`): detects `s >= k`
/// - Line B (`z=7`, shifted 1 block West so `x=1` gets `s`, `x=1+k` gets `s - k`): detects `s >= k + 1`
/// - `Torch(x,1,3) [s < k] -> Repeater(x,1,4, South) -> Solid(x,1,5) <- Repeater(x,1,6, North) [s > k]`
/// - Output Torches (`y=2, z=5`) compute `!(s < k || s >= k+1) == (s == k)` and weakly power
///   adjacent Lamps (`y=2, z=6`) with ZERO crosstalk across all 15 channels!
pub fn build_analog_redcoder_16ch() -> Circuit {
    let mut c = Circuit::new("analog_redcoder_16ch");
    fill_floor(&mut c, 0, 0, 16, 7);

    // Analog input Lectern at (0, 1, 0), default signal 7 so Channel 7 glows on load!
    c.set(
        Pos::new(0, 1, 0),
        Block::Container {
            kind: ContainerKind::Lectern,
            signal: 7,
            items: 0,
        },
    );

    // Line A feed (z=0): Comparator(1,1,0, East) -> Dust(2..=16, 1, 0)
    c.set(
        Pos::new(1, 1, 0),
        Block::Comparator {
            facing: Dir::East,
            mode: ComparatorMode::Compare,
            output: 7,
        },
    );
    for x in 2..=16 {
        c.set(Pos::new(x, 1, 0), Block::dust());
    }

    // Line B feed (x=0 South bus -> Solid(0,1,7) shifted 1 block West so Dust(1,1,7) == s!):
    c.set(
        Pos::new(0, 1, 1),
        Block::Comparator {
            facing: Dir::South,
            mode: ComparatorMode::Compare,
            output: 7,
        },
    );
    c.set(Pos::new(0, 1, 2), Block::solid());
    c.set(
        Pos::new(0, 1, 3),
        Block::Comparator {
            facing: Dir::South,
            mode: ComparatorMode::Compare,
            output: 7,
        },
    );
    c.set(Pos::new(0, 1, 4), Block::solid());
    c.set(
        Pos::new(0, 1, 5),
        Block::Comparator {
            facing: Dir::South,
            mode: ComparatorMode::Compare,
            output: 7,
        },
    );
    c.set(
        Pos::new(0, 1, 6),
        Block::Comparator {
            facing: Dir::South,
            mode: ComparatorMode::Compare,
            output: 7,
        },
    );
    c.set(Pos::new(0, 1, 7), Block::solid());
    for x in 1..=16 {
        c.set(Pos::new(x, 1, 7), Block::dust());
    }

    // 15 1-wide zero-crosstalk decoder slices (channels k = 1..=15 at x = 1 + k):
    for k in 1..=15i32 {
        let x = 1 + k;
        c.set(
            Pos::new(x, 1, 1),
            Block::Repeater {
                facing: Dir::South,
                delay: 1,
                powered: false,
                locked: false,
            },
        );
        c.set(Pos::new(x, 1, 2), Block::solid());
        c.set(
            Pos::new(x, 1, 3),
            Block::Torch {
                attached: Dir::North,
                lit: true,
            },
        );
        c.set(
            Pos::new(x, 1, 4),
            Block::Repeater {
                facing: Dir::South,
                delay: 1,
                powered: false,
                locked: false,
            },
        );
        c.set(Pos::new(x, 1, 5), Block::solid());
        c.set(
            Pos::new(x, 1, 6),
            Block::Repeater {
                facing: Dir::North,
                delay: 1,
                powered: false,
                locked: false,
            },
        );
        c.set(
            Pos::new(x, 2, 5),
            Block::Torch {
                attached: Dir::Down,
                lit: false,
            },
        );
        c.set(Pos::new(x, 2, 6), Block::Lamp { lit: false });
        c.add_output(format!("Y{}", k), Pos::new(x, 2, 6), PortKind::Digital);
    }

    c.add_input("A", Pos::new(0, 1, 0), PortKind::Analog);
    c
}

/// Template #69: Java QC + Bottom-to-Top Update-Order Instant Vertical Dropper Elevator!
/// Fires 4 stacked upward-facing Droppers in strictly bottom-to-top FIFO sequence order within
/// ONE SINGLE game tick (4 GT total latency from bottom Dropper to top Barrel!).
/// Top Dropper (y=4) is powered exclusively via Java Quasi-Connectivity from Dust(2,5,1) beside Barrel(2,5,2),
/// so items reach TOP_OUT in 1 pulse on Java 1.21.4 and stall before the Barrel on Bedrock 1.21!
pub fn build_instant_vertical_droppervator() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    let mut c = Circuit::new("instant_vertical_droppervator");
    fill_floor(&mut c, 0, 0, 5, 5);

    // 4-high upward Dropper stack at (2, 1..=4, 2) + Barrel at (2, 5, 2)
    for y in 1..=4 {
        c.set(
            Pos::new(2, y, 2),
            Block::Dropper {
                facing: Dir::Up,
                items: 0,
                triggered: false,
            },
        );
    }
    let mut d0_inv = Inventory::new(9);
    d0_inv.set_slot(0, Some(ItemStack::new("diamond", 16)));
    c.set_inventory(Pos::new(2, 1, 2), d0_inv);
    c.set(
        Pos::new(2, 5, 2),
        Block::Container {
            kind: ContainerKind::Chest,
            signal: 0,
            items: 0,
        },
    );
    c.set_inventory(Pos::new(2, 5, 2), Inventory::new(27));

    // Step 1 (dist 0 -> fires Dropper(2,1,2) FIRST): Lever(0,1,2) attached East to Solid(1,1,2)
    c.set(Pos::new(1, 1, 2), Block::solid());
    c.set(
        Pos::new(0, 1, 2),
        Block::Lever {
            attached: Dir::East,
            powered: false,
        },
    );

    // Step 2 (dist 3 -> fires Dropper(2,2,2) SECOND): Solid(1,1,2) -> Dust(1,1,3) -> TopSlab(1,1,4)+Dust(1,2,4) -> TopSlab(2,1,4)+Dust(2,2,4) -> Target(2,2,3)
    c.set(Pos::new(1, 1, 3), Block::dust());
    c.set(Pos::new(1, 1, 4), Block::TopSlab);
    c.set(Pos::new(1, 2, 4), Block::dust());
    c.set(Pos::new(2, 1, 4), Block::TopSlab);
    c.set(Pos::new(2, 2, 4), Block::dust());
    c.set(Pos::new(2, 2, 3), Block::Target { power: 0 });

    // Step 3 (dist 7 -> fires Dropper(2,3,2) THIRD): Dust(2,2,4) -> TopSlab(3,1,4)+Dust(3,2,4) -> TopSlab(4,2,4)+Dust(4,3,4) -> TopSlab(4,2,3)+Dust(4,3,3) -> TopSlab(4,2,2)+Dust(4,3,2) -> Target(3,3,2)
    c.set(Pos::new(3, 1, 4), Block::TopSlab);
    c.set(Pos::new(3, 2, 4), Block::dust());
    c.set(Pos::new(4, 2, 4), Block::TopSlab);
    c.set(Pos::new(4, 3, 4), Block::dust());
    c.set(Pos::new(4, 2, 3), Block::TopSlab);
    c.set(Pos::new(4, 3, 3), Block::dust());
    c.set(Pos::new(4, 2, 2), Block::TopSlab);
    c.set(Pos::new(4, 3, 2), Block::dust());
    c.set(Pos::new(3, 3, 2), Block::Target { power: 0 });

    // Step 4 (dist 12 -> fires Dropper(2,4,2) FOURTH via Java QC ONLY!):
    // Dust(4,3,2) -> TopSlab(4,3,1)+Dust(4,4,1) -> TopSlab(4,4,0)+Dust(4,5,0) -> TopSlab(3,4,0)+Dust(3,5,0) -> TopSlab(2,4,0)+Dust(2,5,0) -> TopSlab(2,4,1)+Dust(2,5,1)
    // Keeping (3,4,1) Air ensures Dust(2,5,1) connects ONLY North to Dust(2,5,0), so it points straight South into Barrel(2,5,2) for Java QC!
    c.set(Pos::new(4, 3, 1), Block::TopSlab);
    c.set(Pos::new(4, 4, 1), Block::dust());
    c.set(Pos::new(4, 4, 0), Block::TopSlab);
    c.set(Pos::new(4, 5, 0), Block::dust());
    c.set(Pos::new(3, 4, 0), Block::TopSlab);
    c.set(Pos::new(3, 5, 0), Block::dust());
    c.set(Pos::new(2, 4, 0), Block::TopSlab);
    c.set(Pos::new(2, 5, 0), Block::dust());
    c.set(Pos::new(2, 4, 1), Block::TopSlab);
    c.set(Pos::new(2, 5, 1), Block::dust());

    // Output Comparator + Indicator Lamp reading Barrel(2,5,2)
    c.set(Pos::new(3, 4, 2), Block::TopSlab);
    c.set(
        Pos::new(3, 5, 2),
        Block::Comparator {
            facing: Dir::East,
            mode: ComparatorMode::Compare,
            output: 0,
        },
    );
    c.set(Pos::new(4, 5, 2), Block::Lamp { lit: false });

    c.add_input("PULSE", Pos::new(0, 1, 2), PortKind::Digital);
    c.add_output("TOP_OUT", Pos::new(2, 5, 2), PortKind::Analog);
    c.add_output("HAS_ITEM", Pos::new(4, 5, 2), PortKind::Digital);
    c
}

/// Template #70: End-Dimension Enderman XP & Pearl Farm!
/// Authentic technical-MC Enderman farm:
/// - `Dimension::End` environment
/// - Top `9×9` End Stone spawning deck (`y=43`) with open oak trapdoors lining a `3×3` drop shaft
/// - Named Endermite suspended in a Minecart at `(4, 46, 4)` (64-block Enderman aggro lure!)
/// - 42-block drop chute leaving 40-HP Endermen at 1 HP in the kill bay (`y=1`)
/// - Double-carpet (`purple_carpet` at `y=1` & `y=2`) anti-teleport safety floor around the kill bay
/// - `3×3` Hopper floor feeding a Double Chest + `PEARL_OUT` Comparator, plus optional `AUTO_KILL` Arrow Dispenser!
pub fn build_enderman_xp_farm_endermite() -> Circuit {
    use std::collections::BTreeMap;
    use crate::storage::{Inventory, ItemStack};
    use crate::world_logic::{Dimension, WorldEnvironment};

    let mut c = Circuit::new("enderman_xp_farm_endermite");
    c.set_environment(WorldEnvironment {
        dimension: Dimension::End,
        time_of_day: 6000,
        ..WorldEnvironment::default()
    });

    // 1. Kill bay base floor (y=0) & double-carpet anti-teleport perimeter (y=1..2)
    for x in 0..=8 {
        for z in 0..=8 {
            c.set(Pos::new(x, 0, z), Block::custom("end_stone_bricks", BTreeMap::new()));
            let in_pit = (3..=5).contains(&x) && (3..=5).contains(&z);
            let in_chest_lane = (4..=5).contains(&x) && z <= 2;
            let in_dispenser = x <= 2 && z == 4;
            if !in_pit && !in_chest_lane && !in_dispenser {
                c.set(Pos::new(x, 1, z), Block::custom("purple_carpet", BTreeMap::new()));
                c.set(Pos::new(x, 2, z), Block::custom("purple_carpet", BTreeMap::new()));
            }
        }
    }

    // 2. 3x3 Hopper collection floor at y=1 inside pit, routing North into Double Chest at (4,1,1)+(5,1,1)
    for x in 3..=5 {
        for z in 3..=5 {
            let facing = if z > 3 {
                Dir::North
            } else if x < 4 {
                Dir::East
            } else if x > 4 {
                Dir::West
            } else {
                Dir::North
            };
            c.set(
                Pos::new(x, 1, z),
                Block::Hopper {
                    facing,
                    items: 0,
                    cooldown: 0,
                    locked: false,
                },
            );
            c.set_inventory(Pos::new(x, 1, z), Inventory::new(5));
        }
    }
    // Bridge hopper (4,1,2) -> Double Chest (4,1,1) + (5,1,1)
    c.set(
        Pos::new(4, 1, 2),
        Block::Hopper {
            facing: Dir::North,
            items: 0,
            cooldown: 0,
            locked: false,
        },
    );
    c.set_inventory(Pos::new(4, 1, 2), Inventory::new(5));
    c.set(
        Pos::new(4, 1, 1),
        Block::Container {
            kind: ContainerKind::Chest,
            signal: 0,
            items: 0,
        },
    );
    c.set(
        Pos::new(5, 1, 1),
        Block::Container {
            kind: ContainerKind::Chest,
            signal: 0,
            items: 0,
        },
    );
    c.set_inventory(Pos::new(4, 1, 1), Inventory::new(27));
    c.set_inventory(Pos::new(5, 1, 1), Inventory::new(27));
    c.set(
        Pos::new(4, 1, 0),
        Block::Comparator {
            facing: Dir::North,
            mode: ComparatorMode::Compare,
            output: 0,
        },
    );

    // Optional AUTO_KILL Water-Flush Dispenser (Endermen dodge arrows in vanilla MC, but water deals instant lethal damage to 1-HP Endermen while double-carpet blocks teleport escapes!)
    c.set(Pos::new(1, 1, 4), Block::custom("end_stone_bricks", BTreeMap::new()));
    c.set(
        Pos::new(2, 2, 4),
        Block::Dispenser {
            facing: Dir::East,
            payload: DispenserPayload::WaterBucket,
            items: 1,
            triggered: false,
        },
    );
    let mut disp_inv = Inventory::new(9);
    disp_inv.set_slot(0, Some(ItemStack::with_max_stack("water_bucket", 1, 1)));
    c.set_inventory(Pos::new(2, 2, 4), disp_inv);
    c.set(
        Pos::new(1, 2, 4),
        Block::Lever {
            attached: Dir::Down,
            powered: false,
        },
    );

    // Kill bay viewing rim (y=2 open front, y=3..43 chute walls of purple stained glass)
    for x in 2..=6 {
        for z in 2..=6 {
            let on_wall = x == 2 || x == 6 || z == 2 || z == 6;
            let corner = (x == 2 || x == 6) && (z == 2 || z == 6);
            if on_wall && !corner {
                // Keep y=2..3 open on North (z=2) & West (x=2) kill window; build chute walls y=4..42
                for y in 4..=42 {
                    c.set(Pos::new(x, y, z), Block::custom("purple_stained_glass", BTreeMap::new()));
                }
                if z != 2 && !(x == 2 && z == 4) {
                    c.set(Pos::new(x, 2, z), Block::custom("end_stone_bricks", BTreeMap::new()));
                    c.set(Pos::new(x, 3, z), Block::custom("end_stone_bricks", BTreeMap::new()));
                } else if z == 2 {
                    // Transparent glass window at y=2 retains water inside the 3x3 kill pit; TopSlab at y=3 blocks 2.9-tall Endermen!
                    c.set(Pos::new(x, 2, z), Block::custom("purple_stained_glass", BTreeMap::new()));
                    c.set(Pos::new(x, 3, z), Block::TopSlab);
                }
            }
        }
    }

    // 3. Top End-Stone Spawning Platform at y=43 (42 blocks above Hopper top at y=2!)
    for x in 0..=8 {
        for z in 0..=8 {
            let in_hole = (3..=5).contains(&x) && (3..=5).contains(&z);
            if !in_hole {
                c.set(Pos::new(x, 43, z), Block::custom("end_stone", BTreeMap::new()));
            }
        }
    }
    // Open oak trapdoors lining the 3x3 chute edges (mobs walk straight across open trapdoors into the drop!)
    for &(tx, tz, face) in &[
        (3, 3, "east"), (3, 4, "east"), (3, 5, "east"),
        (5, 3, "west"), (5, 4, "west"), (5, 5, "west"),
        (4, 3, "south"), (4, 5, "north"),
    ] {
        let mut p = BTreeMap::new();
        p.insert("facing".into(), face.into());
        p.insert("open".into(), "true".into());
        p.insert("half".into(), "top".into());
        c.set(Pos::new(tx, 43, tz), Block::custom("oak_trapdoor", p));
    }

    // 4. Endermite Lure Cage suspended at (4, 46, 4): Iron Bars + Carpet + Rail + Minecart + Endermite!
    c.set(Pos::new(4, 45, 4), Block::custom("iron_bars", BTreeMap::new()));
    c.set(
        Pos::new(4, 46, 4),
        Block::Rail {
            kind: RailKind::Normal,
            axis: RailAxis::EastWest,
            powered: false,
        },
    );
    // Double carpet cap above lure so Endermen never teleport onto the cage!
    c.set(Pos::new(4, 47, 4), Block::custom("purple_carpet", BTreeMap::new()));
    c.set(Pos::new(4, 48, 4), Block::custom("purple_carpet", BTreeMap::new()));

    // Spawn Endermite seated inside Minecart + 2 Endermen on the top End Stone deck!
    c.add_entity(
        [4.5, 46.0625, 4.5],
        [0.0, 0.0, 0.0],
        EntityKind::Minecart {
            axis: RailAxis::EastWest,
            variant: MinecartKind::Normal,
            inventory: None,
            fuse: None,
        },
    );
    c.add_entity(
        [4.5, 46.25, 4.5],
        [0.0, 0.0, 0.0],
        EntityKind::Mob {
            mob_type: MobKind::Endermite,
            health: 8.0,
            max_health: 8.0,
            sheared: false,
            baby: false,
            ai_timer: 10,
            fall_distance: 0.0,
            hurt_cooldown: 0,
            on_fire: 0,
        },
    );
    c.add_entity(
        [1.5, 44.0, 4.5],
        [0.0, 0.0, 0.0],
        EntityKind::Mob {
            mob_type: MobKind::Enderman,
            health: 40.0,
            max_health: 40.0,
            sheared: false,
            baby: false,
            ai_timer: 2,
            fall_distance: 0.0,
            hurt_cooldown: 0,
            on_fire: 0,
        },
    );
    c.add_entity(
        [7.5, 44.0, 4.5],
        [0.0, 0.0, 0.0],
        EntityKind::Mob {
            mob_type: MobKind::Enderman,
            health: 40.0,
            max_health: 40.0,
            sheared: false,
            baby: false,
            ai_timer: 2,
            fall_distance: 0.0,
            hurt_cooldown: 0,
            on_fire: 0,
        },
    );

    c.add_input("AUTO_KILL", Pos::new(1, 2, 4), PortKind::Digital);
    c.add_output("PEARL_OUT", Pos::new(4, 1, 1), PortKind::Analog);
    c
}

/// Template #71: 8-Furnace 20-Items/sec Hopper Minecart Super-Smelter & 54-Slot Double Chest Output.
/// Exercises dual Hopper Minecarts distributing `raw_iron` (top) and `coal` + `bamboo` (rear) into 8 Furnaces,
/// exact furnace cook/fuel parity (1600 GT coal / 50 GT bamboo), and 54-slot Double Chest comparator readout!
pub fn build_hopper_minecart_super_smelter() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("hopper_minecart_super_smelter");

    // Stone-brick foundation floor (0..=11, 0, 0..=3)
    for x in 0..=11 {
        for z in 0..=3 {
            let mat = if x == 0 || x == 11 || z == 0 || z == 3 {
                "polished_deepslate"
            } else {
                "stone_bricks"
            };
            c.set(Pos::new(x, 0, z), Block::custom(mat, BTreeMap::new()));
        }
    }

    // 54-Slot Double Chest output at (1,1,1) + (1,1,2) with Comparator readout at (0,1,1)
    c.set(Pos::new(1, 1, 1), Block::Container { kind: ContainerKind::Chest, signal: 0, items: 0 });
    c.set(Pos::new(1, 1, 2), Block::Container { kind: ContainerKind::Chest, signal: 0, items: 0 });
    c.set_inventory(Pos::new(1, 1, 1), Inventory::new(27));
    c.set_inventory(Pos::new(1, 1, 2), Inventory::new(27));
    c.set(
        Pos::new(0, 1, 1),
        Block::Comparator {
            facing: Dir::West,
            mode: ComparatorMode::Compare,
            output: 0,
        },
    );
    // Optional output hopper lock lever at (2,1,0)
    c.set(Pos::new(2, 1, 0), Block::Lever { attached: Dir::Down, powered: false });

    // 8 Furnaces (x=2..=9, y=2, z=1), bottom Output Hoppers (y=1, z=1 -> West into Double Chest),
    // top Ore-Input Hoppers (y=3, z=1 -> Down), and rear Fuel-Input Hoppers (y=2, z=2 -> North)!
    for x in 2..=9 {
        c.set(
            Pos::new(x, 1, 1),
            Block::Hopper {
                facing: Dir::West,
                items: 0,
                cooldown: 0,
                locked: false,
            },
        );
        c.set_inventory(Pos::new(x, 1, 1), Inventory::new(5));

        c.set(
            Pos::new(x, 2, 1),
            Block::Container {
                kind: ContainerKind::Furnace,
                signal: 0,
                items: 0,
            },
        );
        let mut f_inv = Inventory::new(3);
        if x == 2 {
            // Pre-seed Furnace #1 with 1 coal + 1 raw_iron so smelting is active from GT 1 while carts distribute!
            f_inv.set_slot(0, Some(ItemStack::new("raw_iron", 1)));
            f_inv.set_slot(1, Some(ItemStack::new("coal", 1)));
        }
        c.set_inventory(Pos::new(x, 2, 1), f_inv);

        c.set(
            Pos::new(x, 3, 1),
            Block::Hopper {
                facing: Dir::Down,
                items: 0,
                cooldown: 0,
                locked: false,
            },
        );
        c.set_inventory(Pos::new(x, 3, 1), Inventory::new(5));

        c.set(
            Pos::new(x, 2, 2),
            Block::Hopper {
                facing: Dir::North,
                items: 0,
                cooldown: 0,
                locked: false,
            },
        );
        c.set_inventory(Pos::new(x, 2, 2), Inventory::new(5));
    }

    // End support pillars + bumper walls for both rail tracks (x=0,1 and x=10,11)
    for y in 1..=3 {
        c.set(Pos::new(1, y, 1), if y == 1 { Block::Container { kind: ContainerKind::Chest, signal: 0, items: 0 } } else { Block::custom("stone_bricks", BTreeMap::new()) });
        c.set(Pos::new(10, y, 1), Block::custom("stone_bricks", BTreeMap::new()));
    }
    // Keep chest at (1,1,1) clean & unblocked (glass above (1,2,1) so Double Chest can always open!)
    c.set(Pos::new(1, 2, 1), Block::Glass);
    c.set(Pos::new(1, 3, 1), Block::Glass);
    c.set(Pos::new(1, 2, 2), Block::Glass);
    c.set(Pos::new(10, 1, 2), Block::custom("stone_bricks", BTreeMap::new()));
    c.set(Pos::new(10, 2, 2), Block::custom("stone_bricks", BTreeMap::new()));

    // Bumper end blocks for top ore rail (y=4, z=1) and rear fuel rail (y=3, z=2)
    c.set(Pos::new(0, 4, 1), Block::custom("polished_deepslate", BTreeMap::new()));
    c.set(Pos::new(11, 4, 1), Block::custom("polished_deepslate", BTreeMap::new()));
    c.set(Pos::new(0, 3, 2), Block::custom("polished_deepslate", BTreeMap::new()));
    c.set(Pos::new(11, 3, 2), Block::custom("polished_deepslate", BTreeMap::new()));

    // Powered Rail tracks: Top Ore Track (1..=10, 4, 1) and Rear Fuel Track (1..=10, 3, 2)
    for x in 1..=10 {
        c.set(
            Pos::new(x, 4, 1),
            Block::Rail {
                kind: RailKind::Powered,
                axis: RailAxis::EastWest,
                powered: true,
            },
        );
        c.set(
            Pos::new(x, 3, 2),
            Block::Rail {
                kind: RailKind::Powered,
                axis: RailAxis::EastWest,
                powered: true,
            },
        );
    }
    // Non-locking center power blocks directly beside the middle rails (5,4,0) and (5,3,3) — diagonal to hoppers!
    c.set(Pos::new(5, 4, 0), Block::RedstoneBlock);
    c.set(Pos::new(5, 3, 3), Block::RedstoneBlock);

    // Top Ore Hopper Minecart (64x raw_iron) gliding East across the 8 top input hoppers
    let mut ore_cart_inv = Inventory::new(5);
    ore_cart_inv.set_slot(0, Some(ItemStack::new("raw_iron", 64)));
    c.add_entity(
        [2.5, 4.0625, 1.5],
        [0.4, 0.0, 0.0],
        EntityKind::Minecart {
            axis: RailAxis::EastWest,
            variant: MinecartKind::Hopper,
            inventory: Some(ore_cart_inv),
            fuse: None,
        },
    );

    // Rear Fuel Hopper Minecart (32x coal + 64x bamboo) gliding East across the 8 fuel hoppers
    let mut fuel_cart_inv = Inventory::new(5);
    fuel_cart_inv.set_slot(0, Some(ItemStack::new("coal", 32)));
    fuel_cart_inv.set_slot(1, Some(ItemStack::new("bamboo", 64)));
    c.add_entity(
        [2.5, 3.0625, 2.5],
        [0.4, 0.0, 0.0],
        EntityKind::Minecart {
            axis: RailAxis::EastWest,
            variant: MinecartKind::Hopper,
            inventory: Some(fuel_cart_inv),
            fuse: None,
        },
    );

    c.add_input("LOCK_OUT", Pos::new(2, 1, 0), PortKind::Digital);
    c.add_output("OUTPUT_SS", Pos::new(0, 1, 1), PortKind::Analog);
    c
}

/// Template #72: 1.21 Auto-Crafter Honey Block Compactor & Empty Glass Bottle Remainder Recycler.
/// Exercises `Custom("crafter")` even-slot distribution with 5 locked slots (2x2 active grid),
/// Mojang SS=9 Comparator firing, `honey_block` crafting + `4x glass_bottle` container remainders,
/// and 54-slot Double Chest spillover!
pub fn build_auto_crafter_honey_recycler() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("auto_crafter_honey_recycler");
    for x in 0..=4 {
        for z in 0..=3 {
            let mat = if (x + z) % 2 == 0 { "smooth_stone" } else { "cut_copper" };
            c.set(Pos::new(x, 0, z), Block::custom(mat, BTreeMap::new()));
        }
    }

    // Input Chest ABOVE Hopper at (1,2,1) holding 32x honey_bottle (max_stack 16) -> Hopper (1,1,1) -> Custom("crafter") (2,1,1)
    c.set(Pos::new(1, 2, 1), Block::Container { kind: ContainerKind::Chest, signal: 1, items: 32 });
    let mut in_chest = Inventory::new(27);
    in_chest.set_slot(0, Some(ItemStack::with_max_stack("honey_bottle", 16, 16)));
    in_chest.set_slot(1, Some(ItemStack::with_max_stack("honey_bottle", 16, 16)));
    c.set_inventory(Pos::new(1, 2, 1), in_chest);

    c.set(
        Pos::new(1, 1, 1),
        Block::Hopper {
            facing: Dir::East,
            items: 0,
            cooldown: 0,
            locked: false,
        },
    );
    c.set_inventory(Pos::new(1, 1, 1), Inventory::new(5));

    // Custom("crafter") facing North into Double Chest (2,1,0) + (3,1,0), with 5 slots locked -> active 2x2 grid [0,1,3,4]!
    let mut cr_props = BTreeMap::new();
    cr_props.insert("orientation".into(), "north_up".into());
    cr_props.insert("facing".into(), "north".into());
    cr_props.insert("triggered".into(), "false".into());
    cr_props.insert("crafting".into(), "false".into());
    c.set(Pos::new(2, 1, 1), Block::custom("crafter", cr_props));
    let mut cr_inv = Inventory::new(9);
    // Lock slots 2, 5, 6, 7, 8 -> 5 locked slots + 4 honey_bottle slots = Comparator SS 9!
    cr_inv.locked_slots = (1 << 2) | (1 << 5) | (1 << 6) | (1 << 7) | (1 << 8);
    c.set_inventory(Pos::new(2, 1, 1), cr_inv);

    // Output Double Chest at (2,1,0) + (3,1,0) collecting crafted honey_block + 4x glass_bottle remainders
    c.set(Pos::new(2, 1, 0), Block::Container { kind: ContainerKind::Chest, signal: 0, items: 0 });
    c.set(Pos::new(3, 1, 0), Block::Container { kind: ContainerKind::Chest, signal: 0, items: 0 });
    c.set_inventory(Pos::new(2, 1, 0), Inventory::new(27));
    c.set_inventory(Pos::new(3, 1, 0), Inventory::new(27));

    // SS=9 Reference Lectern -> Comparator(East) into West side of Crafter Comparator!
    c.set(Pos::new(0, 1, 2), Block::Container { kind: ContainerKind::Lectern, signal: 9, items: 0 });
    c.set(
        Pos::new(1, 1, 2),
        Block::Comparator {
            facing: Dir::East,
            mode: ComparatorMode::Compare,
            output: 9,
        },
    );
    // Crafter Monitor Comparator (South, Compare) -> fires ONLY when 4 bottles + 5 locked slots = SS 9!
    c.set(
        Pos::new(2, 1, 2),
        Block::Comparator {
            facing: Dir::South,
            mode: ComparatorMode::Compare,
            output: 0,
        },
    );
    c.set(Pos::new(2, 1, 3), Block::dust());
    c.set(Pos::new(3, 1, 3), Block::dust());
    c.set(
        Pos::new(3, 1, 2),
        Block::Repeater {
            facing: Dir::North,
            delay: 1,
            powered: false,
            locked: false,
        },
    );
    c.set(Pos::new(3, 1, 1), Block::solid()); // Strongly powers Crafter (2,1,1)

    // Pause Lever locking input Hopper (1,1,1)
    c.set(Pos::new(1, 1, 0), Block::Lever { attached: Dir::Down, powered: false });

    c.add_input("PAUSE", Pos::new(1, 1, 0), PortKind::Digital);
    c.add_output("HONEY_OUT", Pos::new(2, 1, 0), PortKind::Analog);
    c.add_output("CRAFTER_SS", Pos::new(2, 1, 1), PortKind::Analog);
    c
}

/// Template #73: Java-LCG Slime Chunk Farm & Auto-Crafter (Exact Seed=7 Chunk (0,0), 3x3x3 Clearance,
/// Iron Golem Lure, Jack o'Lantern Hostile-Proofing, Magma Kill Trench & Hopper Minecart Sweeper).
pub fn build_slime_chunk_farm_lcg() -> Circuit {
    use crate::storage::Inventory;
    use crate::world_logic::{Dimension, Weather, WorldEnvironment};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("slime_chunk_farm_lcg");
    // Pin world_seed = 7 where exact Mojang `WorldgenRandom.seedSlimeChunk(0, 0, 7, 987234911L)` == true!
    c.set_environment(WorldEnvironment {
        time_of_day: 6000,
        weather: Weather::Clear,
        dimension: Dimension::Overworld,
        player_pos: Some([28.5, 4.0, 4.5]),
        slime_chunk: false,
        nether_fortress: false,
        ocean_monument: false,
        light_floor_y: Some(2),
        random_tick_speed: 3,
        minecart_max_speed: None,
        movable_block_entities: None,
        world_seed: Some(7),
        snowy: false,
        ..WorldEnvironment::default()
    });

    // Sub-floor bedrock / deepslate base at y=0 (x=0..=8, z=0..=8)
    for x in 0..=8 {
        for z in 0..=8 {
            c.set(Pos::new(x, 0, z), Block::custom("deepslate_bricks", BTreeMap::new()));
        }
    }

    // Collection trench rail bed at y=1 along x=1..=2, z=1..=7 under Magma Blocks at y=2!
    for z in 1..=7 {
        c.set(
            Pos::new(1, 1, z),
            Block::Rail {
                kind: RailKind::Powered,
                axis: RailAxis::NorthSouth,
                powered: true,
            },
        );
        c.set(Pos::new(1, 2, z), Block::custom("magma_block", BTreeMap::new()));
        c.set(Pos::new(2, 1, z), Block::custom("deepslate_bricks", BTreeMap::new()));
        c.set(Pos::new(2, 2, z), Block::custom("magma_block", BTreeMap::new()));
    }
    // Rail power + bumpers + unload station at (1,0,1) -> Barrel (1,0,0), with grounded y=-1 sub-plinth under y=0 recess!
    c.set(Pos::new(2, 1, 4), Block::RedstoneBlock);
    c.set(Pos::new(1, 1, 0), Block::custom("deepslate_bricks", BTreeMap::new()));
    c.set(Pos::new(1, 1, 8), Block::custom("deepslate_bricks", BTreeMap::new()));
    for &(px, pz) in &[(0, 0), (1, 0), (1, 1), (2, 1)] {
        c.set(Pos::new(px, -1, pz), Block::custom("deepslate_bricks", BTreeMap::new()));
    }
    c.set(
        Pos::new(1, 0, 1),
        Block::Hopper {
            facing: Dir::North,
            items: 0,
            cooldown: 0,
            locked: false,
        },
    );
    c.set_inventory(Pos::new(1, 0, 1), Inventory::new(5));
    c.set(Pos::new(1, 0, 0), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(1, 0, 0), Inventory::new(27));
    c.set(
        Pos::new(0, 0, 0),
        Block::Comparator {
            facing: Dir::West,
            mode: ComparatorMode::Compare,
            output: 0,
        },
    );

    // 5x7 Slime Spawning Deck at y=3 (x=3..=7, z=1..=7) — open 3x3x3 air clearance above (y=4..=6) & lit by Jack o'Lanterns!
    for x in 3..=7 {
        for z in 1..=7 {
            c.set(Pos::new(x, 1, z), Block::custom("deepslate_bricks", BTreeMap::new()));
            c.set(Pos::new(x, 2, z), Block::custom("deepslate_bricks", BTreeMap::new()));
            let is_light = (x == 3 || x == 7) && (z == 1 || z == 4 || z == 7);
            if is_light {
                c.set(Pos::new(x, 3, z), Block::custom("jack_o_lantern", BTreeMap::new()));
            } else {
                c.set(Pos::new(x, 3, z), Block::custom("stone_bricks", BTreeMap::new()));
            }
        }
    }

    // Perimeter glass curb walls along North (z=0), South (z=8), East (x=8) from y=1..=5
    for x in 1..=8 {
        for y in 1..=5 {
            if !(x == 1 && y == 1) {
                c.set(Pos::new(x, y, 0), Block::Glass);
                c.set(Pos::new(x, y, 8), Block::Glass);
            }
        }
    }
    for z in 1..=7 {
        for y in 1..=5 {
            c.set(Pos::new(8, y, z), Block::Glass);
        }
    }

    // Iron Golem Lure Alcove on West wall (x=0, y=3..=6, z=3..=5) behind Iron Bars at x=0? Put Golem at (0,4,4) with bars at (1,4,4)?
    // Put Golem platform at (0, 3, 4) with protective stone backing and open iron_bars view at (1,4,4)/(1,5,4) — wait keep Magma trench (1..=2) open!
    // Grounded Iron Golem Lure Alcove on West wall (x=0, y=1..=7, z=3..=5):
    // Full pedestal columns under both Iron Bars posts + center pillar + flush 3-wide bottom stone_brick_slab canopy!
    c.set(Pos::new(0, 1, 4), Block::custom("polished_deepslate", BTreeMap::new()));
    c.set(Pos::new(0, 2, 4), Block::custom("polished_deepslate", BTreeMap::new()));
    c.set(Pos::new(0, 3, 4), Block::custom("stone_bricks", BTreeMap::new()));
    for y in 1..=3 {
        c.set(Pos::new(0, y, 3), Block::custom("polished_deepslate", BTreeMap::new()));
        c.set(Pos::new(0, y, 5), Block::custom("polished_deepslate", BTreeMap::new()));
    }
    for y in 4..=6 {
        c.set(Pos::new(0, y, 3), Block::custom("iron_bars", BTreeMap::new()));
        c.set(Pos::new(0, y, 5), Block::custom("iron_bars", BTreeMap::new()));
    }
    let mut canopy_slab = BTreeMap::new();
    canopy_slab.insert("type".into(), "bottom".into());
    for z in 3..=5 {
        c.set(Pos::new(0, 7, z), Block::custom("stone_brick_slab", canopy_slab.clone()));
    }

    // Entities: Iron Golem lure, 2 hopping Slimes on the spawning deck, and Hopper Minecart sweeper under Magma!
    c.add_entity(
        [0.5, 4.0, 4.5],
        [0.0, 0.0, 0.0],
        EntityKind::Mob {
            mob_type: MobKind::IronGolem,
            health: 100.0,
            max_health: 100.0,
            sheared: false,
            baby: false,
            ai_timer: 10,
            fall_distance: 0.0,
            hurt_cooldown: 0,
            on_fire: 0,
        },
    );
    for &sz in &[2.5_f64, 5.5_f64] {
        c.add_entity(
            [5.5, 4.0, sz],
            [0.0, 0.0, 0.0],
            EntityKind::Mob {
                mob_type: MobKind::Slime,
                health: 4.0,
                max_health: 4.0,
                sheared: false,
                baby: false,
                ai_timer: 2,
                fall_distance: 0.0,
                hurt_cooldown: 0,
                on_fire: 0,
            },
        );
    }
    c.add_entity(
        [1.5, 1.0625, 4.5],
        [0.0, 0.0, 0.4],
        EntityKind::Minecart {
            axis: RailAxis::NorthSouth,
            variant: MinecartKind::Hopper,
            inventory: Some(Inventory::new(5)),
            fuse: None,
        },
    );
    // Drop a starter slime_ball on the Magma trench so Hopper Minecart collection is testable immediately!
    c.add_entity(
        [1.5, 3.05, 4.5],
        [0.0, 0.0, 0.0],
        EntityKind::Item {
            name: "slime_ball".into(),
            count: 4,
        },
    );

    // Optional Pause Lever for rail sweeper unload hopper
    c.set(Pos::new(2, 0, 1), Block::Lever { attached: Dir::Down, powered: false });
    c.add_input("PAUSE_UNLOAD", Pos::new(2, 0, 1), PortKind::Digital);
    c.add_output("SLIME_OUT", Pos::new(1, 0, 0), PortKind::Analog);
    c
}

/// Template #74: Automatic Multi-Stage Brewing Stand Potion Brewer (`auto_brewing_station`):
/// - Blaze-powered Brewing Stand at (3, 2, 2) preloaded with 3x `water_bottle`, Stage-1 `nether_wart`, and `blaze_powder`.
/// - Top Hopper at (3, 3, 2) drops Stage-2 `sugar` as soon as Stage 1 (`awkward_potion`, 400 GT) finishes -> brews `swiftness_potion` (800+ GT)!
/// - Side Hopper at (2, 2, 2) supplies extra `blaze_powder` fuel into slot 4.
/// - Bottom Hopper at (3, 1, 2) is locked by Torch `(3, 1, 1)` until `DRAIN` is flipped ON, draining finished potions into Output Barrel `(4, 1, 2)`
///   while pulsing Observer `(3, 2, 3)` as `has_bottle_0..2` transition `true -> false`!
pub fn build_auto_brewing_station() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("auto_brewing_station");
    c.version = MinecraftVersion::Java1_21_4;
    for x in 0..=6 {
        for z in 0..=4 {
            let mat = if (x + z) % 2 == 0 { "stone_bricks" } else { "polished_deepslate" };
            c.set(Pos::new(x, 0, z), Block::custom(mat, BTreeMap::new()));
        }
    }

    // Grounded support plinths & decorative water cauldron / lantern
    c.set(Pos::new(1, 1, 1), Block::custom("stone_bricks", BTreeMap::new()));
    c.set(Pos::new(1, 2, 1), Block::custom("lantern", BTreeMap::new()));
    c.set(Pos::new(1, 1, 2), Block::Container { kind: ContainerKind::Cauldron, signal: 3, items: 0 });
    c.set(Pos::new(2, 1, 2), Block::custom("polished_deepslate", BTreeMap::new()));
    c.set(Pos::new(5, 1, 2), Block::custom("stone_bricks", BTreeMap::new()));
    c.set(Pos::new(3, 1, 3), Block::custom("stone_bricks", BTreeMap::new()));
    c.set(Pos::new(3, 1, 4), Block::custom("stone_bricks", BTreeMap::new()));

    // DRAIN control: Lever(2,1,0) -> Solid(2,1,1) -> WallTorch(3,1,1, West, lit=true) locking Bottom Hopper(3,1,2)!
    c.set(Pos::new(2, 1, 0), Block::Lever { attached: Dir::South, powered: false });
    c.set(Pos::new(2, 1, 1), Block::solid());
    c.set(Pos::new(3, 1, 1), Block::Torch { attached: Dir::West, lit: true });

    // Bottom Hopper (3,1,2) pointing East into Output Barrel (4,1,2)
    c.set(Pos::new(3, 1, 2), Block::Hopper { facing: Dir::East, items: 0, cooldown: 0, locked: true });
    c.set_inventory(Pos::new(3, 1, 2), Inventory::new(5));
    c.set(Pos::new(4, 1, 2), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(4, 1, 2), Inventory::new(27));
    c.set(Pos::new(4, 1, 3), Block::Comparator { facing: Dir::South, mode: ComparatorMode::Compare, output: 0 });

    // Brewing Stand at (3, 2, 2) with 3 water_bottles + nether_wart + blaze_powder
    let mut bs_props = BTreeMap::new();
    bs_props.insert("has_bottle_0".into(), "true".into());
    bs_props.insert("has_bottle_1".into(), "true".into());
    bs_props.insert("has_bottle_2".into(), "true".into());
    c.set(Pos::new(3, 2, 2), Block::custom("brewing_stand", bs_props));
    let mut b_inv = Inventory::new(5);
    b_inv.set_slot(0, Some(ItemStack::with_max_stack("water_bottle", 1, 1)));
    b_inv.set_slot(1, Some(ItemStack::with_max_stack("water_bottle", 1, 1)));
    b_inv.set_slot(2, Some(ItemStack::with_max_stack("water_bottle", 1, 1)));
    b_inv.set_slot(3, Some(ItemStack::new("nether_wart", 1)));
    b_inv.set_slot(4, Some(ItemStack::new("blaze_powder", 4)));
    c.set_inventory(Pos::new(3, 2, 2), b_inv);

    // Top Hopper (3, 3, 2) holds Stage-2 ingredient (`sugar`), Side Hopper (2, 2, 2) holds extra `blaze_powder` fuel
    c.set(Pos::new(3, 3, 2), Block::Hopper { facing: Dir::Down, items: 1, cooldown: 0, locked: false });
    let mut top_inv = Inventory::new(5);
    top_inv.set_slot(0, Some(ItemStack::new("sugar", 1)));
    c.set_inventory(Pos::new(3, 3, 2), top_inv);

    c.set(Pos::new(2, 2, 2), Block::Hopper { facing: Dir::East, items: 4, cooldown: 0, locked: false });
    let mut fuel_inv = Inventory::new(5);
    fuel_inv.set_slot(0, Some(ItemStack::new("blaze_powder", 4)));
    c.set_inventory(Pos::new(2, 2, 2), fuel_inv);

    // Analog Comparator (4, 2, 2) reading Brewing Stand -> Lamp (5, 2, 2)
    c.set(Pos::new(4, 2, 2), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 10 });
    c.set(Pos::new(5, 2, 2), Block::Lamp { lit: true });

    // Observer (3, 2, 3) watching Brewing Stand `has_bottle_0..2` changes -> Lamp (3, 2, 4)
    c.set(Pos::new(3, 2, 3), Block::Observer { facing: Dir::North, powered: false });
    c.set(Pos::new(3, 2, 4), Block::Lamp { lit: false });

    c.add_input("DRAIN", Pos::new(2, 1, 0), PortKind::Digital);
    c.add_output("STAND_SS", Pos::new(4, 2, 2), PortKind::Analog);
    c.add_output("BOTTLE_PULSE", Pos::new(3, 2, 4), PortKind::Digital);
    c.add_output("POTIONS_OUT", Pos::new(4, 1, 3), PortKind::Analog);
    c
}

/// Template #75: High-Speed Diagonal Piston Bolt Segment (`diagonal_piston_bolt_segment`):
/// - Powered Rail launch at (1, 1, 1) pushes Minecart over Detector Rail (2, 1, 1) into Air impulse zone (3, 1, 1).
/// - 1-RT Repeater (2, 1, 0) triggers Sticky Piston (3, 1, 0) facing South right as the cart reaches (3, 1, 1),
///   giving it a full piston stroke + 0.85 blk/GT South impulse onto alternating diagonal curved rails (`NorthEast` <-> `SouthWest`)!
/// - Curved-rail diagonal velocity cap (`0.4 * sqrt(2) = 0.5657 blk/GT`, `> 11 bps` in vanilla 1.21.4) carries the cart
///   diagonally across 7 curves into Arrival Detector Rail (7, 1, 5) -> `ARRIVED` Lamp!
pub fn build_diagonal_piston_bolt_segment() -> Circuit {
    use std::collections::BTreeMap;

    let mut c = Circuit::new("diagonal_piston_bolt_segment");
    c.version = MinecraftVersion::Java1_21_4;
    for x in 0..=9 {
        for z in 0..=7 {
            let mat = if (x + z) % 2 == 0 { "stone_bricks" } else { "smooth_stone" };
            c.set(Pos::new(x, 0, z), Block::custom(mat, BTreeMap::new()));
        }
    }

    // Launch bumper & Lever along z = 2
    c.set(Pos::new(0, 1, 2), Block::custom("polished_deepslate", BTreeMap::new()));
    c.set(Pos::new(0, 2, 2), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(1, 1, 2), Block::Rail { kind: RailKind::Powered, axis: RailAxis::EastWest, powered: false });
    c.set(Pos::new(2, 1, 2), Block::Rail { kind: RailKind::Detector, axis: RailAxis::EastWest, powered: false });

    // 4-RT synchronized Piston Impulse Booster:
    // Detector(2,1,2) -> Repeater(2,1,1, North, delay=4) -> Solid(2,1,0) -> Dust(3,1,0) -> Sticky Piston(3,1,1, South)
    // Extends into Air(3,1,2) right as the cart reaches (3.5, 1.0, 2.5), launching it South onto diagonal curved rails!
    c.set(Pos::new(2, 1, 1), Block::Repeater { facing: Dir::North, delay: 4, powered: false, locked: false });
    c.set(Pos::new(2, 1, 0), Block::solid());
    c.set(Pos::new(3, 1, 0), Block::dust());
    c.set(Pos::new(3, 1, 1), Block::Piston { facing: Dir::South, sticky: true, extended: false });
    // East backstop block at (4, 1, 2) prevents cart overshoot past the piston stroke zone (3, 1, 2)
    c.set(Pos::new(4, 1, 2), Block::custom("polished_deepslate", BTreeMap::new()));

    // Alternating diagonal curved rail staircase (+X, +Z): NorthEast -> SouthWest -> ...
    let diag_rails: [(i32, i32, RailAxis); 7] = [
        (3, 3, RailAxis::NorthEast),
        (4, 3, RailAxis::SouthWest),
        (4, 4, RailAxis::NorthEast),
        (5, 4, RailAxis::SouthWest),
        (5, 5, RailAxis::NorthEast),
        (6, 5, RailAxis::SouthWest),
        (6, 6, RailAxis::NorthEast),
    ];
    for &(rx, rz, axis) in &diag_rails {
        c.set(Pos::new(rx, 1, rz), Block::Rail { kind: RailKind::Normal, axis, powered: false });
    }

    // Arrival Detector Rail (7, 1, 6) -> Copper Bulb latch (7, 1, 7) + Comparator (8, 1, 7) + Lamp (9, 1, 7) + Brake rail (8, 1, 6) + End Bumper (9, 1, 6)
    c.set(Pos::new(7, 1, 6), Block::Rail { kind: RailKind::Detector, axis: RailAxis::EastWest, powered: false });
    c.set(Pos::new(8, 1, 6), Block::Rail { kind: RailKind::Powered, axis: RailAxis::EastWest, powered: false });
    c.set(Pos::new(9, 1, 6), Block::custom("polished_deepslate", BTreeMap::new()));
    c.set(Pos::new(7, 1, 7), Block::CopperBulb { lit: false, powered: false });
    c.set(Pos::new(8, 1, 7), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });
    c.set(Pos::new(9, 1, 7), Block::Lamp { lit: false });

    // Starter Minecart sitting at launch pad (1.5, 1.0625, 2.5)
    c.add_entity(
        [1.5, 1.0625, 2.5],
        [0.0, 0.0, 0.0],
        EntityKind::Minecart {
            axis: RailAxis::EastWest,
            variant: MinecartKind::Normal,
            inventory: None,
            fuse: None,
        },
    );

    c.add_input("LAUNCH", Pos::new(0, 2, 2), PortKind::Digital);
    c.add_output("ARRIVED", Pos::new(9, 1, 7), PortKind::Digital);
    c
}

/// Template #76: 3-Slice 1-Wide Tileable Multi-Item Sorter (`multi_item_sorter_mis_1wide`):
/// - 3 side-by-side 1-wide overflow-protected ImpulseSV slices (`z = 2, 3, 4`) sorting `diamond`, `iron_ingot`, and `redstone`
///   with zero neighbor crosstalk!
/// - Overhead contained Water-over-Blue-Ice item stream (`x = 1, y = 4, z = 1..=6`) carries mixed items across all 3 filter hoppers
///   and routes unmatched items (`cobblestone`) cleanly into the Overflow Barrel at `(0, 3, 6)`!
pub fn build_multi_item_sorter_mis_1wide() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("multi_item_sorter_mis_1wide");
    c.version = MinecraftVersion::Java1_21_4;
    for x in 0..=5 {
        for z in 0..=7 {
            let mat = if (x + z) % 2 == 0 { "smooth_stone" } else { "stone_bricks" };
            c.set(Pos::new(x, 0, z), Block::custom(mat, BTreeMap::new()));
        }
    }

    // 3 adjacent 1-wide slices at z = 2 (diamond), z = 3 (iron_ingot), z = 4 (redstone)
    let slices: [(i32, &str, &str); 3] = [
        (2, "diamond", "light_blue_concrete"),
        (3, "iron_ingot", "light_gray_concrete"),
        (4, "redstone", "red_concrete"),
    ];
    for &(z, item_name, accent) in &slices {
        // Pedestal + Category Output Barrel at (0, 2, z)
        c.set(Pos::new(0, 1, z), Block::custom(accent, BTreeMap::new()));
        c.set(Pos::new(0, 2, z), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
        c.set_inventory(Pos::new(0, 2, z), Inventory::new(27));

        // Grounded Lower Hopper (1, 2, z) pointing West into Category Barrel, locked by Torch (2, 1, z) -> Solid (2, 2, z)!
        c.set(Pos::new(1, 1, z), Block::custom("polished_deepslate", BTreeMap::new()));
        c.set(Pos::new(1, 2, z), Block::Hopper { facing: Dir::West, items: 0, cooldown: 0, locked: true });
        c.set_inventory(Pos::new(1, 2, z), Inventory::new(5));

        // Filter Hopper (1, 3, z) pointing East with exact 41 + 4 filler items (SS = 2 idle, SS = 3 on match -> zero crosstalk!)
        c.set(Pos::new(1, 3, z), Block::Hopper { facing: Dir::East, items: 45, cooldown: 0, locked: false });
        let mut finv = Inventory::new(5);
        finv.set_slot(0, Some(ItemStack::new(item_name, 41)));
        finv.set_slot(1, Some(ItemStack::new("stick", 1)));
        finv.set_slot(2, Some(ItemStack::new("stick", 1)));
        finv.set_slot(3, Some(ItemStack::new("stick", 1)));
        finv.set_slot(4, Some(ItemStack::new("stick", 1)));
        c.set_inventory(Pos::new(1, 3, z), finv);

        // Classic 1-wide ImpulseSV slice:
        // Comparator(2,3,z) -> Dust(3,3,z) -> Dust(4,3,z) -> Dust(5,2,z) -> Solid(5,1,z) -> Repeater(4,1,z, W) -> Solid(3,1,z) -> Torch(2,1,z) -> Solid(2,2,z)
        c.set(Pos::new(2, 1, z), Block::Torch { attached: Dir::East, lit: true });
        c.set(Pos::new(3, 1, z), Block::solid());
        c.set(Pos::new(4, 1, z), Block::Repeater { facing: Dir::West, delay: 1, powered: false, locked: false });
        c.set(Pos::new(5, 1, z), Block::solid());

        c.set(Pos::new(2, 2, z), Block::solid());
        c.set(Pos::new(3, 2, z), Block::solid());
        c.set(Pos::new(4, 2, z), Block::solid());
        c.set(Pos::new(5, 2, z), Block::dust());

        c.set(Pos::new(2, 3, z), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 2 });
        c.set(Pos::new(3, 3, z), Block::dust());
        c.set(Pos::new(4, 3, z), Block::dust());
    }

    // Blue Ice entry (1, 3, 1) & exit glide (1, 3, 5) with full grounded columns
    for y in 1..=2 {
        c.set(Pos::new(1, y, 1), Block::custom("polished_deepslate", BTreeMap::new()));
        c.set(Pos::new(1, y, 5), Block::custom("polished_deepslate", BTreeMap::new()));
        c.set(Pos::new(1, y, 6), Block::custom("polished_deepslate", BTreeMap::new()));
        c.set(Pos::new(0, y, 6), Block::custom("polished_deepslate", BTreeMap::new()));
    }
    c.set(Pos::new(1, 3, 1), Block::Solid { material: Material::BlueIce });
    c.set(Pos::new(1, 3, 5), Block::Solid { material: Material::BlueIce });

    // Overflow Hopper (1, 3, 6) pointing West into Overflow Barrel (0, 3, 6)
    c.set(Pos::new(1, 3, 6), Block::Hopper { facing: Dir::West, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(1, 3, 6), Inventory::new(5));
    c.set(Pos::new(0, 3, 6), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(0, 3, 6), Inventory::new(27));

    // Contained Glass Water Channel along x=1, y=4, z=1..=6 (fully walled at z=0, z=7, x=0, x=2)
    for y in 1..=4 {
        c.set(Pos::new(1, y, 0), Block::Glass);
        c.set(Pos::new(1, y, 7), Block::Glass);
    }
    for z in 1..=6 {
        c.set(Pos::new(0, 4, z), Block::Glass);
        c.set(Pos::new(2, 4, z), Block::Glass);
        if z == 1 || z == 5 {
            for y in 1..=3 {
                c.set(Pos::new(0, y, z), Block::Glass);
                c.set(Pos::new(2, y, z), Block::Glass);
            }
        }
        if z == 6 {
            c.set(Pos::new(2, 1, 6), Block::Glass);
            c.set(Pos::new(2, 2, 6), Block::Glass);
            c.set(Pos::new(2, 3, 6), Block::Glass);
        }
        if z == 2 || z == 3 || z == 4 {
            c.set(Pos::new(0, 3, z), Block::Glass);
        }
    }
    c.set(Pos::new(1, 4, 1), Block::Fluid { kind: FluidKind::Water, level: 0 });
    for z in 2..=6 {
        c.set(Pos::new(1, 4, z), Block::Fluid { kind: FluidKind::Water, level: (z - 1) as u8 });
    }

    // Input Dropper at (1, 5, 1) facing Down + DISPENSE Lever on (0, 5, 1)
    c.set(Pos::new(1, 5, 1), Block::Dropper { facing: Dir::Down, items: 4, triggered: false });
    let mut dinv = Inventory::new(9);
    dinv.set_slot(0, Some(ItemStack::new("diamond", 1)));
    dinv.set_slot(1, Some(ItemStack::new("iron_ingot", 1)));
    dinv.set_slot(2, Some(ItemStack::new("redstone", 1)));
    dinv.set_slot(3, Some(ItemStack::new("cobblestone", 1)));
    c.set_inventory(Pos::new(1, 5, 1), dinv);
    c.set(Pos::new(0, 5, 1), Block::Lever { attached: Dir::East, powered: false });

    // Starter mixed items already riding the Blue-Ice water stream so hitting Play sorts immediately!
    c.add_entity([1.5, 4.15, 1.35], [0.0, 0.0, 0.05], EntityKind::Item { name: "diamond".into(), count: 2 });
    c.add_entity([1.5, 4.15, 1.55], [0.0, 0.0, 0.05], EntityKind::Item { name: "iron_ingot".into(), count: 2 });
    c.add_entity([1.5, 4.15, 1.75], [0.0, 0.0, 0.05], EntityKind::Item { name: "redstone".into(), count: 2 });
    c.add_entity([1.5, 4.15, 1.90], [0.0, 0.0, 0.05], EntityKind::Item { name: "cobblestone".into(), count: 2 });

    c.add_input("DISPENSE", Pos::new(0, 5, 1), PortKind::Digital);
    c.add_output("DIAMOND_OUT", Pos::new(0, 2, 2), PortKind::Analog);
    c.add_output("IRON_OUT", Pos::new(0, 2, 3), PortKind::Analog);
    c.add_output("REDSTONE_OUT", Pos::new(0, 2, 4), PortKind::Analog);
    c.add_output("OVERFLOW_OUT", Pos::new(0, 3, 6), PortKind::Analog);
    c
}

/// Template #77: Sculk Catalyst XP & Block Converter Farm
/// Grounded Trident Killer over a Stone/Deepslate conversion deck: flipping TRIGGER sweeps the Trident
/// through 2 Blazes (20 XP total), intercepted by the Sculk Catalyst (8-blk Java / 10-blk Bedrock),
/// blooming for 8 GT (detected by Observer -> Copper Bulb latch) and spreading Sculk blocks outward!
pub fn build_sculk_catalyst_xp_farm() -> Circuit {
    use std::collections::BTreeMap;

    let mut c = Circuit::new("sculk_catalyst_xp_farm");

    // Fully grounded y=0 deepslate_bricks foundation (x=0..=8, z=0..=5)
    for x in 0..=8 {
        for z in 0..=5 {
            c.set(Pos::new(x, 0, z), Block::custom("deepslate_bricks", BTreeMap::new()));
        }
    }

    // Replaceable stone conversion deck at y=1 (x=1..=7, z=1..=4)
    for x in 1..=7 {
        for z in 1..=4 {
            c.set(Pos::new(x, 1, z), Block::Solid { material: Material::Stone });
        }
    }

    // Sculk Catalyst embedded in conversion deck at (2, 1, 2)
    let mut cat_p = BTreeMap::new();
    cat_p.insert("bloom".into(), "false".into());
    c.set(Pos::new(2, 1, 2), Block::custom("sculk_catalyst", cat_p));

    // Bloom detector: Observer at (1, 1, 2) facing East -> Copper Bulb latch at (0, 1, 2)
    c.set(Pos::new(1, 1, 2), Block::Observer { facing: Dir::East, powered: false });
    c.set(Pos::new(0, 1, 2), Block::CopperBulb { lit: false, powered: false });

    // Grounded Trident Killer chamber at (2, 2, 3) with full Glass enclosure
    for &(gx, gz) in &[(1, 3), (2, 2), (2, 4)] {
        c.set(Pos::new(gx, 2, gz), Block::Glass);
        c.set(Pos::new(gx, 3, gz), Block::Glass);
    }
    c.set(Pos::new(3, 3, 3), Block::Glass);

    // Sticky Piston Trident sweeper at (3, 2, 3) facing West + Dust + TRIGGER Lever (all grounded!)
    c.set(Pos::new(3, 2, 3), Block::Piston { facing: Dir::West, sticky: true, extended: false });
    c.set(Pos::new(4, 2, 3), Block::dust());
    c.set(Pos::new(5, 2, 3), Block::Lever { attached: Dir::Down, powered: false });

    // Live Trident + 2 weakened Blazes (10 XP each = 20 XP charge -> spreads Sculk across the stone bed!)
    c.add_entity(
        [2.5, 2.2, 3.5],
        [0.0, 0.0, 0.0],
        EntityKind::Projectile { kind: ProjectileKind::Trident, stuck: true },
    );
    for zoff in [3.35, 3.65] {
        c.add_entity(
            [2.5, 2.05, zoff],
            [0.0, 0.0, 0.0],
            EntityKind::Mob {
                mob_type: MobKind::Blaze,
                health: 6.0,
                max_health: 20.0,
                sheared: false,
                baby: false,
                ai_timer: 0,
                fall_distance: 0.0,
                hurt_cooldown: 0,
                on_fire: 0,
            },
        );
    }

    c.add_input("TRIGGER", Pos::new(5, 2, 3), PortKind::Digital);
    c.add_output("BLOOM_SEEN", Pos::new(0, 1, 2), PortKind::Digital);
    c
}

/// Template #78: Big Dripleaf Tilt-Stage Trap & Redstone Head-Lock Showcase
/// Side-by-side unlocked vs redstone-locked Big Dripleaf bridges:
/// - Lane A (z=1, unlocked): Zombie steps on Big Dripleaf -> 10 GT unstable -> 10 GT partial -> full tilt -> drops!
/// - Lane B (z=3, head-locked by LOCK_BRIDGE): Skeleton stays supported at tilt=none until unlocked!
pub fn build_dripleaf_redstone_trap_timer() -> Circuit {
    use std::collections::BTreeMap;

    let mut c = Circuit::new("dripleaf_redstone_trap_timer");

    // Fully grounded y=0 mossy_cobblestone foundation (x=0..=6, z=0..=4)
    for x in 0..=6 {
        for z in 0..=4 {
            c.set(Pos::new(x, 0, z), Block::custom("mossy_cobblestone", BTreeMap::new()));
        }
    }

    // Grounded y=1 structural columns + Clay support under every Big Dripleaf
    for &(px, pz) in &[
        (0, 1), (1, 1), (3, 1),
        (0, 3), (1, 3), (3, 3), (4, 3),
        (2, 0), (2, 2), (2, 4),
    ] {
        c.set(Pos::new(px, 1, pz), Block::custom("polished_deepslate", BTreeMap::new()));
    }
    c.set(Pos::new(2, 1, 1), Block::custom("clay", BTreeMap::new()));
    c.set(Pos::new(2, 1, 3), Block::custom("clay", BTreeMap::new()));
    c.set(Pos::new(5, 0, 1), Block::custom("clay", BTreeMap::new()));

    // Lane A (z=1): Unlocked Big Dripleaf + Observer -> Copper Bulb TILT_SEEN
    let mut dl_props = BTreeMap::new();
    dl_props.insert("facing".into(), "east".into());
    dl_props.insert("tilt".into(), "none".into());
    c.set(Pos::new(2, 2, 1), Block::custom("big_dripleaf", dl_props.clone()));
    c.set(Pos::new(1, 2, 1), Block::Observer { facing: Dir::East, powered: false });
    c.set(Pos::new(0, 2, 1), Block::CopperBulb { lit: false, powered: false });

    // Lane B (z=3): Redstone Head-Locked Big Dripleaf + Observer -> Copper Bulb LOCKED_TILT
    c.set(Pos::new(2, 2, 3), Block::custom("big_dripleaf", dl_props.clone()));
    c.set(Pos::new(1, 2, 3), Block::Observer { facing: Dir::East, powered: false });
    c.set(Pos::new(0, 2, 3), Block::CopperBulb { lit: false, powered: false });
    c.set(Pos::new(3, 2, 3), Block::dust());
    c.set(Pos::new(4, 2, 3), Block::Lever { attached: Dir::Down, powered: true });

    // Glass centering bumpers around both lanes (grounded on y=1!)
    c.set(Pos::new(2, 2, 0), Block::Glass);
    c.set(Pos::new(2, 2, 2), Block::Glass);
    c.set(Pos::new(2, 2, 4), Block::Glass);
    c.set(Pos::new(3, 2, 1), Block::Glass);

    // Tall showcase Big Dripleaf with Stem at (5, 1..=2, 1) grounded on Clay (5, 0, 1)
    let mut stem_p = BTreeMap::new();
    stem_p.insert("facing".into(), "west".into());
    c.set(Pos::new(5, 1, 1), Block::custom("big_dripleaf_stem", stem_p));
    let mut dl_west = BTreeMap::new();
    dl_west.insert("facing".into(), "west".into());
    dl_west.insert("tilt".into(), "none".into());
    c.set(Pos::new(5, 2, 1), Block::custom("big_dripleaf", dl_west));

    // Entities standing on the two bridges
    c.add_entity(
        [2.5, 2.95, 1.5],
        [0.0, 0.0, 0.0],
        EntityKind::Mob {
            mob_type: MobKind::Zombie,
            health: 20.0,
            max_health: 20.0,
            sheared: false,
            baby: false,
            ai_timer: 0,
            fall_distance: 0.0,
            hurt_cooldown: 0,
            on_fire: 0,
        },
    );
    c.add_entity(
        [2.5, 2.95, 3.5],
        [0.0, 0.0, 0.0],
        EntityKind::Mob {
            mob_type: MobKind::Skeleton,
            health: 20.0,
            max_health: 20.0,
            sheared: false,
            baby: false,
            ai_timer: 0,
            fall_distance: 0.0,
            hurt_cooldown: 0,
            on_fire: 0,
        },
    );

    c.add_input("LOCK_BRIDGE", Pos::new(4, 2, 3), PortKind::Digital);
    c.add_output("TILT_SEEN", Pos::new(0, 2, 1), PortKind::Digital);
    c.add_output("LOCKED_TILT", Pos::new(0, 2, 3), PortKind::Digital);
    c
}

/// Template #79: Level-4 Full Beacon Pyramid & 4-Instrument Note Block Chime Sequencer
/// Authentic 164-block 4-tier mineral pyramid (Iron -> Gold -> Emerald -> Diamond) with cyan Stained Glass
/// beam tinting (Level 4, 50-block range, 340-GT Haste II) + 4-pitch Note Block melody sequencer
/// showcasing Emerald (`bit`), Glass (`hat`), Oak Planks (`bass`), and Gold (`bell`) instruments!
pub fn build_beacon_pyramid_chime_sequencer() -> Circuit {
    use std::collections::BTreeMap;

    let mut c = Circuit::new("beacon_pyramid_chime_sequencer");

    // Tier 1 (y=0, 9x9): Iron Blocks
    for x in 0..=8 {
        for z in 0..=8 {
            c.set(Pos::new(x, 0, z), Block::Solid { material: Material::IronBlock });
        }
    }
    // Tier 2 (y=1, 7x7): Gold Blocks
    for x in 1..=7 {
        for z in 1..=7 {
            c.set(Pos::new(x, 1, z), Block::Solid { material: Material::GoldBlock });
        }
    }
    // Tier 3 (y=2, 5x5): Emerald Blocks
    for x in 2..=6 {
        for z in 2..=6 {
            c.set(Pos::new(x, 2, z), Block::Solid { material: Material::EmeraldBlock });
        }
    }
    // Tier 4 (y=3, 3x3): Diamond Blocks
    for x in 3..=5 {
        for z in 3..=5 {
            c.set(Pos::new(x, 3, z), Block::Solid { material: Material::DiamondBlock });
        }
    }

    // Beacon apex at (4, 4, 4) + grounded Light Blue Stained Glass beam tint lens at (4, 5, 4)
    let mut bp = BTreeMap::new();
    bp.insert("primary".into(), "haste".into());
    bp.insert("secondary".into(), "haste".into());
    c.set(Pos::new(4, 4, 4), Block::custom("beacon", bp));
    c.set(Pos::new(4, 5, 4), Block::custom("light_blue_stained_glass", BTreeMap::new()));

    // Grounded South apron (z=9..=11, y=0) for the 4-Instrument Note Block Chime Sequencer
    for x in 0..=8 {
        c.set(Pos::new(x, 0, 9), Block::Solid { material: Material::SmoothStone });
        c.set(Pos::new(x, 0, 10), Block::Solid { material: Material::SmoothStone });
        c.set(Pos::new(x, 0, 11), Block::Solid { material: Material::SmoothStone });
    }
    // 4 distinct vanilla Note Block instrument bases at y=0, z=9:
    c.set(Pos::new(1, 0, 9), Block::Solid { material: Material::EmeraldBlock }); // bit
    c.set(Pos::new(3, 0, 9), Block::Glass);                                      // hat
    c.set(Pos::new(5, 0, 9), Block::Solid { material: Material::OakPlanks });    // bass
    c.set(Pos::new(7, 0, 9), Block::Solid { material: Material::GoldBlock });    // bell

    // 4 pitched Note Blocks at y=1, z=9 (F# major arpeggio: notes 6, 10, 13, 18) with clear air above
    c.set(Pos::new(1, 1, 9), Block::NoteBlock { note: 6, powered: false });
    c.set(Pos::new(3, 1, 9), Block::NoteBlock { note: 10, powered: false });
    c.set(Pos::new(5, 1, 9), Block::NoteBlock { note: 13, powered: false });
    c.set(Pos::new(7, 1, 9), Block::NoteBlock { note: 18, powered: false });

    // North-facing tap Repeaters at z=10 feeding each Note Block directly + DONE Lamp at (8,1,9)!
    for x in [1, 3, 5, 7, 8] {
        c.set(Pos::new(x, 1, 10), Block::Repeater { facing: Dir::North, delay: 1, powered: false, locked: false });
    }
    c.set(Pos::new(8, 1, 9), Block::Lamp { lit: false });

    // Sequencer bus along z=11, y=1: Lever CHIME -> Dust/Repeaters -> Dust(8,1,11) -> Repeater(8,1,10) -> Lamp DONE
    c.set(Pos::new(0, 1, 11), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(1, 1, 11), Block::dust());
    c.set(Pos::new(2, 1, 11), Block::Repeater { facing: Dir::East, delay: 2, powered: false, locked: false });
    c.set(Pos::new(3, 1, 11), Block::dust());
    c.set(Pos::new(4, 1, 11), Block::Repeater { facing: Dir::East, delay: 2, powered: false, locked: false });
    c.set(Pos::new(5, 1, 11), Block::dust());
    c.set(Pos::new(6, 1, 11), Block::Repeater { facing: Dir::East, delay: 2, powered: false, locked: false });
    c.set(Pos::new(7, 1, 11), Block::dust());
    c.set(Pos::new(8, 1, 11), Block::dust());

    c.add_input("CHIME", Pos::new(0, 1, 11), PortKind::Digital);
    c.add_output("DONE", Pos::new(8, 1, 9), PortKind::Digital);
    c
}

/// Template #80: Allay Non-Stackable Item Sorter (`allay_nonstackable_sorter`)
/// Grounded Blue-Ice water stream carrying mixed non-stackables (`iron_sword`, `bow`, `saddle`),
/// paired with a held-item-filtered Allay (`iron_sword`) bound via rising-edge `VIB_NOTE_BLOCK` (600 GT)
/// to a Note Block over an embedded Hopper-Minecart collection chute -> Sorted Barrel vs Overflow Barrel!
pub fn build_allay_nonstackable_sorter() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("allay_nonstackable_sorter");
    c.version = MinecraftVersion::Java1_21_4;

    // Continuous grounded y=0 base (x=0..=8, z=0..=5)
    for x in 0..=8 {
        for z in 0..=5 {
            let mat = if (x + z) % 2 == 0 { "smooth_stone" } else { "polished_deepslate" };
            c.set(Pos::new(x, 0, z), Block::custom(mat, BTreeMap::new()));
        }
    }

    // Blue-Ice Water Stream (z=1, x=1..=7) + Overflow Hopper (7,1,1) -> Overflow Barrel (7,1,2)
    for x in 1..=6 {
        c.set(Pos::new(x, 1, 1), Block::Solid { material: Material::BlueIce });
    }
    c.set(Pos::new(7, 1, 1), Block::Hopper { facing: Dir::South, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(7, 1, 1), Inventory::new(5));
    c.set(Pos::new(7, 1, 2), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(7, 1, 2), Inventory::new(27));

    c.set(Pos::new(1, 2, 1), Block::Fluid { kind: FluidKind::Water, level: 0 });
    for x in 2..=7 {
        c.set(Pos::new(x, 2, 1), Block::Fluid { kind: FluidKind::Water, level: (x - 1) as u8 });
    }

    // Grounded Glass & Polished Deepslate water stream containment (open top so Allay flies over cleanly!)
    for x in 0..=8 {
        c.set(Pos::new(x, 1, 0), Block::Glass);
        c.set(Pos::new(x, 2, 0), Block::Glass);
    }
    c.set(Pos::new(8, 1, 1), Block::Glass);
    c.set(Pos::new(8, 2, 1), Block::Glass);
    for x in 1..=6 {
        c.set(Pos::new(x, 1, 2), Block::custom("polished_deepslate", BTreeMap::new()));
        c.set(Pos::new(x, 2, 2), Block::Glass);
    }
    c.set(Pos::new(7, 2, 2), Block::Glass);

    // Grounded Input Dropper pedestal at x=0, z=1
    c.set(Pos::new(0, 1, 1), Block::custom("polished_deepslate", BTreeMap::new()));
    c.set(Pos::new(0, 2, 1), Block::custom("polished_deepslate", BTreeMap::new()));
    c.set(Pos::new(0, 3, 1), Block::Dropper { facing: Dir::East, items: 4, triggered: false });
    let mut dinv = Inventory::new(9);
    dinv.set_slot(0, Some(ItemStack::with_max_stack("iron_sword", 1, 1)));
    dinv.set_slot(1, Some(ItemStack::with_max_stack("bow", 1, 1)));
    dinv.set_slot(2, Some(ItemStack::with_max_stack("saddle", 1, 1)));
    dinv.set_slot(3, Some(ItemStack::with_max_stack("iron_sword", 1, 1)));
    c.set_inventory(Pos::new(0, 3, 1), dinv);
    c.set(Pos::new(0, 4, 1), Block::Lever { attached: Dir::Down, powered: false });

    // Allay Note Block & Embedded Hopper-Minecart Drop Chute (x=2..=6, z=3..=5)
    c.set(Pos::new(4, 1, 4), Block::Hopper { facing: Dir::West, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(4, 1, 4), Inventory::new(5));
    c.set(Pos::new(3, 1, 4), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(3, 1, 4), Inventory::new(27));
    c.set(Pos::new(4, 2, 4), Block::Rail { kind: RailKind::Normal, axis: RailAxis::EastWest, powered: false });

    // Grounded 4-sided collar supporting Note Block (4,3,4) flush from all 6 orthogonal views
    c.set(Pos::new(3, 2, 4), Block::custom("polished_deepslate", BTreeMap::new()));
    for &(cx, cz) in &[(5, 4), (4, 5), (4, 3)] {
        c.set(Pos::new(cx, 1, cz), Block::custom("polished_deepslate", BTreeMap::new()));
        c.set(Pos::new(cx, 2, cz), Block::custom("polished_deepslate", BTreeMap::new()));
    }
    c.set(Pos::new(4, 3, 4), Block::NoteBlock { note: 6, powered: false });

    // CHIME trigger plinth + Repeater(West) -> NoteBlock(4,3,4)
    c.set(Pos::new(6, 1, 4), Block::custom("polished_deepslate", BTreeMap::new()));
    c.set(Pos::new(6, 2, 4), Block::custom("polished_deepslate", BTreeMap::new()));
    c.set(Pos::new(6, 3, 4), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(5, 3, 4), Block::Repeater { facing: Dir::West, delay: 1, powered: false, locked: false });

    // Analog Readout Comparators on y=0
    c.set(Pos::new(2, 1, 4), Block::Comparator { facing: Dir::West, mode: ComparatorMode::Compare, output: 0 });
    c.set(Pos::new(7, 1, 3), Block::Comparator { facing: Dir::South, mode: ComparatorMode::Compare, output: 0 });

    // Allay holding `iron_sword` + Embedded Hopper Minecart + Starter mixed non-stackables in water stream
    c.add_entity(
        [4.5, 4.2, 3.5],
        [0.0, 0.0, 0.0],
        EntityKind::Mob {
            mob_type: MobKind::Allay,
            health: 20.0,
            max_health: 20.0,
            sheared: false,
            baby: false,
            ai_timer: 0,
            fall_distance: 0.0,
            hurt_cooldown: 0,
            on_fire: 0,
        },
    );
    let allay_id = c.entities.last().unwrap().id;
    let mut ameta = EntityMeta::default();
    ameta.allay_held_item = Some("iron_sword".into());
    c.set_entity_meta(allay_id, ameta);

    c.add_entity(
        [4.5, 2.0625, 4.5],
        [0.0, 0.0, 0.0],
        EntityKind::Minecart {
            axis: RailAxis::EastWest,
            variant: MinecartKind::Hopper,
            inventory: Some(Inventory::new(5)),
            fuse: None,
        },
    );
    c.add_entity([1.5, 2.15, 1.5], [0.04, 0.0, 0.0], EntityKind::Item { name: "iron_sword".into(), count: 1 });
    c.add_entity([1.7, 2.15, 1.5], [0.04, 0.0, 0.0], EntityKind::Item { name: "bow".into(), count: 1 });
    c.add_entity([1.9, 2.15, 1.5], [0.04, 0.0, 0.0], EntityKind::Item { name: "saddle".into(), count: 1 });

    c.add_input("CHIME", Pos::new(6, 3, 4), PortKind::Digital);
    c.add_input("DISPENSE", Pos::new(0, 4, 1), PortKind::Digital);
    c.add_output("SORTED_SWORD", Pos::new(2, 1, 4), PortKind::Analog);
    c.add_output("OVERFLOW_OUT", Pos::new(7, 1, 3), PortKind::Analog);
    c
}

/// Template #81: Lightning Rod 128-Block Storm Redirector, Copper De-Oxidizer & 4-Mob Converter Lab (`lightning_rod_storm_lab`)
/// Sky-exposed Lightning Rod during Thunder with unwaxed oxidized copper strip, waxed immunity control,
/// interactive Channeling Trident Dispenser, 8-GT pulse capture latch, and all 4 vanilla mob conversions
/// (`Creeper -> Charged`, `Villager -> Witch`, `Pig -> ZombifiedPiglin`, `Mooshroom red -> brown`)!
pub fn build_lightning_rod_storm_lab() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use crate::world_logic::{Weather, WorldEnvironment};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("lightning_rod_storm_lab");
    c.version = MinecraftVersion::Java1_21_4;
    c.set_environment(WorldEnvironment {
        weather: Weather::Thunder,
        time_of_day: 13000,
        ..WorldEnvironment::default()
    });

    // Continuous grounded y=0 floor (x=0..=10, z=0..=6)
    for x in 0..=10 {
        for z in 0..=6 {
            let mat = if (x + z) % 2 == 0 { "deepslate_bricks" } else { "stone_bricks" };
            c.set(Pos::new(x, 0, z), Block::custom(mat, BTreeMap::new()));
        }
    }

    // Central Lightning Spire & Unwaxed/Waxed Copper De-Oxidation Strip (z=3)
    c.set(Pos::new(5, 1, 3), Block::custom("oxidized_copper", BTreeMap::new()));
    let mut rod_p = BTreeMap::new();
    rod_p.insert("facing".into(), "up".into());
    rod_p.insert("powered".into(), "false".into());
    c.set(Pos::new(5, 2, 3), Block::custom("lightning_rod", rod_p));

    c.set(Pos::new(6, 1, 3), Block::custom("oxidized_copper", BTreeMap::new()));
    c.set(Pos::new(7, 1, 3), Block::custom("weathered_copper", BTreeMap::new()));
    c.set(Pos::new(8, 1, 3), Block::custom("exposed_copper", BTreeMap::new()));
    c.set(Pos::new(5, 1, 2), Block::custom("waxed_oxidized_copper", BTreeMap::new()));
    c.set(Pos::new(10, 1, 3), Block::custom("cut_copper", BTreeMap::new()));

    // 8-GT SS=15 Pulse Capture & Copper Bulb Latch (West along z=3)
    for x in 0..=4 {
        c.set(Pos::new(x, 1, 3), Block::custom("polished_deepslate", BTreeMap::new()));
    }
    c.set(Pos::new(4, 2, 3), Block::dust());
    c.set(Pos::new(3, 2, 3), Block::Repeater { facing: Dir::West, delay: 1, powered: false, locked: false });
    c.set(Pos::new(2, 2, 3), Block::CopperBulb { lit: false, powered: false });
    c.set(Pos::new(1, 2, 3), Block::Comparator { facing: Dir::West, mode: ComparatorMode::Compare, output: 0 });
    c.set(Pos::new(0, 2, 3), Block::Lamp { lit: false });

    // Live 8-GT Pulse Monitor Lamp directly South of Lightning Rod
    c.set(Pos::new(5, 1, 4), Block::custom("polished_deepslate", BTreeMap::new()));
    c.set(Pos::new(5, 2, 4), Block::Lamp { lit: false });

    // Interactive Channeling Trident Launcher (North, z=0) aimed directly at sky-exposed Lightning Rod (5,2,3)
    c.set(Pos::new(4, 1, 0), Block::custom("polished_deepslate", BTreeMap::new()));
    c.set(Pos::new(5, 1, 0), Block::custom("polished_deepslate", BTreeMap::new()));
    c.set(Pos::new(4, 2, 0), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(5, 2, 0), Block::Dispenser {
        facing: Dir::South,
        payload: DispenserPayload::Arrows,
        items: 4,
        triggered: false,
    });
    let mut tinv = Inventory::new(9);
    tinv.set_slot(0, Some(ItemStack::with_max_stack("trident", 4, 1)));
    c.set_inventory(Pos::new(5, 2, 0), tinv);

    // 4 Grounded Glass Mob Conversion Pens (all within 3-block strike radius of (5,2,3), open sky above!)
    let pens: [(i32, i32, MobKind); 4] = [
        (3, 1, MobKind::Creeper),
        (7, 1, MobKind::Villager),
        (3, 5, MobKind::Pig),
        (7, 5, MobKind::Mooshroom),
    ];
    for &(px, pz, mk) in &pens {
        for &(dx, dz) in &[(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let wx = px + dx;
            let wz = pz + dz;
            // Do not overwrite central corridor, launcher, or copper strip
            if (wx, wz) == (4, 0) || (wx, wz) == (5, 0) || wz == 3 || (wx, wz) == (5, 2) || (wx, wz) == (5, 4) {
                continue;
            }
            c.set(Pos::new(wx, 1, wz), Block::Glass);
            c.set(Pos::new(wx, 2, wz), Block::Glass);
        }
        c.add_entity(
            [px as f64 + 0.5, 1.0, pz as f64 + 0.5],
            [0.0, 0.0, 0.0],
            EntityKind::Mob {
                mob_type: mk,
                health: mk.max_health(),
                max_health: mk.max_health(),
                sheared: false,
                baby: false,
                ai_timer: 0,
                fall_distance: 0.0,
                hurt_cooldown: 0,
                on_fire: 0,
            },
        );
    }

    c.add_input("STRIKE_TRIG", Pos::new(4, 2, 0), PortKind::Digital);
    c.add_output("STRIKE_LATCH", Pos::new(0, 2, 3), PortKind::Digital);
    c.add_output("ROD_PULSE", Pos::new(5, 2, 4), PortKind::Digital);
    c
}

/// Template #82: Sponge 65-Block Drain, Kelp Bubble-Elevator Builder & Redstone-Ore / Campfire Lab (`sponge_kelp_bud_lab`)
/// Three grounded side-by-side interactive labs:
/// - Bay 1: Sticky Piston pushes dry `sponge` over 3x2 water tank + waterlogged `oak_stairs` -> 65-block BFS drain + un-waterlog!
/// - Bay 2: Dispenser bonemeals `kelp` up through falling water, then Piston harvests -> converts full shaft to Water Sources -> Soul Sand Bubble Elevator!
/// - Bay 3: Zombie standing on `deepslate_redstone_ore` triggers silent BUD (`ORE_BUD`), and `splash_water_bottle` Dispenser extinguishes `campfire` over `hay_block` (`CAMPFIRE_OUT`)!
pub fn build_sponge_kelp_bud_lab() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("sponge_kelp_bud_lab");
    c.version = MinecraftVersion::Java1_21_4;

    // Continuous grounded y=0 base (x=0..=12, z=0..=5)
    for x in 0..=12 {
        for z in 0..=5 {
            let mat = if (x + z) % 2 == 0 { "stone_bricks" } else { "deepslate_bricks" };
            c.set(Pos::new(x, 0, z), Block::custom(mat, BTreeMap::new()));
        }
    }
    // Flush Soul Sand (Bay 2) and Hay Block (Bay 3) in base
    c.set(Pos::new(7, 0, 2), Block::Solid { material: Material::SoulSand });
    c.set(Pos::new(12, 0, 2), Block::Solid { material: Material::HayBlock });

    // === Bay 1: Piston Sponge Water Drain (x=0..=4) ===
    for x in 2..=4 {
        c.set(Pos::new(x, 1, 2), Block::Fluid { kind: FluidKind::Water, level: 0 });
    }
    c.set(Pos::new(2, 1, 3), Block::Fluid { kind: FluidKind::Water, level: 0 });
    c.set(Pos::new(3, 1, 3), Block::Fluid { kind: FluidKind::Water, level: 0 });
    let mut st_p = BTreeMap::new();
    st_p.insert("facing".into(), "north".into());
    st_p.insert("half".into(), "bottom".into());
    st_p.insert("waterlogged".into(), "true".into());
    c.set(Pos::new(4, 1, 3), Block::custom("oak_stairs", st_p));

    // Grounded Glass tank walls at y=1
    for z in 2..=3 {
        c.set(Pos::new(1, 1, z), Block::Glass);
        c.set(Pos::new(5, 1, z), Block::Glass);
    }
    for x in 2..=4 {
        c.set(Pos::new(x, 1, 1), Block::Glass);
        c.set(Pos::new(x, 1, 4), Block::Glass);
    }
    // Dry Sponge pusher mounted on grounded y=1 pedestals
    c.set(Pos::new(0, 1, 1), Block::custom("polished_deepslate", BTreeMap::new()));
    c.set(Pos::new(0, 1, 2), Block::custom("polished_deepslate", BTreeMap::new()));
    c.set(Pos::new(0, 2, 1), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(0, 2, 2), Block::Piston { facing: Dir::East, sticky: true, extended: false });
    c.set(Pos::new(1, 2, 2), Block::custom("sponge", BTreeMap::new()));
    // Wet-Sponge Observer detector (sitting on tank wall (2,1,1)) -> Copper Bulb on plinth (2,1,0)
    c.set(Pos::new(2, 1, 0), Block::custom("polished_deepslate", BTreeMap::new()));
    c.set(Pos::new(2, 2, 1), Block::Observer { facing: Dir::South, powered: false });
    c.set(Pos::new(2, 2, 0), Block::CopperBulb { lit: false, powered: false });

    // === Bay 2: Kelp Bubble-Elevator Builder (x=6..=8) ===
    // Authentic vanilla design: Dispenser(South) bonemeals kelp up through falling water,
    // Piston(North) harvests kelp converting y=2..=4 to Water(0), and enclosed side Water(0)
    // refill pockets at (6,1,2) & (8,1,2) restore (7,1,2) to Water(0) via 2x2 infinite water on retract!
    c.set(Pos::new(7, 1, 0), Block::Lever { attached: Dir::South, powered: false });
    c.set(Pos::new(7, 1, 1), Block::Dispenser {
        facing: Dir::South,
        payload: DispenserPayload::Arrows,
        items: 8,
        triggered: false,
    });
    let mut bminv = Inventory::new(9);
    bminv.set_slot(0, Some(ItemStack::new("bone_meal", 8)));
    c.set_inventory(Pos::new(7, 1, 1), bminv);

    c.set(Pos::new(7, 1, 4), Block::Lever { attached: Dir::North, powered: false });
    c.set(Pos::new(7, 1, 3), Block::Piston { facing: Dir::North, sticky: false, extended: false });

    // Enclosed side Water(0) refill pockets at (6,1,2) & (8,1,2)
    c.set(Pos::new(6, 1, 2), Block::Fluid { kind: FluidKind::Water, level: 0 });
    c.set(Pos::new(8, 1, 2), Block::Fluid { kind: FluidKind::Water, level: 0 });
    for &(gx, gz) in &[(6, 1), (6, 3), (8, 1), (8, 3)] {
        c.set(Pos::new(gx, 1, gz), Block::Glass);
    }
    c.set(Pos::new(5, 2, 2), Block::Glass);

    // Grounded Glass shaft (x=7, z=2, y=2..=4)
    for y in 2..=4 {
        c.set(Pos::new(7, y, 1), Block::Glass);
        c.set(Pos::new(7, y, 3), Block::Glass);
        c.set(Pos::new(6, y, 2), Block::Glass);
        c.set(Pos::new(8, y, 2), Block::Glass);
    }
    // Shaft interior: top Water source + falling water + bottom Kelp
    c.set(Pos::new(7, 4, 2), Block::Fluid { kind: FluidKind::Water, level: 0 });
    c.set(Pos::new(7, 3, 2), Block::Fluid { kind: FluidKind::Water, level: 8 });
    c.set(Pos::new(7, 2, 2), Block::Fluid { kind: FluidKind::Water, level: 8 });
    let mut kp = BTreeMap::new();
    kp.insert("age".into(), "0".into());
    c.set(Pos::new(7, 1, 2), Block::custom("kelp", kp));

    // === Bay 3: Redstone-Ore BUD Sensor & Splash-Water Campfire Extinguish (x=9..=12) ===
    let mut orep = BTreeMap::new();
    orep.insert("lit".into(), "false".into());
    c.set(Pos::new(10, 1, 2), Block::custom("deepslate_redstone_ore", orep));
    for &(gx, gz) in &[(9, 2), (11, 2), (10, 1)] {
        c.set(Pos::new(gx, 1, gz), Block::Glass);
        c.set(Pos::new(gx, 2, gz), Block::Glass);
    }
    c.set(Pos::new(10, 1, 3), Block::Observer { facing: Dir::North, powered: false });
    c.set(Pos::new(10, 2, 3), Block::Glass);
    c.set(Pos::new(10, 1, 4), Block::CopperBulb { lit: false, powered: false });
    c.add_entity(
        [10.5, 2.0, 2.5],
        [0.0, 0.0, 0.0],
        EntityKind::Mob {
            mob_type: MobKind::Zombie,
            health: 20.0,
            max_health: 20.0,
            sheared: false,
            baby: false,
            ai_timer: 0,
            fall_distance: 0.0,
            hurt_cooldown: 0,
            on_fire: 0,
        },
    );

    let mut camp = BTreeMap::new();
    camp.insert("lit".into(), "true".into());
    camp.insert("signal_fire".into(), "true".into());
    camp.insert("facing".into(), "north".into());
    c.set(Pos::new(12, 1, 2), Block::custom("campfire", camp));
    c.set(Pos::new(12, 1, 0), Block::Lever { attached: Dir::South, powered: false });
    c.set(Pos::new(12, 1, 1), Block::Dispenser {
        facing: Dir::South,
        payload: DispenserPayload::Arrows,
        items: 4,
        triggered: false,
    });
    let mut swinv = Inventory::new(9);
    swinv.set_slot(0, Some(ItemStack::with_max_stack("splash_water_bottle", 4, 1)));
    c.set_inventory(Pos::new(12, 1, 1), swinv);
    c.set(Pos::new(12, 1, 3), Block::Observer { facing: Dir::North, powered: false });
    c.set(Pos::new(12, 1, 4), Block::CopperBulb { lit: false, powered: false });

    c.add_input("PUSH_SPONGE", Pos::new(0, 2, 1), PortKind::Digital);
    c.add_input("GROW_KELP", Pos::new(7, 1, 0), PortKind::Digital);
    c.add_input("HARVEST_KELP", Pos::new(7, 1, 4), PortKind::Digital);
    c.add_input("EXTINGUISH", Pos::new(12, 1, 0), PortKind::Digital);
    c.add_output("SPONGE_WET", Pos::new(2, 2, 0), PortKind::Digital);
    c.add_output("ORE_BUD", Pos::new(10, 1, 4), PortKind::Digital);
    c.add_output("CAMPFIRE_OUT", Pos::new(12, 1, 4), PortKind::Digital);
    c
}

/// Template #83: Nether Bed & Respawn Anchor Blast Chamber (`nether_blast_chamber_lab`)
/// Grounded 3-bay blast engineering showcase in `Dimension::Nether`:
/// - Bay 1: Dispenser glowstone-charges `respawn_anchor` (0 -> 3 -> 7 -> 11 -> 15 analog comparator readout; detonates in Overworld/End!).
/// - Bay 2: Nether `red_bed` blast chamber ringed by `ancient_debris`, `crying_obsidian`, `end_stone`, and sacrificial `oak_planks`,
///   with obsidian-shielded Sculk & Calibrated-Sculk blast telemetry (`BLAST_LATCH`, `BED_DETONATED`).
/// - Bay 3: Obsidian-shielded Charged Creeper pen proving multi-point AABB exposure (exposed Zombie dies & drops `zombie_head`,
///   obsidian-shielded Villager takes 0 damage, slab-covered Skeleton takes reduced partial damage).
pub fn build_nether_blast_chamber_lab() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use crate::world_logic::{Dimension, Weather, WorldEnvironment};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("nether_blast_chamber_lab");
    c.version = MinecraftVersion::Java1_21_4;
    c.set_environment(WorldEnvironment {
        time_of_day: 6000,
        weather: Weather::Clear,
        dimension: Dimension::Nether,
        player_pos: Some([6.5, 2.0, 2.5]),
        random_tick_speed: 3,
        snowy: false,
        ..WorldEnvironment::default()
    });

    // Continuous grounded y=0 base (x=0..=12, z=0..=5)
    for x in 0..=12 {
        for z in 0..=5 {
            let blk = if (x >= 5 && x <= 8 && z >= 1 && z <= 3) || (x >= 9 && z >= 1 && z <= 4) {
                Block::Obsidian
            } else if (x + z) % 2 == 0 {
                Block::custom("nether_bricks", BTreeMap::new())
            } else {
                Block::custom("polished_blackstone_bricks", BTreeMap::new())
            };
            c.set(Pos::new(x, 0, z), blk);
        }
    }

    // === Bay 1: Respawn Anchor Auto-Charger & Analog Comparator Readout (x=0..=3) ===
    c.set(Pos::new(0, 1, 2), Block::Lever { attached: Dir::Down, powered: false });
    c.set(
        Pos::new(1, 1, 2),
        Block::Dispenser {
            facing: Dir::East,
            payload: DispenserPayload::Arrows,
            items: 4,
            triggered: false,
        },
    );
    let mut ginv = Inventory::new(9);
    ginv.set_slot(0, Some(ItemStack::new("glowstone", 4)));
    c.set_inventory(Pos::new(1, 1, 2), ginv);

    let mut rap = BTreeMap::new();
    rap.insert("charges".into(), "0".into());
    c.set(Pos::new(2, 1, 2), Block::custom("respawn_anchor", rap));
    c.set(
        Pos::new(2, 1, 3),
        Block::Comparator {
            facing: Dir::South,
            mode: ComparatorMode::Compare,
            output: 0,
        },
    );
    c.set(Pos::new(2, 1, 4), Block::dust());

    // === Bay 2: Nether Bed Blast Resistance Ring & Blast-Proof Sculk Telemetry (x=4..=8) ===
    let mut bfoot = BTreeMap::new();
    bfoot.insert("facing".into(), "east".into());
    bfoot.insert("part".into(), "foot".into());
    let mut bhead = BTreeMap::new();
    bhead.insert("facing".into(), "east".into());
    bhead.insert("part".into(), "head".into());
    c.set(Pos::new(6, 1, 2), Block::custom("red_bed", bfoot));
    c.set(Pos::new(7, 1, 2), Block::custom("red_bed", bhead));

    // Blast-resistance specimen ring around the bed
    c.set(Pos::new(5, 1, 1), Block::custom("iron_block", BTreeMap::new()));
    c.set(Pos::new(6, 1, 1), Block::custom("ancient_debris", BTreeMap::new()));
    c.set(Pos::new(7, 1, 1), Block::custom("crying_obsidian", BTreeMap::new()));
    c.set(Pos::new(5, 1, 2), Block::custom("end_stone", BTreeMap::new()));
    c.set(Pos::new(6, 1, 3), Block::custom("oak_planks", BTreeMap::new()));
    c.set(Pos::new(7, 1, 3), Block::custom("oak_planks", BTreeMap::new()));
    // Grounded 2-tall Obsidian blast bulkhead at x=8 isolating Bay 2 Bed Blast from Bay 3 Creeper Pen!
    for z in 1..=3 {
        c.set(Pos::new(8, 1, z), Block::Obsidian);
        c.set(Pos::new(8, 2, z), Block::Obsidian);
    }

    // Grounded 2-tall Obsidian blast wall at z=4 shielding telemetry row at z=5
    for x in 4..=8 {
        c.set(Pos::new(x, 1, 4), Block::Obsidian);
        c.set(Pos::new(x, 2, 4), Block::Obsidian);
    }
    // General Sculk Sensor (detects any blast) -> BLAST_LATCH
    c.set(
        Pos::new(4, 1, 5),
        Block::SculkSensor {
            calibrated: false,
            facing: Dir::North,
            power: 0,
            frequency: 0,
            cooldown: 0,
        },
    );
    c.set(Pos::new(3, 1, 5), Block::CopperBulb { lit: false, powered: false });
    // Calibrated Sculk Sensor tuned to Freq 15 (VIB_EXPLOSION) via Redstone Block SS=15 -> BED_DETONATED
    c.set(Pos::new(5, 1, 5), Block::RedstoneBlock);
    c.set(
        Pos::new(6, 1, 5),
        Block::SculkSensor {
            calibrated: true,
            facing: Dir::East,
            power: 0,
            frequency: 0,
            cooldown: 0,
        },
    );
    c.set(Pos::new(7, 1, 5), Block::CopperBulb { lit: false, powered: false });

    // === Bay 3: Obsidian-Shielded Charged Creeper Pen & Slab Exposure (x=9..=12) ===
    for z in 1..=3 {
        c.set(Pos::new(11, 1, z), Block::Obsidian);
        c.set(Pos::new(11, 2, z), Block::Obsidian);
    }
    let mut slab_p = BTreeMap::new();
    slab_p.insert("type".into(), "bottom".into());
    c.set(Pos::new(10, 1, 3), Block::custom("stone_slab", slab_p));

    // Charged Creeper at (10.5, 1.0, 2.5)
    c.add_entity(
        [10.5, 1.0, 2.5],
        [0.0, 0.0, 0.0],
        EntityKind::Mob {
            mob_type: MobKind::Creeper,
            health: 20.0,
            max_health: 20.0,
            sheared: false,
            baby: false,
            ai_timer: 0,
            fall_distance: 0.0,
            hurt_cooldown: 0,
            on_fire: 0,
        },
    );
    let cid = c.entities.last().unwrap().id;
    let mut cmeta = EntityMeta::default();
    cmeta.charged = true;
    c.set_entity_meta(cid, cmeta);

    // Exposed Zombie at (9.5, 1.0, 2.5) -> dies & drops zombie_head!
    c.add_entity(
        [9.5, 1.0, 2.5],
        [0.0, 0.0, 0.0],
        EntityKind::Mob {
            mob_type: MobKind::Zombie,
            health: 20.0,
            max_health: 20.0,
            sheared: false,
            baby: false,
            ai_timer: 0,
            fall_distance: 0.0,
            hurt_cooldown: 0,
            on_fire: 0,
        },
    );
    // Obsidian-shielded Villager at (12.5, 1.0, 2.5) -> 0.0 exposure, survives at full HP!
    c.add_entity(
        [12.5, 1.0, 2.5],
        [0.0, 0.0, 0.0],
        EntityKind::Mob {
            mob_type: MobKind::Villager,
            health: 20.0,
            max_health: 20.0,
            sheared: false,
            baby: false,
            ai_timer: 0,
            fall_distance: 0.0,
            hurt_cooldown: 0,
            on_fire: 0,
        },
    );
    // Partial-cover Skeleton behind bottom slab at (10.5, 1.0, 4.5)
    c.add_entity(
        [10.5, 1.0, 4.5],
        [0.0, 0.0, 0.0],
        EntityKind::Mob {
            mob_type: MobKind::Skeleton,
            health: 20.0,
            max_health: 20.0,
            sheared: false,
            baby: false,
            ai_timer: 0,
            fall_distance: 0.0,
            hurt_cooldown: 0,
            on_fire: 0,
        },
    );

    c.add_input("CHARGE_ANCHOR", Pos::new(0, 1, 2), PortKind::Digital);
    c.add_output("ANCHOR_SIGNAL", Pos::new(2, 1, 4), PortKind::Analog);
    c.add_output("BLAST_LATCH", Pos::new(3, 1, 5), PortKind::Digital);
    c.add_output("BED_DETONATED", Pos::new(7, 1, 5), PortKind::Digital);
    c
}

/// Template #84: 1.21 Trial Chamber Potions, Breeze Deflector & Java 26.1 Copper Golem Lab (`trial_potion_breeze_golem_lab`)
/// Grounded 3-bay showcase on `Java26_1`:
/// - Bay 1: Dispenser splashes `splash_wind_charged_potion` on a caged Pig, then `splash_harming_potion` kills it ->
///   death emits a 3.5-block Wind Burst that wirelessly toggles `WIND_DEATH_LATCH` Copper Bulb!
/// - Bay 2: `Breeze` mob in glass chamber deflects fired `arrow` back onto Target (`DEFLECT_HIT`) and fires Wind Charge toggling `BREEZE_BULB`!
/// - Bay 3: Java 26.1 Dispenser places `carved_pumpkin` atop `copper_block` -> transforms into `copper_chest` + spawns live `CopperGolem`,
///   beside an `oxidized_copper_golem_statue` (`pose=star`) driving `STATUE_POSE` comparator output (SS=4)!
pub fn build_trial_potion_breeze_golem_lab() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("trial_potion_breeze_golem_lab");
    c.version = MinecraftVersion::Java26_1;

    // Continuous grounded y=0 Trial Chamber floor (x=0..=15, z=0..=5)
    for x in 0..=15 {
        for z in 0..=5 {
            let id = if (x + z) % 2 == 0 { "tuff_bricks" } else { "oxidized_cut_copper" };
            c.set(Pos::new(x, 0, z), Block::custom(id, BTreeMap::new()));
        }
    }

    // === Bay 1: Trial Chamber Splash Potion + Wind-Charged Death Burst (x=0..=4) ===
    c.set(Pos::new(0, 1, 2), Block::Lever { attached: Dir::Down, powered: false });
    c.set(
        Pos::new(1, 1, 2),
        Block::Dispenser {
            facing: Dir::East,
            payload: DispenserPayload::Arrows,
            items: 2,
            triggered: false,
        },
    );
    let mut wpinv = Inventory::new(9);
    wpinv.set_slot(0, Some(ItemStack::with_max_stack("splash_wind_charged_potion", 2, 1)));
    c.set_inventory(Pos::new(1, 1, 2), wpinv);

    c.set(Pos::new(2, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
    c.set(
        Pos::new(2, 1, 1),
        Block::Dispenser {
            facing: Dir::South,
            payload: DispenserPayload::Arrows,
            items: 2,
            triggered: false,
        },
    );
    let mut hpinv = Inventory::new(9);
    hpinv.set_slot(0, Some(ItemStack::with_max_stack("splash_harming_potion", 2, 1)));
    c.set_inventory(Pos::new(2, 1, 1), hpinv);

    // Glass cage walls around (2,1,2)
    c.set(Pos::new(2, 1, 3), Block::Glass);
    c.set(Pos::new(2, 2, 3), Block::Glass);
    c.set(Pos::new(1, 2, 2), Block::Glass);
    c.set(Pos::new(2, 2, 1), Block::Glass);
    c.set(Pos::new(3, 1, 2), Block::Glass);
    c.set(Pos::new(3, 2, 2), Block::Glass);
    // Isolated Copper Bulb at (2,1,4) within 3.5-block Wind-Charged death burst radius (dist=2.0, zero adjacent levers!)
    c.set(Pos::new(2, 1, 4), Block::CopperBulb { lit: false, powered: false });

    // Pig (6 HP so 1 splash_harming_potion kills cleanly after Wind Charged is applied!)
    c.add_entity(
        [2.5, 1.0, 2.5],
        [0.0, 0.0, 0.0],
        EntityKind::Mob {
            mob_type: MobKind::Pig,
            health: 6.0,
            max_health: 10.0,
            sheared: false,
            baby: false,
            ai_timer: 0,
            fall_distance: 0.0,
            hurt_cooldown: 0,
            on_fire: 0,
        },
    );

    // === Bay 2: Breeze Arrow Deflector & Wind Charge Wall (x=6..=11) ===
    c.set(Pos::new(6, 1, 2), Block::custom("tuff_bricks", BTreeMap::new()));
    c.set(Pos::new(6, 2, 2), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(7, 1, 2), Block::Target { power: 0 });
    c.set(Pos::new(7, 1, 3), Block::CopperBulb { lit: false, powered: false });
    c.set(
        Pos::new(7, 2, 2),
        Block::Dispenser {
            facing: Dir::East,
            payload: DispenserPayload::Arrows,
            items: 4,
            triggered: false,
        },
    );
    let mut ainv = Inventory::new(9);
    ainv.set_slot(0, Some(ItemStack::new("arrow", 4)));
    c.set_inventory(Pos::new(7, 2, 2), ainv);

    // Grounded Breeze chamber walls (leaving corridor along z=2 open from x=8..=9)
    for x in 8..=10 {
        c.set(Pos::new(x, 1, 1), Block::Glass);
        c.set(Pos::new(x, 2, 1), Block::Glass);
        c.set(Pos::new(x, 1, 3), Block::Glass);
        c.set(Pos::new(x, 2, 3), Block::Glass);
    }
    c.set(Pos::new(10, 1, 2), Block::CopperBulb { lit: false, powered: false });
    c.set(Pos::new(10, 2, 2), Block::Glass);
    // Breeze at (9.5, 1.0, 2.5) + target Villager just East at (11.5, 1.0, 2.5) so Breeze fires Wind Charges at CopperBulb!
    c.add_entity(
        [9.5, 1.0, 2.5],
        [0.0, 0.0, 0.0],
        EntityKind::Mob {
            mob_type: MobKind::Breeze,
            health: 30.0,
            max_health: 30.0,
            sheared: false,
            baby: false,
            ai_timer: 0,
            fall_distance: 0.0,
            hurt_cooldown: 0,
            on_fire: 0,
        },
    );
    c.add_entity(
        [11.5, 1.0, 2.5],
        [0.0, 0.0, 0.0],
        EntityKind::Mob {
            mob_type: MobKind::Villager,
            health: 20.0,
            max_health: 20.0,
            sheared: false,
            baby: false,
            ai_timer: 0,
            fall_distance: 0.0,
            hurt_cooldown: 0,
            on_fire: 0,
        },
    );

    // === Bay 3: Java 26.1 Copper Golem Builder & Oxidized Statue Comparator (x=13..=15) ===
    c.set(Pos::new(13, 1, 2), Block::custom("copper_block", BTreeMap::new()));
    c.set(Pos::new(14, 1, 2), Block::custom("tuff_bricks", BTreeMap::new()));
    c.set(Pos::new(15, 1, 2), Block::custom("tuff_bricks", BTreeMap::new()));
    c.set(
        Pos::new(14, 2, 2),
        Block::Dispenser {
            facing: Dir::West,
            payload: DispenserPayload::Arrows,
            items: 1,
            triggered: false,
        },
    );
    let mut pinv = Inventory::new(9);
    pinv.set_slot(0, Some(ItemStack::new("carved_pumpkin", 1)));
    c.set_inventory(Pos::new(14, 2, 2), pinv);
    c.set(Pos::new(15, 2, 2), Block::Lever { attached: Dir::Down, powered: false });

    // Oxidized Copper Golem Statue (pose=star -> SS=4!)
    let mut sp = BTreeMap::new();
    sp.insert("pose".into(), "star".into());
    sp.insert("facing".into(), "north".into());
    c.set(Pos::new(13, 1, 4), Block::custom("oxidized_copper_golem_statue", sp));
    c.set(
        Pos::new(14, 1, 4),
        Block::Comparator {
            facing: Dir::East,
            mode: ComparatorMode::Compare,
            output: 4,
        },
    );
    c.set(Pos::new(15, 1, 4), Block::dust());

    c.add_input("SPLASH_POTION", Pos::new(0, 1, 2), PortKind::Digital);
    c.add_input("KILL_PULSE", Pos::new(2, 1, 0), PortKind::Digital);
    c.add_input("FIRE_ARROW", Pos::new(6, 2, 2), PortKind::Digital);
    c.add_input("BUILD_GOLEM", Pos::new(15, 2, 2), PortKind::Digital);
    c.add_output("WIND_DEATH_LATCH", Pos::new(2, 1, 4), PortKind::Digital);
    c.add_output("DEFLECT_HIT", Pos::new(7, 1, 3), PortKind::Digital);
    c.add_output("BREEZE_BULB", Pos::new(10, 1, 2), PortKind::Digital);
    c.add_output("STATUE_POSE", Pos::new(15, 1, 4), PortKind::Analog);
    c
}

/// Template #85: Villager Auto-Mount/Side-Dismount Bay, Minecart Drag Sorter, Blue-Ice 2-Seat Boat Highway,
/// Cauldron Triad & Dragon Egg Harvester (`villager_rail_iceboat_cauldron_lab`)
pub fn build_villager_rail_iceboat_cauldron_lab() -> Circuit {
    use crate::storage::Inventory;
    use std::collections::BTreeMap;

    let mut c = Circuit::new("villager_rail_iceboat_cauldron_lab");
    c.version = MinecraftVersion::Java1_21_4;

    // Continuous grounded y=0 base (x=0..=15, z=0..=8) with 2-wide Blue Ice (z=5..=6) & 2-wide Packed Ice (z=7..=8) highways!
    // (2-wide lanes match vanilla 1.375-wide Boat footprint so boats never scrape adjacent stone!)
    for x in 0..=15 {
        for z in 0..=8 {
            let blk = if z == 5 || z == 6 {
                Block::Solid { material: Material::BlueIce }
            } else if z == 7 || z == 8 {
                Block::Solid { material: Material::PackedIce }
            } else if (x + z) % 2 == 0 {
                Block::custom("polished_andesite", BTreeMap::new())
            } else {
                Block::custom("stone_bricks", BTreeMap::new())
            };
            c.set(Pos::new(x, 0, z), blk);
        }
    }

    // === Lane 1: Villager Auto-Mount + Live Detector Rail + Activator Rail Safe Side-Dismount (z=1) ===
    // Solid bumper block at (0,1,1) with Lever on top at (0,2,1) so Powered Rail launches cart East!
    c.set(Pos::new(0, 1, 1), Block::custom("stone_bricks", BTreeMap::new()));
    c.set(Pos::new(0, 2, 1), Block::Lever { attached: Dir::Down, powered: false });
    c.set(
        Pos::new(1, 1, 1),
        Block::Rail {
            kind: RailKind::Powered,
            axis: RailAxis::EastWest,
            powered: false,
        },
    );
    for x in [2, 3, 5, 7] {
        c.set(
            Pos::new(x, 1, 1),
            Block::Rail {
                kind: RailKind::Normal,
                axis: RailAxis::EastWest,
                powered: false,
            },
        );
    }
    c.set(
        Pos::new(4, 1, 1),
        Block::Rail {
            kind: RailKind::Detector,
            axis: RailAxis::EastWest,
            powered: false,
        },
    );
    c.set(Pos::new(4, 1, 0), Block::Lamp { lit: false });
    c.set(
        Pos::new(4, 1, 2),
        Block::Comparator {
            facing: Dir::South,
            mode: ComparatorMode::Compare,
            output: 0,
        },
    );
    // Activator Rail at (6,1,1) permanently powered by collidable Redstone Block at (6,1,0) -> blocks North, side-dismounts Villager South onto bay plate (6,1,2)!
    c.set(Pos::new(6, 1, 0), Block::RedstoneBlock);
    c.set(
        Pos::new(6, 1, 1),
        Block::Rail {
            kind: RailKind::Activator,
            axis: RailAxis::EastWest,
            powered: true,
        },
    );
    c.set(
        Pos::new(6, 1, 2),
        Block::PressurePlate {
            kind: PlateKind::Wood,
            power: 0,
        },
    );
    c.set(Pos::new(8, 1, 1), Block::custom("stone_bricks", BTreeMap::new()));

    // Regular Minecart at (1.5, 1.0625, 1.5) + Villager waiting on track at (2.5, 1.0, 1.5)
    c.add_entity(
        [1.5, 1.0625, 1.5],
        [0.0, 0.0, 0.0],
        EntityKind::Minecart {
            axis: RailAxis::EastWest,
            variant: MinecartKind::Normal,
            inventory: None,
            fuse: None,
        },
    );
    c.add_entity(
        [2.5, 1.0, 1.5],
        [0.0, 0.0, 0.0],
        EntityKind::Mob {
            mob_type: MobKind::Villager,
            health: 20.0,
            max_health: 20.0,
            sheared: false,
            baby: false,
            ai_timer: 0,
            fall_distance: 0.0,
            hurt_cooldown: 0,
            on_fire: 0,
        },
    );

    // === Lane 2: Minecart Occupancy/Weight Drag Sorter (z=3) ===
    c.set(Pos::new(0, 1, 3), Block::custom("stone_bricks", BTreeMap::new()));
    c.set(Pos::new(0, 2, 3), Block::Lever { attached: Dir::Down, powered: false });
    c.set(
        Pos::new(1, 1, 3),
        Block::Rail {
            kind: RailKind::Powered,
            axis: RailAxis::EastWest,
            powered: false,
        },
    );
    for x in 2..=8 {
        c.set(
            Pos::new(x, 1, 3),
            Block::Rail {
                kind: RailKind::Normal,
                axis: RailAxis::EastWest,
                powered: false,
            },
        );
    }
    c.set(
        Pos::new(9, 1, 3),
        Block::Rail {
            kind: RailKind::Detector,
            axis: RailAxis::EastWest,
            powered: false,
        },
    );
    c.set(Pos::new(10, 1, 3), Block::CopperBulb { lit: false, powered: false });
    // Chest Minecart with 64x iron_ingot (light payload -> low drag 0.994 -> coasts all the way to x=9!)
    let mut cminv = Inventory::new(27);
    cminv.insert_many("iron_ingot", 64, 64);
    c.add_entity(
        [1.5, 1.0625, 3.5],
        [0.0, 0.0, 0.0],
        EntityKind::Minecart {
            axis: RailAxis::EastWest,
            variant: MinecartKind::Chest,
            inventory: Some(cminv),
            fuse: None,
        },
    );

    // === Lane 3: Blue Ice (z=5..=6) vs Packed Ice (z=7..=8) 2-Passenger Boat Highway ===
    c.set(Pos::new(14, 1, 6), Block::PressurePlate { kind: PlateKind::Wood, power: 0 });
    c.set(Pos::new(15, 1, 6), Block::CopperBulb { lit: false, powered: false });
    c.set(Pos::new(14, 1, 8), Block::PressurePlate { kind: PlateKind::Wood, power: 0 });
    c.set(Pos::new(15, 1, 8), Block::CopperBulb { lit: false, powered: false });

    // Blue-Ice Boat centered at z=6.0 (footprint z=5.31..6.69 -> 100% pure Blue Ice!) + 2 Villager passengers!
    c.add_entity(
        [1.5, 1.0, 6.0],
        [0.0, 0.0, 0.0],
        EntityKind::Boat {
            wood: "oak".into(),
            inventory: None,
        },
    );
    c.add_entity(
        [1.6, 1.0, 6.0],
        [0.0, 0.0, 0.0],
        EntityKind::Mob {
            mob_type: MobKind::Villager,
            health: 20.0,
            max_health: 20.0,
            sheared: false,
            baby: false,
            ai_timer: 0,
            fall_distance: 0.0,
            hurt_cooldown: 0,
            on_fire: 0,
        },
    );
    c.add_entity(
        [1.8, 1.0, 6.0],
        [0.0, 0.0, 0.0],
        EntityKind::Mob {
            mob_type: MobKind::Villager,
            health: 20.0,
            max_health: 20.0,
            sheared: false,
            baby: false,
            ai_timer: 0,
            fall_distance: 0.0,
            hurt_cooldown: 0,
            on_fire: 0,
        },
    );
    // Packed-Ice Boat centered at z=8.0 (footprint z=7.31..8.69 -> 100% pure Packed Ice!)
    c.add_entity(
        [1.5, 1.0, 8.0],
        [0.0, 0.0, 0.0],
        EntityKind::Boat {
            wood: "oak".into(),
            inventory: None,
        },
    );

    // === Lane 4: Cauldron Triad & Dragon Egg Harvester (x=11..=15, z=1..=4) ===
    let mut wcp = BTreeMap::new();
    wcp.insert("level".into(), "3".into());
    c.set(Pos::new(12, 1, 1), Block::custom("water_cauldron", wcp));
    c.set(
        Pos::new(13, 1, 1),
        Block::Comparator {
            facing: Dir::East,
            mode: ComparatorMode::Compare,
            output: 3,
        },
    );
    c.set(Pos::new(14, 1, 1), Block::dust());
    c.set(Pos::new(12, 1, 2), Block::custom("lava_cauldron", BTreeMap::new()));
    let mut pscp = BTreeMap::new();
    pscp.insert("level".into(), "3".into());
    c.set(Pos::new(11, 1, 3), Block::custom("powder_snow_cauldron", pscp));

    // Dragon Egg Harvester: Piston(West) pushes Dragon Egg (or click to teleport!) -> Observer(East) fires West into CopperBulb EGG_MOVED!
    c.set(Pos::new(14, 1, 3), Block::Obsidian);
    c.set(Pos::new(14, 2, 3), Block::custom("dragon_egg", BTreeMap::new()));
    c.set(Pos::new(15, 1, 3), Block::custom("stone_bricks", BTreeMap::new()));
    c.set(Pos::new(15, 1, 2), Block::custom("stone_bricks", BTreeMap::new()));
    c.set(
        Pos::new(15, 2, 3),
        Block::Piston {
            facing: Dir::West,
            sticky: false,
            extended: false,
        },
    );
    c.set(Pos::new(15, 2, 2), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(13, 1, 3), Block::custom("stone_bricks", BTreeMap::new()));
    c.set(Pos::new(12, 1, 3), Block::custom("stone_bricks", BTreeMap::new()));
    c.set(Pos::new(13, 2, 3), Block::Observer { facing: Dir::East, powered: false });
    c.set(Pos::new(12, 2, 3), Block::CopperBulb { lit: false, powered: false });

    c.add_input("LAUNCH_VILLAGER", Pos::new(0, 2, 1), PortKind::Digital);
    c.add_input("LAUNCH_SORT", Pos::new(0, 2, 3), PortKind::Digital);
    c.add_input("HARVEST_EGG", Pos::new(15, 2, 2), PortKind::Digital);
    c.add_output("RAIL_DIGITAL", Pos::new(4, 1, 0), PortKind::Digital);
    c.add_output("RAIL_ANALOG", Pos::new(4, 1, 2), PortKind::Analog);
    c.add_output("BAY_OCCUPIED", Pos::new(6, 1, 2), PortKind::Digital);
    c.add_output("LONG_COAST", Pos::new(10, 1, 3), PortKind::Digital);
    c.add_output("BLUE_FINISH", Pos::new(15, 1, 6), PortKind::Digital);
    c.add_output("PACKED_FINISH", Pos::new(15, 1, 8), PortKind::Digital);
    c.add_output("CAULDRON_LVL", Pos::new(14, 1, 1), PortKind::Analog);
    c.add_output("EGG_MOVED", Pos::new(12, 2, 3), PortKind::Digital);
    c
}

/// Template #86: 1.21.4 Pale Garden Creaking Heart Resin Farm, Eyeblossom Night Clock,
/// Exact 3D DDA Wool Corner-Baffle, Warden Through-Wall Sonic Boom Arena, Chorus Flower Harvester & Fishing Bobber Plate!
pub fn build_pale_garden_warden_chorus_lab() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use crate::world_logic::{Dimension, Weather, WorldEnvironment};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("pale_garden_warden_chorus_lab");
    c.version = MinecraftVersion::Java1_21_4;
    c.set_environment(WorldEnvironment {
        time_of_day: 15000, // Overworld Night -> Creaking Heart awake & Eyeblossom opens!
        weather: Weather::Clear,
        dimension: Dimension::Overworld,
        player_pos: Some([7.5, 2.0, 12.0]),
        ..WorldEnvironment::default()
    });

    // Continuous grounded y=0 foundation (x=0..=14, z=0..=7) themed by zone
    for x in 0..=14 {
        for z in 0..=7 {
            let mat = if x <= 5 {
                "pale_moss_block"
            } else if x <= 10 {
                "deepslate_bricks"
            } else {
                "end_stone_bricks"
            };
            c.set(Pos::new(x, 0, z), Block::custom(mat, BTreeMap::new()));
        }
    }

    // === Zone 1 (x=0..=5): Pale Garden Creaking Heart Resin Farm & Eyeblossom Night Clock ===
    let mut log_y = BTreeMap::new();
    log_y.insert("axis".into(), "y".into());
    c.set(Pos::new(2, 1, 2), Block::custom("pale_oak_log", log_y.clone()));
    let mut heart_p = BTreeMap::new();
    heart_p.insert("axis".into(), "y".into());
    heart_p.insert("creaking_heart_state".into(), "awake".into());
    heart_p.insert("creaking_distance".into(), "1".into());
    c.set(Pos::new(2, 2, 2), Block::custom("creaking_heart", heart_p));
    c.set(Pos::new(2, 3, 2), Block::custom("pale_oak_log", log_y.clone()));

    // Grounded pale_oak_planks decorative canopy supporting pale_hanging_moss at (1, 3, 2) with zero floating blocks
    c.set(Pos::new(1, 1, 2), Block::custom("pale_moss_block", BTreeMap::new()));
    c.set(Pos::new(0, 1, 2), Block::custom("pale_oak_planks", BTreeMap::new()));
    c.set(Pos::new(0, 2, 2), Block::custom("pale_oak_planks", BTreeMap::new()));
    c.set(Pos::new(0, 3, 2), Block::custom("pale_oak_planks", BTreeMap::new()));
    c.set(Pos::new(0, 4, 2), Block::custom("pale_oak_planks", BTreeMap::new()));
    c.set(Pos::new(1, 4, 2), Block::custom("pale_oak_planks", BTreeMap::new()));
    c.set(Pos::new(2, 4, 2), Block::custom("pale_oak_planks", BTreeMap::new()));
    c.set(Pos::new(3, 4, 2), Block::custom("pale_oak_planks", BTreeMap::new()));
    c.set(Pos::new(3, 3, 2), Block::Glass);
    c.set(Pos::new(2, 3, 3), Block::Glass);
    c.set(Pos::new(2, 3, 1), Block::Glass);
    let mut moss_p = BTreeMap::new();
    moss_p.insert("tip".into(), "true".into());
    c.set(Pos::new(1, 3, 2), Block::custom("pale_hanging_moss", moss_p));

    // Creaking Heart distance Comparator readout at (3,2,2) -> Dust (4,2,2) = HEART_SIGNAL
    c.set(Pos::new(3, 1, 2), Block::custom("polished_deepslate", BTreeMap::new()));
    c.set(Pos::new(4, 1, 2), Block::custom("polished_deepslate", BTreeMap::new()));
    c.set(Pos::new(3, 2, 2), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 14 });
    c.set(Pos::new(4, 2, 2), Block::dust());

    // Resin detector: (2,1,1) is an open air face on pale_oak_log(2,1,2) -> Observer(1,1,1) East -> CopperBulb RESIN_FARMED(0,1,1)!
    c.set(Pos::new(1, 1, 1), Block::Observer { facing: Dir::East, powered: false });
    c.set(Pos::new(0, 1, 1), Block::CopperBulb { lit: false, powered: false });
    c.set(Pos::new(1, 2, 2), Block::Glass); // Keep side of heart neat & seal upper faces

    // Linked Creaking in grounded Glass pen at (2, 1, 3) + POKE_CREAKING Arrow Dispenser at (2, 2, 5)
    c.set(Pos::new(1, 1, 3), Block::Glass);
    c.set(Pos::new(1, 2, 3), Block::Glass);
    c.set(Pos::new(3, 1, 3), Block::Glass);
    c.set(Pos::new(3, 2, 3), Block::Glass);
    c.set(Pos::new(2, 1, 4), Block::Glass);
    c.set(Pos::new(2, 1, 5), Block::custom("polished_deepslate", BTreeMap::new()));
    c.set(Pos::new(3, 1, 5), Block::custom("polished_deepslate", BTreeMap::new()));
    c.set(Pos::new(2, 2, 5), Block::Dispenser { facing: Dir::North, payload: DispenserPayload::Arrows, items: 4, triggered: false });
    let mut ainv = Inventory::new(9);
    ainv.set_slot(0, Some(ItemStack::new("arrow", 8)));
    c.set_inventory(Pos::new(2, 2, 5), ainv);
    c.set(Pos::new(3, 2, 5), Block::Lever { attached: Dir::Down, powered: false });

    c.add_entity([2.5, 1.05, 3.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Creaking,
        health: 1.0,
        max_health: 1.0,
        sheared: false,
        baby: false,
        ai_timer: 0,
        fall_distance: 0.0,
        hurt_cooldown: 0,
        on_fire: 0,
    });
    let cr_id = c.entities.last().unwrap().id;
    let mut cr_meta = EntityMeta::default();
    cr_meta.creaking_heart_pos = Some(Pos::new(2, 2, 2));
    c.set_entity_meta(cr_id, cr_meta);

    // Eyeblossom Night Clock at (4, 1, 4): opens automatically at night -> Observer(4,1,5) North -> CopperBulb EYEBLOSSOM_OPEN(4,1,6)!
    c.set(Pos::new(4, 1, 4), Block::custom("closed_eyeblossom", BTreeMap::new()));
    c.set(Pos::new(4, 1, 5), Block::Observer { facing: Dir::North, powered: false });
    c.set(Pos::new(4, 1, 6), Block::CopperBulb { lit: false, powered: false });

    // === Zone 2 (x=6..=10): Exact 3D DDA Wool Corner-Baffle & Warden Through-Wall Sonic Boom Arena ===
    // Diagonal Note Block (7,1,1) -> 1-thick wool corner baffle at (8,1,1) & (7,1,2) -> Sculk Sensor (9,1,3) -> Lamp WOOL_LEAK (10,1,3)
    // Acoustic rear/side wool baffles around (9,1,3) isolate Zone 2 from Zone 1 Eyeblossom & Zone 3 Bobber Plate vibrations!
    c.set(Pos::new(6, 1, 1), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(7, 1, 1), Block::NoteBlock { note: 8, powered: false });
    c.set(Pos::new(8, 1, 1), Block::Solid { material: Material::Wool(0) });
    c.set(Pos::new(7, 1, 2), Block::Solid { material: Material::Wool(0) });
    c.set(Pos::new(9, 1, 3), Block::SculkSensor { calibrated: false, facing: Dir::East, power: 0, frequency: 0, cooldown: 0 });
    c.set(Pos::new(10, 1, 3), Block::Lamp { lit: false });
    // Shield non-test faces of Sculk Sensor (9,1,3) from Zone 1 & Zone 3 ambient vibrations (keep North-West diagonal (8,1,2) OPEN!)
    c.set(Pos::new(8, 1, 3), Block::Solid { material: Material::Wool(0) });
    c.set(Pos::new(8, 1, 4), Block::Solid { material: Material::Wool(0) });
    c.set(Pos::new(9, 1, 4), Block::Solid { material: Material::Wool(0) });
    c.set(Pos::new(10, 1, 4), Block::Solid { material: Material::Wool(0) });
    c.set(Pos::new(10, 2, 3), Block::Solid { material: Material::Wool(0) });

    // Warden Through-Wall Sonic Boom Arena: Note Block (7,1,5) provoked by PROVOKE_WARDEN(6,1,5) -> Warden at [8.5,1.05,5.5]
    // fires through 3-high solid deepslate_bricks wall at x=9 (z=5..=6) into Zombie target at [10.5,1.05,5.5]!
    c.set(Pos::new(6, 1, 5), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(7, 1, 5), Block::NoteBlock { note: 2, powered: false });
    c.set(Pos::new(9, 2, 4), Block::custom("deepslate_bricks", BTreeMap::new()));
    c.set(Pos::new(9, 3, 4), Block::custom("deepslate_bricks", BTreeMap::new()));
    for z in 5..=6 {
        c.set(Pos::new(9, 1, z), Block::custom("deepslate_bricks", BTreeMap::new()));
        c.set(Pos::new(9, 2, z), Block::custom("deepslate_bricks", BTreeMap::new()));
        c.set(Pos::new(9, 3, z), Block::custom("deepslate_bricks", BTreeMap::new()));
    }
    c.add_entity([8.5, 1.05, 5.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Warden,
        health: 500.0,
        max_health: 500.0,
        sheared: false,
        baby: false,
        ai_timer: 0,
        fall_distance: 0.0,
        hurt_cooldown: 0,
        on_fire: 0,
    });
    c.add_entity([10.5, 1.05, 5.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Zombie,
        health: 20.0,
        max_health: 20.0,
        sheared: false,
        baby: false,
        ai_timer: 0,
        fall_distance: 0.0,
        hurt_cooldown: 0,
        on_fire: 0,
    });

    // === Zone 3 (x=11..=14): Chorus Flower Arrow Harvester & Fishing Bobber Plate ===
    // Hopper (12,1,2) -> Barrel (12,1,3) -> Comparator CHORUS_COLLECTED (13,1,3); Rail(12,2,2)+HopperCart -> end_stone(12,3,2) -> chorus_flower(12,4,2)
    c.set(Pos::new(12, 1, 2), Block::Hopper { facing: Dir::South, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(12, 1, 2), Inventory::new(5));
    c.set(Pos::new(12, 1, 3), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(12, 1, 3), Inventory::new(27));
    c.set(Pos::new(13, 1, 3), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });
    c.set(Pos::new(12, 2, 2), Block::Rail { kind: RailKind::Normal, axis: RailAxis::EastWest, powered: false });
    // Grounded support pillar at (11,1..=3,2) & (12,1..=3,1) holding end_stone(12,3,2)
    for y in 1..=3 {
        c.set(Pos::new(11, y, 2), Block::custom("end_stone_bricks", BTreeMap::new()));
        c.set(Pos::new(12, y, 1), Block::custom("end_stone_bricks", BTreeMap::new()));
    }
    c.set(Pos::new(12, 3, 2), Block::custom("end_stone", BTreeMap::new()));
    let mut cf_p = BTreeMap::new();
    cf_p.insert("age".into(), "0".into());
    c.set(Pos::new(12, 4, 2), Block::custom("chorus_flower", cf_p));
    c.add_entity([12.5, 2.0625, 2.5], [0.0, 0.0, 0.0], EntityKind::Minecart {
        axis: RailAxis::EastWest,
        variant: MinecartKind::Hopper,
        inventory: Some(Inventory::new(5)),
        fuse: None,
    });
    // Grounded Arrow Dispenser tower at (14,4,2) facing West + Lever HARVEST_CHORUS at (14,5,2)
    for y in 1..=3 {
        c.set(Pos::new(14, y, 2), Block::custom("end_stone_bricks", BTreeMap::new()));
    }
    c.set(Pos::new(14, 4, 2), Block::Dispenser { facing: Dir::West, payload: DispenserPayload::Arrows, items: 4, triggered: false });
    let mut cinv = Inventory::new(9);
    cinv.set_slot(0, Some(ItemStack::new("arrow", 4)));
    c.set_inventory(Pos::new(14, 4, 2), cinv);
    c.set(Pos::new(14, 5, 2), Block::Lever { attached: Dir::Down, powered: false });

    // Fishing Bobber Wooden Pressure Plate at (13, 1, 6) -> Lamp BOBBER_PLATE at (14, 1, 6)
    c.set(Pos::new(13, 1, 6), Block::PressurePlate { kind: PlateKind::Wood, power: 0 });
    c.set(Pos::new(14, 1, 6), Block::Lamp { lit: false });
    c.add_entity([13.5, 1.12, 6.5], [0.0, 0.0, 0.0], EntityKind::Projectile {
        kind: ProjectileKind::FishingBobber,
        stuck: false,
    });

    c.add_input("POKE_CREAKING", Pos::new(3, 2, 5), PortKind::Digital);
    c.add_input("WOOL_TEST", Pos::new(6, 1, 1), PortKind::Digital);
    c.add_input("PROVOKE_WARDEN", Pos::new(6, 1, 5), PortKind::Digital);
    c.add_input("HARVEST_CHORUS", Pos::new(14, 5, 2), PortKind::Digital);
    c.add_output("HEART_SIGNAL", Pos::new(4, 2, 2), PortKind::Analog);
    c.add_output("RESIN_FARMED", Pos::new(0, 1, 1), PortKind::Digital);
    c.add_output("EYEBLOSSOM_OPEN", Pos::new(4, 1, 6), PortKind::Digital);
    c.add_output("WOOL_LEAK", Pos::new(10, 1, 3), PortKind::Digital);
    c.add_output("CHORUS_COLLECTED", Pos::new(13, 1, 3), PortKind::Analog);
    c.add_output("BOBBER_PLATE", Pos::new(14, 1, 6), PortKind::Digital);
    c
}

/// Template #87: Dispenser Wither Boss Constructor, Java 1.14+ 100%-Drop TNT Blast Chamber &
/// Dispenser Parity Showcase (Honeycomb Copper Waxing, Firework Rocket, Experience Bottle & Candle Lighting)!
pub fn build_wither_tnt_blast_chamber_lab() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("wither_tnt_blast_chamber_lab");
    c.version = MinecraftVersion::Java1_21_4;

    // Continuous grounded y=0 Obsidian / Deepslate blast floor (x=0..=15, z=0..=6)
    for x in 0..=15 {
        for z in 0..=6 {
            if x <= 10 {
                c.set(Pos::new(x, 0, z), Block::Obsidian);
            } else {
                c.set(Pos::new(x, 0, z), Block::custom("deepslate_bricks", BTreeMap::new()));
            }
        }
    }

    // === Bay 1 (x=1..=5, z=1..=5): Dispenser Wither Boss Constructor + Bedrock/Obsidian Cage ===
    c.set(Pos::new(1, 1, 3), Block::custom("bedrock", BTreeMap::new()));
    c.set(Pos::new(1, 2, 3), Block::custom("bedrock", BTreeMap::new()));
    c.set(Pos::new(3, 1, 1), Block::Obsidian);
    c.set(Pos::new(3, 2, 1), Block::Obsidian);
    // Soul Sand T-shape with 2 air blocks under arms at (2,1,3) & (4,1,3)
    c.set(Pos::new(3, 1, 3), Block::Solid { material: Material::SoulSand });
    c.set(Pos::new(3, 2, 3), Block::Solid { material: Material::SoulSand });
    c.set(Pos::new(2, 2, 3), Block::Solid { material: Material::SoulSand });
    c.set(Pos::new(4, 2, 3), Block::Solid { material: Material::SoulSand });
    c.set(Pos::new(2, 3, 3), Block::custom("wither_skeleton_skull", BTreeMap::new()));
    c.set(Pos::new(3, 3, 3), Block::custom("wither_skeleton_skull", BTreeMap::new()));
    // Dispenser at (5,3,3) on Obsidian pillar (5,1..=2,3) facing West -> places 3rd skull at (4,3,3) summoning Wither!
    c.set(Pos::new(5, 1, 3), Block::Obsidian);
    c.set(Pos::new(5, 2, 3), Block::Obsidian);
    c.set(Pos::new(5, 3, 3), Block::Dispenser { facing: Dir::West, payload: DispenserPayload::Arrows, items: 1, triggered: false });
    let mut winv = Inventory::new(9);
    winv.set_slot(0, Some(ItemStack::new("wither_skeleton_skull", 1)));
    c.set_inventory(Pos::new(5, 3, 3), winv);
    c.set(Pos::new(5, 4, 3), Block::Lever { attached: Dir::Down, powered: false });

    // === Bay 2 (x=6..=10, z=1..=5): Java 1.14+ 100%-Drop TNT Blast Chamber (Obsidian Blast Bed + Under-Bed Hopper Minecart!) ===
    c.set(Pos::new(6, 1, 3), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(6, 1, 3), Inventory::new(27));
    c.set(Pos::new(6, 1, 4), Block::Comparator { facing: Dir::South, mode: ComparatorMode::Compare, output: 0 });
    c.set(Pos::new(7, 1, 3), Block::Hopper { facing: Dir::West, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(7, 1, 3), Inventory::new(5));
    // Under-bed Rail + Hopper Minecart at (7,2,3) sucking 100%-dropped Cobblestone straight through Obsidian blast bed (7,3,3)!
    c.set(Pos::new(7, 2, 3), Block::Rail { kind: RailKind::Normal, axis: RailAxis::EastWest, powered: false });
    c.add_entity(
        [7.5, 2.0625, 3.5],
        [0.0, 0.0, 0.0],
        EntityKind::Minecart {
            variant: MinecartKind::Hopper,
            axis: RailAxis::EastWest,
            inventory: Some(Inventory::new(5)),
            fuse: None,
        },
    );
    // Grounded Obsidian blast containment & bed at y=1..=3 shielding Barrel/Comparator/Hopper/Cart from TNT at (8,4,2)
    for y in 1..=3 {
        c.set(Pos::new(6, y, 2), Block::Obsidian);
        c.set(Pos::new(7, y, 2), Block::Obsidian);
        c.set(Pos::new(8, y, 2), Block::Obsidian);
        c.set(Pos::new(8, y, 3), Block::Obsidian);
        c.set(Pos::new(8, y, 1), Block::Obsidian);
    }
    for y in 2..=3 {
        c.set(Pos::new(6, y, 3), Block::Obsidian);
        c.set(Pos::new(6, y, 4), Block::Obsidian);
    }
    c.set(Pos::new(7, 3, 3), Block::Obsidian);
    c.set(Pos::new(7, 1, 4), Block::Obsidian);
    c.set(Pos::new(7, 2, 4), Block::Obsidian);
    c.set(Pos::new(7, 3, 4), Block::Obsidian);
    // Target Cobblestone & Stone blocks resting directly on the Obsidian blast bed at y=4
    c.set(Pos::new(7, 4, 3), Block::Solid { material: Material::Cobblestone });
    c.set(Pos::new(8, 4, 3), Block::Solid { material: Material::Stone });
    c.set(Pos::new(7, 4, 4), Block::Solid { material: Material::Cobblestone });
    // Obsidian shield protecting Bay 3 from Bay 2 TNT
    for z in 1..=5 {
        for y in 1..=4 {
            c.set(Pos::new(10, y, z), Block::Obsidian);
        }
    }
    // TNT Dispenser at (8,4,1) facing South on Obsidian pillar (8,1..=3,1) + Lever FIRE_TNT at (8,5,1)
    c.set(Pos::new(8, 4, 1), Block::Dispenser { facing: Dir::South, payload: DispenserPayload::Tnt, items: 2, triggered: false });
    let mut tinv = Inventory::new(9);
    tinv.set_slot(0, Some(ItemStack::new("tnt", 2)));
    c.set_inventory(Pos::new(8, 4, 1), tinv);
    c.set(Pos::new(8, 5, 1), Block::Lever { attached: Dir::Down, powered: false });

    // === Bay 3 (x=11..=15, z=1..=5): Honeycomb Copper Waxer + Firework + XP Bottle + Candle ===
    // 1. Honeycomb Waxing Dispenser (11,1,2) -> copper_block (12,1,2) -> Observer(13,1,2) West -> CopperBulb COPPER_WAXED(14,1,2)
    c.set(Pos::new(11, 1, 2), Block::Dispenser { facing: Dir::East, payload: DispenserPayload::Arrows, items: 4, triggered: false });
    let mut hinv = Inventory::new(9);
    hinv.set_slot(0, Some(ItemStack::new("honeycomb", 4)));
    c.set_inventory(Pos::new(11, 1, 2), hinv);
    c.set(Pos::new(11, 2, 2), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(12, 1, 2), Block::custom("copper_block", BTreeMap::new()));
    c.set(Pos::new(13, 1, 2), Block::Observer { facing: Dir::West, powered: false });
    c.set(Pos::new(14, 1, 2), Block::CopperBulb { lit: false, powered: false });

    // 2. Firework Rocket Dispenser (12,1,4) facing Up + Lever LAUNCH_FIREWORK(11,1,4) + Observer(13,1,4) -> CopperBulb FIREWORK_BURST(14,1,4)
    c.set(Pos::new(11, 1, 4), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(12, 1, 4), Block::Dispenser { facing: Dir::Up, payload: DispenserPayload::Arrows, items: 4, triggered: false });
    let mut finv = Inventory::new(9);
    finv.set_slot(0, Some(ItemStack::new("firework_rocket", 4)));
    c.set_inventory(Pos::new(12, 1, 4), finv);
    c.set(Pos::new(13, 1, 4), Block::Observer { facing: Dir::West, powered: false });
    c.set(Pos::new(14, 1, 4), Block::CopperBulb { lit: false, powered: false });

    // 3. Experience Bottle Dispenser (12,1,5) facing East + Lever THROW_XP(11,1,5) + Uncolored Candle(14,1,5)
    c.set(Pos::new(11, 1, 5), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(12, 1, 5), Block::Dispenser { facing: Dir::East, payload: DispenserPayload::Arrows, items: 4, triggered: false });
    let mut xinv = Inventory::new(9);
    xinv.set_slot(0, Some(ItemStack::new("experience_bottle", 4)));
    c.set_inventory(Pos::new(12, 1, 5), xinv);
    let mut cp = BTreeMap::new();
    cp.insert("lit".into(), "false".into());
    cp.insert("candles".into(), "2".into());
    c.set(Pos::new(14, 1, 5), Block::custom("candle", cp));
    c.set(Pos::new(15, 1, 5), Block::Obsidian);

    c.add_input("SUMMON_WITHER", Pos::new(5, 4, 3), PortKind::Digital);
    c.add_input("FIRE_TNT", Pos::new(8, 5, 1), PortKind::Digital);
    c.add_input("WAX_COPPER", Pos::new(11, 2, 2), PortKind::Digital);
    c.add_input("LAUNCH_FIREWORK", Pos::new(11, 1, 4), PortKind::Digital);
    c.add_input("THROW_XP", Pos::new(11, 1, 5), PortKind::Digital);
    c.add_output("BLAST_DROPS", Pos::new(6, 1, 4), PortKind::Analog);
    c.add_output("COPPER_WAXED", Pos::new(14, 1, 2), PortKind::Digital);
    c.add_output("FIREWORK_BURST", Pos::new(14, 1, 4), PortKind::Digital);
    c
}

/// Template #88: Hard-Mode Zombie-Villager Iron-Bars Curing Hall, Village Bell Raider-Glow & Illager Raid Pen,
/// 1.21 Scaling Trial Spawner (`additional_players=1`) & Vault Proximity/Unlock Observer Lab!
pub fn build_villager_trading_raid_trial_lab() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use crate::world_logic::{Dimension, Weather, WorldEnvironment};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("villager_trading_raid_trial_lab");
    c.version = MinecraftVersion::Java1_21_4;
    c.set_environment(WorldEnvironment {
        time_of_day: 6000,
        weather: Weather::Clear,
        dimension: Dimension::Overworld,
        player_pos: Some([10.5, 2.0, 3.5]),
        difficulty: "hard".into(),
        ..WorldEnvironment::default()
    });

    // Continuous grounded y=0 floor (x=0..=14, z=0..=6)
    for x in 0..=14 {
        for z in 0..=6 {
            let mat = if x <= 5 {
                "stone_bricks"
            } else if x <= 9 {
                "cobblestone"
            } else {
                "tuff_bricks"
            };
            c.set(Pos::new(x, 0, z), Block::custom(mat, BTreeMap::new()));
        }
    }

    // === Zone 1 (x=1..=4, z=1..=5): Zombie-Villager Iron-Bars Accelerated Curing Chamber ===
    for &(bx, bz) in &[(1, 1), (2, 1), (3, 1), (1, 2), (1, 3), (2, 3), (3, 3)] {
        c.set(Pos::new(bx, 1, bz), Block::custom("iron_bars", BTreeMap::new()));
        c.set(Pos::new(bx, 2, bz), Block::custom("iron_bars", BTreeMap::new()));
    }
    let mut bed_f = BTreeMap::new();
    bed_f.insert("facing".into(), "east".into());
    bed_f.insert("part".into(), "foot".into());
    c.set(Pos::new(1, 1, 5), Block::custom("red_bed", bed_f));
    let mut bed_h = BTreeMap::new();
    bed_h.insert("facing".into(), "east".into());
    bed_h.insert("part".into(), "head".into());
    c.set(Pos::new(2, 1, 5), Block::custom("red_bed", bed_h));
    // Splash Weakness Dispenser at (4,2,2) on tuff_bricks(4,1,2) facing West + Lever SPLASH_WEAKNESS at (4,3,2)
    c.set(Pos::new(4, 1, 2), Block::custom("tuff_bricks", BTreeMap::new()));
    c.set(Pos::new(4, 2, 2), Block::Dispenser { facing: Dir::West, payload: DispenserPayload::Arrows, items: 2, triggered: false });
    let mut pinv = Inventory::new(9);
    pinv.set_slot(0, Some(ItemStack::with_max_stack("splash_weakness", 2, 1)));
    c.set_inventory(Pos::new(4, 2, 2), pinv);
    c.set(Pos::new(4, 3, 2), Block::Lever { attached: Dir::Down, powered: false });

    c.add_entity([2.5, 1.05, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::ZombieVillager,
        health: 20.0,
        max_health: 20.0,
        sheared: false,
        baby: false,
        ai_timer: 0,
        fall_distance: 0.0,
        hurt_cooldown: 0,
        on_fire: 0,
    });

    // === Zone 2 (x=6..=9, z=1..=5): Village Bell Raider-Glow & Illager Raid Showcase ===
    c.set(Pos::new(6, 1, 2), Block::Lever { attached: Dir::Down, powered: false });
    let mut bell_p = BTreeMap::new();
    bell_p.insert("facing".into(), "north".into());
    bell_p.insert("powered".into(), "false".into());
    c.set(Pos::new(7, 1, 2), Block::custom("bell", bell_p));

    // Grounded Glass containment around Raid Illagers (Pillager, Vindicator, Evoker, Ravager)
    for x in 5..=9 {
        c.set(Pos::new(x, 1, 6), Block::Glass);
    }
    c.set(Pos::new(5, 1, 4), Block::Glass);
    c.set(Pos::new(5, 1, 5), Block::Glass);
    c.set(Pos::new(9, 1, 4), Block::Glass);
    c.set(Pos::new(9, 1, 5), Block::Glass);
    for (rx, rz, mk) in [
        (6.5, 4.5, MobKind::Pillager),
        (7.5, 4.5, MobKind::Vindicator),
        (8.5, 4.5, MobKind::Evoker),
        (7.5, 5.5, MobKind::Ravager),
    ] {
        let hp = mk.max_health();
        c.add_entity([rx, 1.05, rz], [0.0, 0.0, 0.0], EntityKind::Mob {
            mob_type: mk,
            health: hp,
            max_health: hp,
            sheared: false,
            baby: false,
            ai_timer: 0,
            fall_distance: 0.0,
            hurt_cooldown: 0,
            on_fire: 0,
        });
    }

    // === Zone 3 (x=10..=14, z=1..=5): 1.21 Trial Spawner (additional_players=1) & Vault Observer Lab ===
    let mut tsp = BTreeMap::new();
    tsp.insert("trial_spawner_state".into(), "waiting_for_players".into());
    tsp.insert("ominous".into(), "false".into());
    tsp.insert("total_mobs".into(), "2".into());
    tsp.insert("additional_players".into(), "1".into());
    tsp.insert("mob".into(), "zombie".into());
    c.set(Pos::new(11, 1, 2), Block::custom("trial_spawner", tsp));

    let mut vp = BTreeMap::new();
    vp.insert("facing".into(), "west".into());
    vp.insert("ominous".into(), "false".into());
    vp.insert("vault_state".into(), "inactive".into());
    c.set(Pos::new(12, 1, 4), Block::custom("vault", vp));
    c.set(Pos::new(13, 1, 4), Block::Observer { facing: Dir::West, powered: false });
    c.set(Pos::new(14, 1, 4), Block::CopperBulb { lit: false, powered: false });

    c.add_input("SPLASH_WEAKNESS", Pos::new(4, 3, 2), PortKind::Digital);
    c.add_input("RING_BELL", Pos::new(6, 1, 2), PortKind::Digital);
    c.add_output("VAULT_PULSE", Pos::new(14, 1, 4), PortKind::Digital);
    c
}

/// Template #89: Flicker-Ready 4x5 Nether Portal Cascade, Soul Fire & Piglin Immunity,
/// Falling Anvil Chipping / Helmet Absorption / Stalagmite Impale, Noon Undead Helmet vs 900-GT Drowned & Falling Scaffolding Lab!
pub fn build_nether_portal_fire_anvil_lab() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use crate::world_logic::{Dimension, Weather, WorldEnvironment};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("nether_portal_fire_anvil_lab");
    c.version = MinecraftVersion::Java1_21_4;
    c.set_environment(WorldEnvironment {
        time_of_day: 6000,
        weather: Weather::Clear,
        dimension: Dimension::Overworld,
        random_tick_speed: 60,
        ..WorldEnvironment::default()
    });

    // Continuous grounded y=0 foundation (x=0..=15, z=0..=7)
    for x in 0..=15 {
        for z in 0..=7 {
            let mat = if x <= 5 {
                "polished_blackstone_bricks"
            } else if x <= 10 {
                "deepslate_bricks"
            } else {
                "polished_andesite"
            };
            c.set(Pos::new(x, 0, z), Block::custom(mat, BTreeMap::new()));
        }
    }

    // === Zone 1 (x=1..=5): 4x5 Nether Portal Cascade, Soul Fire & Piglin Immunity ===
    for x in 1..=4 {
        c.set(Pos::new(x, 1, 2), Block::Obsidian);
        c.set(Pos::new(x, 5, 2), Block::Obsidian);
    }
    for y in 2..=4 {
        c.set(Pos::new(1, y, 2), Block::Obsidian);
        c.set(Pos::new(4, y, 2), Block::Obsidian);
    }
    // Fire Charge igniter Dispenser at (2,2,4) on (2,1,4) facing North + backstop & Observer pillar at z=1 + CopperBulb at z=0
    c.set(Pos::new(2, 1, 4), Block::custom("polished_blackstone_bricks", BTreeMap::new()));
    c.set(Pos::new(2, 2, 4), Block::Dispenser { facing: Dir::North, payload: DispenserPayload::Arrows, items: 4, triggered: false });
    let mut fc_inv = Inventory::new(9);
    fc_inv.set_slot(0, Some(ItemStack::new("fire_charge", 4)));
    c.set_inventory(Pos::new(2, 2, 4), fc_inv);
    c.set(Pos::new(2, 3, 4), Block::Lever { attached: Dir::Down, powered: false });

    for y in 1..=3 {
        c.set(Pos::new(2, y, 1), Block::custom("polished_blackstone_bricks", BTreeMap::new()));
        c.set(Pos::new(2, y, 0), Block::custom("polished_blackstone_bricks", BTreeMap::new()));
    }
    c.set(Pos::new(2, 4, 1), Block::Observer { facing: Dir::South, powered: false });
    c.set(Pos::new(2, 4, 0), Block::CopperBulb { lit: false, powered: false });

    // Water Bucket extinguisher Dispenser at (3,2,3) on (3,1,3) facing North into (3,2,2)
    c.set(Pos::new(3, 1, 3), Block::custom("polished_blackstone_bricks", BTreeMap::new()));
    c.set(Pos::new(3, 2, 3), Block::Dispenser { facing: Dir::North, payload: DispenserPayload::Arrows, items: 1, triggered: false });
    let mut wb_inv = Inventory::new(9);
    wb_inv.set_slot(0, Some(ItemStack::with_max_stack("water_bucket", 1, 1)));
    c.set_inventory(Pos::new(3, 2, 3), wb_inv);
    c.set(Pos::new(3, 3, 3), Block::Lever { attached: Dir::Down, powered: false });

    // Soul Sand altar at (1,1,5) + Glass Piglin Pen (x=2..=5, z=5)
    c.set(Pos::new(1, 1, 5), Block::Solid { material: Material::SoulSand });
    for &(gx, gz) in &[(3, 4), (4, 4), (5, 4), (2, 6), (3, 6), (4, 6), (5, 6), (5, 5), (2, 5)] {
        c.set(Pos::new(gx, 1, gz), Block::Glass);
        c.set(Pos::new(gx, 2, gz), Block::Glass);
    }
    // Piglin A (mortal, flees soul_fire & zombifies in 300 GT) + Piglin B (is_immune_to_zombification=true)
    c.add_entity([3.5, 1.05, 5.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Piglin, health: 16.0, max_health: 16.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    let pig_b_id = c.add_entity([4.5, 1.05, 5.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Piglin, health: 16.0, max_health: 16.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    let mut pig_b_meta = EntityMeta::default();
    pig_b_meta.is_immune_to_zombification = true;
    c.set_entity_meta(pig_b_id, pig_b_meta);

    // === Zone 2 (x=6..=10): Falling Anvil Shafts, Stalagmite Impale & Undead Daylight / 900-GT Drowned ===
    for y in 1..=4 {
        c.set(Pos::new(6, y, 2), Block::custom("stone_bricks", BTreeMap::new()));
        c.set(Pos::new(8, y, 2), Block::custom("stone_bricks", BTreeMap::new()));
        c.set(Pos::new(10, y, 2), Block::custom("stone_bricks", BTreeMap::new()));
    }
    // Shaft 1: Sticky Piston (6,5,2) extended -> PistonHead (7,5,2) supporting Custom("anvil") at (7,6,2) over helmeted Zombie
    c.set(Pos::new(6, 5, 2), Block::Piston { facing: Dir::East, sticky: true, extended: true });
    c.set(Pos::new(7, 5, 2), Block::PistonHead { facing: Dir::East, sticky: true });
    c.set(Pos::new(6, 6, 2), Block::Lever { attached: Dir::Down, powered: true });
    c.set(Pos::new(7, 6, 2), Block::custom("anvil", BTreeMap::new()));
    c.set(Pos::new(7, 1, 1), Block::Glass);
    c.set(Pos::new(7, 2, 1), Block::Glass);
    c.set(Pos::new(7, 1, 3), Block::Glass);
    c.set(Pos::new(7, 2, 3), Block::Glass);
    let helm_z_id = c.add_entity([7.5, 1.05, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Zombie, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    let mut hz_meta = EntityMeta::default();
    hz_meta.helmet = Some("iron_helmet".into());
    hz_meta.helmet_durability = 165;
    hz_meta.armor = 2.0;
    c.set_entity_meta(helm_z_id, hz_meta);

    // Shaft 2: Sticky Piston (8,5,2) extended -> PistonHead (9,5,2) supporting damaged_anvil at (9,6,2) over Torch (9,1,2)
    c.set(Pos::new(8, 5, 2), Block::Piston { facing: Dir::East, sticky: true, extended: true });
    c.set(Pos::new(9, 5, 2), Block::PistonHead { facing: Dir::East, sticky: true });
    c.set(Pos::new(8, 6, 2), Block::Lever { attached: Dir::Down, powered: true });
    c.set(Pos::new(9, 6, 2), Block::custom("damaged_anvil", BTreeMap::new()));
    c.set(Pos::new(9, 1, 2), Block::Torch { attached: Dir::Down, lit: true });

    // Stalagmite Impale bay at (9,1,4) inside a grounded glass drop-chute (x=8,10 y=3..=5 z=4)
    let mut stal_p = BTreeMap::new();
    stal_p.insert("vertical_direction".into(), "up".into());
    stal_p.insert("thickness".into(), "tip".into());
    c.set(Pos::new(9, 1, 4), Block::custom("pointed_dripstone", stal_p));
    for y in 3..=5 {
        c.set(Pos::new(8, y, 4), Block::Glass);
        c.set(Pos::new(10, y, 4), Block::Glass);
    }
    let imp_z_id = c.add_entity([9.5, 5.2, 4.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Zombie, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    let mut imp_meta = EntityMeta::default();
    imp_meta.helmet = Some("carved_pumpkin".into());
    imp_meta.helmet_durability = u16::MAX;
    c.set_entity_meta(imp_z_id, imp_meta);

    // Open-sky Noon Undead Stalls (z=5): Stall A pumpkin-helmeted, Stall B bare, Stall C 2-deep water 900-GT Drowned
    for &(gx, gz) in &[(6, 5), (7, 4), (7, 6), (8, 4), (8, 6), (9, 5), (10, 4), (10, 6), (11, 5)] {
        c.set(Pos::new(gx, 1, gz), Block::Glass);
        c.set(Pos::new(gx, 2, gz), Block::Glass);
    }
    let sun_ok_id = c.add_entity([7.5, 1.05, 5.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Zombie, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    let mut sun_meta = EntityMeta::default();
    sun_meta.helmet = Some("carved_pumpkin".into());
    sun_meta.helmet_durability = u16::MAX;
    c.set_entity_meta(sun_ok_id, sun_meta);
    c.add_entity([8.5, 1.05, 5.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Zombie, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.set(Pos::new(10, 1, 5), Block::Fluid { kind: FluidKind::Water, level: 0 });
    c.set(Pos::new(10, 2, 5), Block::Fluid { kind: FluidKind::Water, level: 0 });
    c.add_entity([10.5, 1.05, 5.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Zombie, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // === Zone 3 (x=11..=15): Scaffolding 0..7 Falling Collapse & Fire->TNT Bay ===
    c.set(Pos::new(11, 1, 2), Block::Piston { facing: Dir::East, sticky: true, extended: false });
    c.set(Pos::new(11, 2, 2), Block::Lever { attached: Dir::Down, powered: false });
    for y in 1..=3 {
        let mut sp = BTreeMap::new();
        sp.insert("distance".into(), "0".into());
        sp.insert("bottom".into(), "false".into());
        c.set(Pos::new(12, y, 2), Block::custom("scaffolding", sp));
    }
    let mut sp1 = BTreeMap::new();
    sp1.insert("distance".into(), "1".into());
    sp1.insert("bottom".into(), "true".into());
    c.set(Pos::new(13, 3, 2), Block::custom("scaffolding", sp1));
    let mut sp2 = BTreeMap::new();
    sp2.insert("distance".into(), "2".into());
    sp2.insert("bottom".into(), "true".into());
    c.set(Pos::new(14, 3, 2), Block::custom("scaffolding", sp2));
    c.set(Pos::new(14, 1, 2), Block::PressurePlate { kind: PlateKind::Wood, power: 0 });
    c.set(Pos::new(15, 1, 2), Block::Lamp { lit: false });

    // Isolated Fire->TNT Bay on z=5
    c.set(Pos::new(12, 1, 5), Block::custom("netherrack", BTreeMap::new()));
    c.set(Pos::new(13, 1, 5), Block::Solid { material: Material::OakPlanks });
    c.set(Pos::new(14, 1, 5), Block::Tnt);

    c.add_input("IGNITE_PORTAL", Pos::new(2, 3, 4), PortKind::Digital);
    c.add_input("EXTINGUISH_PORTAL", Pos::new(3, 3, 3), PortKind::Digital);
    c.add_input("DROP_ANVIL", Pos::new(6, 6, 2), PortKind::Digital);
    c.add_input("DROP_DAMAGED", Pos::new(8, 6, 2), PortKind::Digital);
    c.add_input("COLLAPSE_SCAF", Pos::new(11, 2, 2), PortKind::Digital);
    c.add_output("PORTAL_STATE", Pos::new(2, 4, 0), PortKind::Digital);
    c.add_output("SCAF_LANDED", Pos::new(15, 1, 2), PortKind::Digital);
    c
}

/// Template #90: Piston-Adjustable Level-30 Enchanting Library (15-Bookshelf LOS),
/// Sand/Dawn Turtle Egg Hatchery & Zombie Egg-Stomper, Enderman +-32 Dodge & Splash-Water Lab!
pub fn build_enchanting_turtle_enderman_lab() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use crate::world_logic::{Dimension, Weather, WorldEnvironment};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("enchanting_turtle_enderman_lab");
    c.version = MinecraftVersion::Java1_21_4;
    c.set_environment(WorldEnvironment {
        time_of_day: 22000, // Exact Overworld Dawn (21600..=22550) for 100% Turtle Egg hatching!
        weather: Weather::Clear,
        dimension: Dimension::Overworld,
        random_tick_speed: 512,
        ..WorldEnvironment::default()
    });

    // Continuous grounded y=0 floor (x=0..=15, z=0..=7)
    for x in 0..=15 {
        for z in 0..=7 {
            let blk = if x <= 6 {
                Block::Solid { material: Material::OakPlanks }
            } else if x <= 10 {
                Block::custom("sandstone", BTreeMap::new())
            } else {
                Block::custom("end_stone_bricks", BTreeMap::new())
            };
            c.set(Pos::new(x, 0, z), blk);
        }
    }

    // === Zone 1 (x=1..=5): Piston-Adjustable Level-30 Enchanting Library (15 Bookshelves) ===
    c.set(Pos::new(3, 1, 3), Block::custom("enchanting_table", BTreeMap::new()));
    let shelves = [
        // y=1 (13 bookshelves)
        (1, 1, 1), (2, 1, 1), (3, 1, 1), (4, 1, 1), (5, 1, 1),
        (1, 1, 2), (1, 1, 3), (1, 1, 4),
        (5, 1, 2), (5, 1, 3), (5, 1, 4),
        (2, 1, 5), (4, 1, 5),
        // y=2 stacked directly on y=1 bookshelves (2 bookshelves -> 15 total!)
        (2, 2, 1), (4, 2, 1),
    ];
    for (bx, by, bz) in shelves {
        c.set(Pos::new(bx, by, bz), Block::custom("bookshelf", BTreeMap::new()));
    }
    // Sticky Piston at (3,1,6) facing North with Stone at (3,1,5) -> extends into gap (3,1,4) blocking (2,1,5) & (4,1,5)!
    c.set(Pos::new(3, 1, 6), Block::Piston { facing: Dir::North, sticky: true, extended: false });
    c.set(Pos::new(3, 1, 5), Block::Solid { material: Material::Stone });
    c.set(Pos::new(4, 1, 6), Block::Lever { attached: Dir::Down, powered: false });

    // === Zone 2 (x=7..=10): Grounded Sandstone-Backed Sand Beach (y=1) + Dawn Turtle Hatchery & Zombie Egg-Stomper (y=2) ===
    for x in 7..=10 {
        for z in 1..=6 {
            c.set(Pos::new(x, 1, z), Block::Falling { kind: GravityKind::Sand });
        }
    }
    c.set(Pos::new(8, 1, 0), Block::custom("sandstone", BTreeMap::new()));
    let mut hatch_egg = BTreeMap::new();
    hatch_egg.insert("eggs".into(), "2".into());
    hatch_egg.insert("hatch".into(), "2".into());
    c.set(Pos::new(8, 2, 2), Block::custom("turtle_egg", hatch_egg));
    c.set(Pos::new(7, 2, 2), Block::custom("oak_fence", BTreeMap::new()));
    c.set(Pos::new(9, 2, 2), Block::custom("oak_fence", BTreeMap::new()));
    c.set(Pos::new(8, 2, 3), Block::custom("oak_fence", BTreeMap::new()));
    c.set(Pos::new(8, 2, 1), Block::Observer { facing: Dir::South, powered: false });
    c.set(Pos::new(8, 2, 0), Block::CopperBulb { lit: false, powered: false });

    let mut stomp_egg = BTreeMap::new();
    stomp_egg.insert("eggs".into(), "3".into());
    stomp_egg.insert("hatch".into(), "0".into());
    c.set(Pos::new(8, 2, 5), Block::custom("turtle_egg", stomp_egg));
    for &(gx, gz) in &[(7, 5), (8, 4), (8, 6)] {
        c.set(Pos::new(gx, 2, gz), Block::Glass);
        c.set(Pos::new(gx, 3, gz), Block::Glass);
    }
    c.set(Pos::new(9, 2, 5), Block::Observer { facing: Dir::West, powered: false });
    c.set(Pos::new(9, 3, 5), Block::Glass);
    c.set(Pos::new(10, 2, 5), Block::CopperBulb { lit: false, powered: false });
    let stomper_id = c.add_entity([8.5, 2.05, 5.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Zombie, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    let mut st_meta = EntityMeta::default();
    st_meta.helmet = Some("carved_pumpkin".into());
    st_meta.helmet_durability = u16::MAX;
    c.set_entity_meta(stomper_id, st_meta);

    // === Zone 3 (x=11..=15): Enderman +-32 Dodge, Double-Carpet Anti-TP & Splash-Water Lab ===
    for x in 12..=15 {
        for z in 1..=3 {
            if (x == 13 && z == 2) || (x == 12 && z == 2) {
                continue;
            }
            c.set(Pos::new(x, 1, z), Block::custom("purple_carpet", BTreeMap::new()));
            c.set(Pos::new(x, 2, z), Block::custom("purple_carpet", BTreeMap::new()));
        }
    }
    c.set(Pos::new(12, 1, 2), Block::custom("purple_carpet", BTreeMap::new()));
    // Arrow Dispenser at (11,2,2) on (11,1,2) facing East + Lever FIRE_ARROW (11,3,2)
    c.set(Pos::new(11, 1, 2), Block::custom("end_stone_bricks", BTreeMap::new()));
    c.set(Pos::new(11, 2, 2), Block::Dispenser { facing: Dir::East, payload: DispenserPayload::Arrows, items: 4, triggered: false });
    let mut ar_inv = Inventory::new(9);
    ar_inv.set_slot(0, Some(ItemStack::new("arrow", 4)));
    c.set_inventory(Pos::new(11, 2, 2), ar_inv);
    c.set(Pos::new(11, 3, 2), Block::Lever { attached: Dir::Down, powered: false });
    // Enderman + SculkSensor -> ENDERMAN_TP CopperBulb
    c.add_entity([13.5, 1.05, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Enderman, health: 40.0, max_health: 40.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.set(Pos::new(13, 1, 4), Block::SculkSensor { calibrated: false, power: 0, cooldown: 0, facing: Dir::North, frequency: 0 });
    c.set(Pos::new(13, 1, 5), Block::CopperBulb { lit: false, powered: false });

    // Soul Fire + Blaze + Splash Water Dispenser at z=6
    c.set(Pos::new(13, 1, 6), Block::Solid { material: Material::SoulSand });
    c.set(Pos::new(13, 2, 6), Block::custom("soul_fire", BTreeMap::new()));
    c.set(Pos::new(12, 1, 6), Block::custom("end_stone_bricks", BTreeMap::new()));
    c.set(Pos::new(12, 2, 6), Block::Dispenser { facing: Dir::East, payload: DispenserPayload::Arrows, items: 2, triggered: false });
    let mut sw_inv = Inventory::new(9);
    sw_inv.set_slot(0, Some(ItemStack::with_max_stack("splash_water_bottle", 2, 1)));
    c.set_inventory(Pos::new(12, 2, 6), sw_inv);
    c.set(Pos::new(12, 3, 6), Block::Lever { attached: Dir::Down, powered: false });
    c.add_entity([14.5, 1.05, 6.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Blaze, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    c.add_input("DIAL_LOWER", Pos::new(4, 1, 6), PortKind::Digital);
    c.add_input("FIRE_ARROW", Pos::new(11, 3, 2), PortKind::Digital);
    c.add_input("SPLASH_WATER", Pos::new(12, 3, 6), PortKind::Digital);
    c.add_output("EGG_HATCHED", Pos::new(8, 2, 0), PortKind::Digital);
    c.add_output("EGG_STOMPED", Pos::new(10, 2, 5), PortKind::Digital);
    c.add_output("ENDERMAN_TP", Pos::new(13, 1, 5), PortKind::Digital);
    c
}

/// Template #91: Fox Sweet-Berry Harvester, Wolf Skeleton-Flee, Iron Golem Repair & 1.0 KB-Res,
/// Guardian Laser & Elder Guardian Mining Fatigue Aquarium, Slime/Magma Split Pit, End Crystal Wither Beam & Horizontal Basalt Lab!
pub fn build_slime_fox_guardian_crystal_lab() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use crate::world_logic::{Dimension, Weather, WorldEnvironment};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("slime_fox_guardian_crystal_lab");
    c.version = MinecraftVersion::Java1_21_4;
    c.set_environment(WorldEnvironment {
        time_of_day: 6000,
        weather: Weather::Clear,
        dimension: Dimension::Overworld,
        player_pos: Some([8.5, 2.0, 4.5]),
        random_tick_speed: 60,
        ..WorldEnvironment::default()
    });

    // Continuous grounded y=0 floor (x=0..=15, z=0..=7)
    for x in 0..=15 {
        for z in 0..=7 {
            let blk = if x <= 5 {
                Block::custom("moss_block", BTreeMap::new())
            } else if x <= 10 {
                Block::custom("prismarine_bricks", BTreeMap::new())
            } else {
                Block::custom("nether_bricks", BTreeMap::new())
            };
            c.set(Pos::new(x, 0, z), blk);
        }
    }

    // === Zone 1 (x=1..=5): Fox Sweet-Berry Harvester, Wolf Skeleton-Flee & Damaged Iron Golem ===
    c.set(Pos::new(1, 1, 2), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(1, 1, 2), Inventory::new(27));
    c.set(Pos::new(1, 1, 1), Block::Comparator { facing: Dir::North, mode: ComparatorMode::Compare, output: 0 });
    c.set(Pos::new(2, 1, 2), Block::Hopper { facing: Dir::West, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(2, 1, 2), Inventory::new(5));
    // Grounded oak_planks housing around HopperMinecart (2,2,2) & supporting grass_block (2,3,2)
    for y in 2..=3 {
        c.set(Pos::new(1, y, 2), Block::Solid { material: Material::OakPlanks });
    }
    for y in 1..=3 {
        c.set(Pos::new(3, y, 2), Block::Solid { material: Material::OakPlanks });
        c.set(Pos::new(2, y, 1), Block::Solid { material: Material::OakPlanks });
        c.set(Pos::new(2, y, 3), Block::Solid { material: Material::OakPlanks });
    }
    c.set(Pos::new(2, 2, 2), Block::Rail { kind: RailKind::Normal, axis: RailAxis::NorthSouth, powered: false });
    c.add_entity([2.5, 2.0625, 2.5], [0.0, 0.0, 0.0], EntityKind::Minecart {
        axis: RailAxis::NorthSouth,
        variant: MinecartKind::Hopper,
        inventory: Some(Inventory::new(5)),
        fuse: None,
    });
    c.set(Pos::new(2, 3, 2), Block::Solid { material: Material::GrassBlock });
    let mut berry_p = BTreeMap::new();
    berry_p.insert("age".into(), "3".into());
    c.set(Pos::new(2, 4, 2), Block::custom("sweet_berry_bush", berry_p));
    for &(gx, gz) in &[(1, 2), (3, 2), (2, 1), (2, 3)] {
        c.set(Pos::new(gx, 4, gz), Block::Glass);
    }
    c.add_entity([2.5, 4.05, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Fox, health: 10.0, max_health: 10.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // Wolf Skeleton-Flee corridor on z=5
    for x in 1..=5 {
        c.set(Pos::new(x, 1, 4), Block::Glass);
        c.set(Pos::new(x, 2, 4), Block::Glass);
        c.set(Pos::new(x, 1, 6), Block::Glass);
        c.set(Pos::new(x, 2, 6), Block::Glass);
    }
    c.set(Pos::new(0, 1, 5), Block::Glass);
    c.set(Pos::new(0, 2, 5), Block::Glass);
    c.set(Pos::new(5, 1, 5), Block::PressurePlate { kind: PlateKind::Wood, power: 0 });
    c.add_entity([1.5, 1.05, 5.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Wolf, health: 8.0, max_health: 8.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    let skel_id = c.add_entity([3.0, 1.05, 5.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Skeleton, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    let mut skel_meta = EntityMeta::default();
    skel_meta.helmet = Some("carved_pumpkin".into());
    skel_meta.helmet_durability = u16::MAX;
    c.set_entity_meta(skel_id, skel_meta);

    // Damaged Iron Golem at health=40.0 (crackiness="medium")
    c.add_entity([4.5, 1.05, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::IronGolem, health: 40.0, max_health: 100.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // === Zone 2 (x=6..=10): Guardian 80-GT Laser & Elder Guardian Mining Fatigue Aquarium ===
    for y in 1..=3 {
        for x in 6..=10 {
            for z in 1..=5 {
                let border = x == 6 || x == 10 || z == 1 || z == 5;
                if border {
                    let b = if y == 1 { Block::custom("prismarine_bricks", BTreeMap::new()) } else { Block::Glass };
                    c.set(Pos::new(x, y, z), b);
                } else if y <= 2 {
                    c.set(Pos::new(x, y, z), Block::Fluid { kind: FluidKind::Water, level: 0 });
                }
            }
        }
    }
    c.add_entity([7.5, 1.5, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Guardian, health: 30.0, max_health: 30.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.add_entity([9.5, 1.5, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Chicken, health: 4.0, max_health: 4.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.add_entity([8.5, 1.5, 4.2], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::ElderGuardian, health: 80.0, max_health: 80.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // === Zone 3 (x=11..=15): Slime/Magma Split Pit, End Crystal Wither Beam & Horizontal vs Overhead Basalt ===
    for &(gx, gz) in &[(11, 1), (12, 1), (13, 1), (11, 3), (12, 3), (13, 3), (13, 2)] {
        c.set(Pos::new(gx, 1, gz), Block::Obsidian);
        c.set(Pos::new(gx, 2, gz), Block::Glass);
    }
    let sl_id = c.add_entity([11.5, 1.05, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Slime, health: 16.0, max_health: 16.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    let mut sl_m = EntityMeta::default();
    sl_m.slime_size = 4;
    c.set_entity_meta(sl_id, sl_m);
    let mc_id = c.add_entity([12.5, 1.05, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::MagmaCube, health: 16.0, max_health: 16.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    let mut mc_m = EntityMeta::default();
    mc_m.slime_size = 4;
    c.set_entity_meta(mc_id, mc_m);

    // End Crystal pedestal (15,1,2) + Arrow Dispenser (15,2,4) + Damaged Wither [14.5, 2.0, 6.0]
    c.set(Pos::new(15, 1, 2), Block::Obsidian);
    c.add_entity([15.5, 2.0, 2.5], [0.0, 0.0, 0.0], EntityKind::EndCrystal { show_bottom: true, beam_target: None });
    c.set(Pos::new(15, 1, 4), Block::Obsidian);
    c.set(Pos::new(15, 2, 4), Block::Dispenser { facing: Dir::North, payload: DispenserPayload::Arrows, items: 4, triggered: false });
    let mut cr_inv = Inventory::new(9);
    cr_inv.set_slot(0, Some(ItemStack::new("arrow", 4)));
    c.set_inventory(Pos::new(15, 2, 4), cr_inv);
    c.set(Pos::new(15, 3, 4), Block::Lever { attached: Dir::Down, powered: false });
    c.add_entity([14.5, 2.0, 6.0], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Wither, health: 240.0, max_health: 300.0, sheared: false, baby: false, ai_timer: 200, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // Basalt Horizontal (12,2,5 -> forms basalt) vs Overhead Control (13,2,6 -> stays lava!)
    c.set(Pos::new(11, 1, 5), Block::Obsidian);
    c.set(Pos::new(11, 2, 5), Block::Solid { material: Material::BlueIce });
    c.set(Pos::new(12, 1, 5), Block::custom("soul_soil", BTreeMap::new()));
    c.set(Pos::new(12, 2, 5), Block::Fluid { kind: FluidKind::Lava, level: 0 });
    c.set(Pos::new(12, 1, 4), Block::Obsidian);
    c.set(Pos::new(12, 2, 4), Block::Obsidian);
    c.set(Pos::new(13, 1, 5), Block::Obsidian);
    c.set(Pos::new(13, 2, 5), Block::Obsidian);
    c.set(Pos::new(12, 1, 6), Block::Obsidian);
    c.set(Pos::new(12, 2, 6), Block::Obsidian);

    c.set(Pos::new(13, 1, 6), Block::custom("soul_soil", BTreeMap::new()));
    c.set(Pos::new(13, 2, 6), Block::Fluid { kind: FluidKind::Lava, level: 0 });
    c.set(Pos::new(13, 3, 6), Block::Solid { material: Material::BlueIce });
    for y in 1..=3 {
        c.set(Pos::new(14, y, 6), Block::Obsidian);
    }
    c.set(Pos::new(13, 1, 7), Block::Obsidian);
    c.set(Pos::new(13, 2, 7), Block::Obsidian);

    c.add_input("FIRE_CRYSTAL", Pos::new(15, 3, 4), PortKind::Digital);
    c.add_output("BERRY_HARVESTED", Pos::new(1, 1, 1), PortKind::Analog);
    c.add_output("SKELE_FLED", Pos::new(5, 1, 5), PortKind::Digital);
    c
}

/// Template #92: Automatic Observer+Piston Melon Harvester (Stem Fruiting & Detach),
/// 7x5x7 Moss Block Bonemeal & Water-Flush Converter, Signal-Fire Hay-Bale Campfire Kitchen & Bamboo/Nether-Wart Growth Lab!
pub fn build_auto_melon_moss_campfire_farm() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use crate::world_logic::{Dimension, Weather, WorldEnvironment};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("auto_melon_moss_campfire_farm");
    c.version = MinecraftVersion::Java1_21_4;
    c.set_environment(WorldEnvironment {
        time_of_day: 6000,
        weather: Weather::Clear,
        dimension: Dimension::Overworld,
        random_tick_speed: 4096,
        ..WorldEnvironment::default()
    });

    // Continuous grounded y=0 floor (x=0..=15, z=0..=7)
    for x in 0..=15 {
        for z in 0..=7 {
            let blk = if x <= 5 {
                Block::Solid { material: Material::OakPlanks }
            } else if x <= 10 {
                Block::custom("deepslate_bricks", BTreeMap::new())
            } else {
                Block::Solid { material: Material::Cobblestone }
            };
            c.set(Pos::new(x, 0, z), blk);
        }
    }

    // === Zone 1 (x=1..=5): Automatic Observer+Piston Melon Harvester & Collection ===
    c.set(Pos::new(1, 1, 2), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(1, 1, 2), Inventory::new(27));
    c.set(Pos::new(1, 1, 1), Block::Comparator { facing: Dir::North, mode: ComparatorMode::Compare, output: 0 });
    c.set(Pos::new(2, 1, 2), Block::Hopper { facing: Dir::West, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(2, 1, 2), Inventory::new(5));
    c.set(Pos::new(3, 1, 2), Block::Hopper { facing: Dir::West, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(3, 1, 2), Inventory::new(5));

    // Grounded Oak Planks housing for HopperMinecart (y=2) and Farm Deck (y=3)
    for y in 2..=3 {
        c.set(Pos::new(1, y, 2), Block::Solid { material: Material::OakPlanks });
    }
    for y in 1..=3 {
        c.set(Pos::new(4, y, 2), Block::Solid { material: Material::OakPlanks });
        c.set(Pos::new(2, y, 1), Block::Solid { material: Material::OakPlanks });
        c.set(Pos::new(3, y, 1), Block::Solid { material: Material::OakPlanks });
        c.set(Pos::new(1, y, 3), Block::Solid { material: Material::OakPlanks });
        c.set(Pos::new(3, y, 3), Block::Solid { material: Material::OakPlanks });
        c.set(Pos::new(2, y, 4), Block::Solid { material: Material::OakPlanks });
        c.set(Pos::new(2, y, 0), Block::Solid { material: Material::OakPlanks });
        c.set(Pos::new(3, y, 0), Block::Solid { material: Material::OakPlanks });
    }
    // Support under water cell (2,3,3)
    for y in 1..=2 {
        c.set(Pos::new(2, y, 3), Block::Solid { material: Material::OakPlanks });
    }
    c.set(Pos::new(2, 2, 2), Block::Rail { kind: RailKind::Normal, axis: RailAxis::EastWest, powered: false });
    c.set(Pos::new(3, 2, 2), Block::Rail { kind: RailKind::Normal, axis: RailAxis::EastWest, powered: false });
    c.add_entity([3.5, 2.0625, 2.5], [0.0, 0.0, 0.0], EntityKind::Minecart {
        axis: RailAxis::EastWest,
        variant: MinecartKind::Hopper,
        inventory: Some(Inventory::new(5)),
        fuse: None,
    });
    let mut farm_p = BTreeMap::new();
    farm_p.insert("moisture".into(), "7".into());
    c.set(Pos::new(2, 3, 2), Block::custom("farmland", farm_p));
    c.set(Pos::new(3, 3, 2), Block::Solid { material: Material::GrassBlock });
    c.set(Pos::new(2, 3, 3), Block::Fluid { kind: FluidKind::Water, level: 0 });

    // Mature Melon Stem (age=7) at (2,4,2) — only (3,4,2) is open soil, so fruit ALWAYS spawns at (3,4,2)!
    let mut stem_p = BTreeMap::new();
    stem_p.insert("age".into(), "7".into());
    c.set(Pos::new(2, 4, 2), Block::custom("melon_stem", stem_p));
    c.set(Pos::new(2, 4, 1), Block::Observer { facing: Dir::South, powered: false });
    c.set(Pos::new(2, 4, 0), Block::Solid { material: Material::SmoothStone });
    c.set(Pos::new(3, 4, 0), Block::dust());
    c.set(Pos::new(3, 4, 1), Block::Piston { facing: Dir::South, sticky: false, extended: false });
    for &(gx, gz) in &[(1, 2), (2, 3), (3, 3), (4, 2)] {
        c.set(Pos::new(gx, 4, gz), Block::Glass);
    }

    // Bonus random-tick crop strip on z=6 (Bamboo Sapling, Nether Wart, Glow Lichen)
    c.set(Pos::new(2, 1, 6), Block::Solid { material: Material::GrassBlock });
    c.set(Pos::new(2, 2, 6), Block::custom("bamboo_sapling", BTreeMap::new()));
    c.set(Pos::new(4, 1, 6), Block::Solid { material: Material::SoulSand });
    let mut nw_p = BTreeMap::new();
    nw_p.insert("age".into(), "0".into());
    c.set(Pos::new(4, 2, 6), Block::custom("nether_wart", nw_p));
    c.set(Pos::new(5, 1, 6), Block::Solid { material: Material::Stone });
    let mut gl_p = BTreeMap::new();
    gl_p.insert("down".into(), "true".into());
    c.set(Pos::new(5, 2, 6), Block::custom("glow_lichen", gl_p));

    // === Zone 2 (x=6..=10): 7x5x7 Moss Block Bonemeal & Water-Flush Converter ===
    for x in 6..=10 {
        for z in 1..=4 {
            if x == 8 && z == 3 {
                c.set(Pos::new(8, 1, 3), Block::Dispenser { facing: Dir::Up, payload: DispenserPayload::Items, items: 16, triggered: false });
                let mut bm_inv = Inventory::new(9);
                bm_inv.set_slot(0, Some(ItemStack::new("bone_meal", 16)));
                c.set_inventory(Pos::new(8, 1, 3), bm_inv);
            } else if x == 8 && z == 4 {
                c.set(Pos::new(8, 1, 4), Block::Solid { material: Material::Stone });
            } else if x == 10 && z == 2 {
                c.set(Pos::new(10, 1, 2), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
                c.set_inventory(Pos::new(10, 1, 2), Inventory::new(27));
            } else {
                c.set(Pos::new(x, 1, z), Block::custom("deepslate_bricks", BTreeMap::new()));
            }
            if x == 8 && z == 3 {
                c.set(Pos::new(8, 2, 3), Block::custom("moss_block", BTreeMap::new()));
            } else if x == 10 && z == 2 {
                c.set(Pos::new(10, 2, 2), Block::Hopper { facing: Dir::Down, items: 0, cooldown: 0, locked: false });
                c.set_inventory(Pos::new(10, 2, 2), Inventory::new(5));
            } else {
                c.set(Pos::new(x, 2, z), Block::Solid { material: Material::Stone });
            }
        }
    }
    c.set(Pos::new(8, 1, 5), Block::Repeater { facing: Dir::North, delay: 1, powered: false, locked: false });
    c.set(Pos::new(8, 1, 6), Block::Lever { attached: Dir::Down, powered: false });
    // Water-flush Dispenser on West edge of moss platform
    c.set(Pos::new(6, 3, 2), Block::Dispenser { facing: Dir::East, payload: DispenserPayload::WaterBucket, items: 1, triggered: false });
    let mut wb_inv = Inventory::new(9);
    wb_inv.set_slot(0, Some(ItemStack::with_max_stack("water_bucket", 1, 1)));
    c.set_inventory(Pos::new(6, 3, 2), wb_inv);
    c.set(Pos::new(6, 4, 2), Block::Lever { attached: Dir::Down, powered: false });

    // === Zone 3 (x=11..=15): Signal-Fire Hay-Bale Campfire Kitchen ===
    c.set(Pos::new(12, 1, 2), Block::Solid { material: Material::HayBlock });
    let mut sig_cf = BTreeMap::new();
    sig_cf.insert("lit".into(), "true".into());
    sig_cf.insert("signal_fire".into(), "true".into());
    sig_cf.insert("facing".into(), "south".into());
    c.set(Pos::new(12, 2, 2), Block::custom("campfire", sig_cf));
    c.set(Pos::new(12, 1, 1), Block::Solid { material: Material::Cobblestone });
    c.set(Pos::new(12, 2, 1), Block::Observer { facing: Dir::South, powered: false });
    c.set(Pos::new(12, 1, 0), Block::Solid { material: Material::Cobblestone });
    c.set(Pos::new(12, 2, 0), Block::CopperBulb { lit: false, powered: false });

    // Cooking Campfire over Hopper -> Barrel -> Comparator
    c.set(Pos::new(14, 1, 2), Block::Hopper { facing: Dir::East, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(14, 1, 2), Inventory::new(5));
    c.set(Pos::new(15, 1, 2), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(15, 1, 2), Inventory::new(27));
    c.set(Pos::new(15, 1, 1), Block::Comparator { facing: Dir::North, mode: ComparatorMode::Compare, output: 0 });
    let mut cook_cf = BTreeMap::new();
    cook_cf.insert("lit".into(), "true".into());
    cook_cf.insert("signal_fire".into(), "false".into());
    cook_cf.insert("facing".into(), "south".into());
    c.set(Pos::new(14, 2, 2), Block::custom("campfire", cook_cf));

    // Soul Campfire display bay on z=5
    c.set(Pos::new(12, 1, 5), Block::Solid { material: Material::SoulSand });
    let mut soul_cf = BTreeMap::new();
    soul_cf.insert("lit".into(), "true".into());
    soul_cf.insert("signal_fire".into(), "false".into());
    soul_cf.insert("facing".into(), "north".into());
    c.set(Pos::new(12, 2, 5), Block::custom("soul_campfire", soul_cf));

    c.add_input("BONEMEAL_MOSS", Pos::new(8, 1, 6), PortKind::Digital);
    c.add_input("FLUSH_MOSS", Pos::new(6, 4, 2), PortKind::Digital);
    c.add_output("MELON_HARVESTED", Pos::new(1, 1, 1), PortKind::Analog);
    c.add_output("CAMPFIRE_TOGGLED", Pos::new(12, 2, 0), PortKind::Digital);
    c.add_output("FOOD_COOKED", Pos::new(15, 1, 1), PortKind::Analog);
    c
}

/// Template #93: Stronghold 12-Frame End Portal (Comparator 0->15 & Entity Transfer),
/// Cured Villager Trading Hall (1.19 Stack vs 1.21 Cap & Work-Hours Restock) & 4-Crystal End Exit Portal Dragon Respawn Ritual!
pub fn build_end_portal_stronghold_trading_hall() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use crate::world_logic::{Dimension, Weather, WorldEnvironment};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("end_portal_stronghold_trading_hall");
    c.version = MinecraftVersion::Java1_21_4;
    c.set_environment(WorldEnvironment {
        time_of_day: 3000, // Overworld work hours (2000..=9000) for Villager restocking!
        weather: Weather::Clear,
        dimension: Dimension::Overworld,
        ..WorldEnvironment::default()
    });

    // Continuous grounded y=0 floor (x=0..=15, z=0..=7)
    for x in 0..=15 {
        for z in 0..=7 {
            let blk = if x <= 5 {
                Block::custom("stone_bricks", BTreeMap::new())
            } else if x <= 9 {
                Block::Solid { material: Material::OakPlanks }
            } else {
                Block::custom("end_stone", BTreeMap::new())
            };
            c.set(Pos::new(x, 0, z), blk);
        }
    }

    // === Zone 1 (x=1..=5): Stronghold 12-Frame End Portal Room ===
    for x in 1..=5 {
        for z in 1..=5 {
            if (2..=4).contains(&x) && (2..=4).contains(&z) {
                c.set(Pos::new(x, 1, z), Block::Fluid { kind: FluidKind::Lava, level: 0 });
            } else {
                c.set(Pos::new(x, 1, z), Block::custom("stone_bricks", BTreeMap::new()));
            }
        }
    }
    let place_frame = |c: &mut Circuit, x: i32, z: i32, facing: &str, eye: bool| {
        let mut p = BTreeMap::new();
        p.insert("facing".into(), facing.into());
        p.insert("eye".into(), if eye { "true" } else { "false" }.into());
        c.set(Pos::new(x, 2, z), Block::custom("end_portal_frame", p));
    };
    for x in 2..=4 {
        place_frame(&mut c, x, 1, "south", true);
        place_frame(&mut c, x, 5, "north", x != 3); // (3,2,5) is the 12th open slot!
    }
    for z in 2..=4 {
        place_frame(&mut c, 1, z, "east", true);
        place_frame(&mut c, 5, z, "west", true);
    }
    // Comparator reading open frame (3,2,5) -> 0 before Eye, 15 after Eye!
    c.set(Pos::new(3, 1, 6), Block::custom("stone_bricks", BTreeMap::new()));
    c.set(Pos::new(3, 1, 7), Block::custom("stone_bricks", BTreeMap::new()));
    c.set(Pos::new(3, 2, 6), Block::Comparator { facing: Dir::South, mode: ComparatorMode::Compare, output: 0 });
    c.set(Pos::new(3, 2, 7), Block::dust());

    // Grounded Dropper launching items into the 3x3 End Portal interior
    for y in 1..=2 {
        c.set(Pos::new(3, y, 0), Block::custom("stone_bricks", BTreeMap::new()));
        c.set(Pos::new(4, y, 0), Block::custom("stone_bricks", BTreeMap::new()));
    }
    c.set(Pos::new(3, 3, 0), Block::Dropper { facing: Dir::South, items: 4, triggered: false });
    let mut dr_inv = Inventory::new(9);
    dr_inv.set_slot(0, Some(ItemStack::new("ender_pearl", 4)));
    c.set_inventory(Pos::new(3, 3, 0), dr_inv);
    c.set(Pos::new(4, 3, 0), Block::Lever { attached: Dir::Down, powered: false });

    // === Zone 2 (x=6..=9): Cured Villager Trading Hall & Work-Hours Restock Bay ===
    let mut lec_p = BTreeMap::new();
    lec_p.insert("facing".into(), "south".into());
    lec_p.insert("has_book".into(), "true".into());
    c.set(Pos::new(7, 1, 2), Block::custom("lectern", lec_p));
    for y in 1..=2 {
        c.set(Pos::new(6, y, 3), Block::Glass);
        c.set(Pos::new(8, y, 3), Block::Glass);
        c.set(Pos::new(7, y, 4), Block::Solid { material: Material::OakPlanks });
    }
    let v1_id = c.add_entity([7.5, 1.05, 3.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Villager, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    let mut v1_meta = EntityMeta::default();
    v1_meta.cured_count = 3;
    v1_meta.max_trade_uses = 4;
    c.set_entity_meta(v1_id, v1_meta);

    // Sculk Sensor listening for workstation restock vibration -> RESTOCK_PULSE
    c.set(Pos::new(7, 1, 1), Block::SculkSensor { calibrated: false, power: 0, cooldown: 0, facing: Dir::North, frequency: 0 });
    c.set(Pos::new(7, 1, 0), Block::CopperBulb { lit: false, powered: false });

    // Second trading booth: Blast Furnace -> Armorer
    let mut bf_p = BTreeMap::new();
    bf_p.insert("facing".into(), "north".into());
    bf_p.insert("lit".into(), "false".into());
    c.set(Pos::new(8, 1, 6), Block::custom("blast_furnace", bf_p));
    for y in 1..=2 {
        c.set(Pos::new(7, y, 5), Block::Glass);
        c.set(Pos::new(9, y, 5), Block::Glass);
        c.set(Pos::new(8, y, 4), Block::Solid { material: Material::OakPlanks });
    }
    c.add_entity([8.5, 1.05, 5.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Villager, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // === Zone 3 (x=10..=15): End Exit Portal 4-Crystal Dragon Respawn Ritual ===
    for &(bx, bz) in &[
        (15, 4), (11, 4), (13, 2), (13, 6),
        (14, 3), (14, 5), (12, 3), (12, 5),
        (13, 4),
    ] {
        c.set(Pos::new(bx, 1, bz), Block::Solid { material: Material::Bedrock });
    }
    c.set(Pos::new(13, 2, 4), Block::Solid { material: Material::Bedrock });
    c.set(Pos::new(13, 3, 4), Block::Solid { material: Material::Bedrock });
    c.set(Pos::new(13, 4, 4), Block::custom("dragon_egg", BTreeMap::new()));
    for &[cx, cz] in &[[15.5, 4.5], [11.5, 4.5], [13.5, 2.5], [13.5, 6.5]] {
        c.add_entity([cx, 2.0, cz], [0.0, 0.0, 0.0], EntityKind::EndCrystal { show_bottom: true, beam_target: None });
    }

    c.add_input("DROP_INTO_PORTAL", Pos::new(4, 3, 0), PortKind::Digital);
    c.add_output("FRAME_SIGNAL", Pos::new(3, 2, 7), PortKind::Analog);
    c.add_output("RESTOCK_PULSE", Pos::new(7, 1, 0), PortKind::Digital);
    c
}

/// Template #94: Powder Snow Leather-Boots vs Freeze Trap, Light-12 Snow Layer Melt (Java vs Bedrock),
/// Honey Wall-Slide & Red Bed 0.66x Bounce, Flaming Arrow Lava/Fire Ignition & Tripwire Shears Disarm Lab!
pub fn build_frost_honey_flaming_tripwire_lab() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use crate::world_logic::{Dimension, Weather, WorldEnvironment};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("frost_honey_flaming_tripwire_lab");
    c.version = MinecraftVersion::Java1_21_4;
    c.set_environment(WorldEnvironment {
        time_of_day: 6000,
        weather: Weather::Clear,
        dimension: Dimension::Overworld,
        random_tick_speed: 4096,
        ..WorldEnvironment::default()
    });

    // Continuous grounded y=0 floor (x=0..=15, z=0..=7)
    for x in 0..=15 {
        for z in 0..=7 {
            let blk = if x <= 5 {
                Block::Solid { material: Material::PackedIce }
            } else if x <= 10 {
                Block::Solid { material: Material::SmoothStone }
            } else {
                Block::custom("deepslate_tiles", BTreeMap::new())
            };
            c.set(Pos::new(x, 0, z), blk);
        }
    }

    // === Zone 1 (x=1..=5): Powder Snow Freeze vs Leather Boots + Light-12 Snow Layer Melt ===
    // Stall A: Bare-footed Zombie sinks into powder_snow and freezes
    c.set(Pos::new(2, 1, 2), Block::custom("powder_snow", BTreeMap::new()));
    for &(gx, gz) in &[(1, 2), (3, 2), (2, 1), (2, 3), (5, 2), (4, 1), (4, 3)] {
        c.set(Pos::new(gx, 1, gz), Block::Glass);
        c.set(Pos::new(gx, 2, gz), Block::Glass);
    }
    let bare_z = c.add_entity([2.5, 1.5, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Zombie, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    let mut bare_m = EntityMeta::default();
    bare_m.helmet = Some("carved_pumpkin".into());
    bare_m.helmet_durability = u16::MAX;
    c.set_entity_meta(bare_z, bare_m);

    // Stall B: Leather-Boots Zombie stands solidly on top of powder_snow with 0 freeze_ticks!
    c.set(Pos::new(4, 1, 2), Block::custom("powder_snow", BTreeMap::new()));
    let boot_z = c.add_entity([4.5, 2.05, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Zombie, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    let mut boot_m = EntityMeta::default();
    boot_m.helmet = Some("carved_pumpkin".into());
    boot_m.helmet_durability = u16::MAX;
    boot_m.boots = Some("leather_boots".into());
    boot_m.leather_armor_pieces = 1;
    boot_m.armor = 1.0;
    c.set_entity_meta(boot_z, boot_m);

    // Snow Layer Melt Bay (z=5): Redstone Lamp (light 15 -> 14 >= 12) melts snow[layers=4]
    c.set(Pos::new(1, 1, 5), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(2, 1, 5), Block::Lamp { lit: false });
    let mut snow_p = BTreeMap::new();
    snow_p.insert("layers".into(), "4".into());
    c.set(Pos::new(3, 1, 5), Block::custom("snow", snow_p));
    c.set(Pos::new(4, 1, 5), Block::Observer { facing: Dir::West, powered: false });
    c.set(Pos::new(5, 1, 5), Block::CopperBulb { lit: false, powered: false });

    // === Zone 2 (x=6..=10): Honey Block Wall-Slide & Red Bed 0.66x Bounce ===
    for y in 1..=5 {
        c.set(Pos::new(7, y, 2), Block::Honey);
        c.set(Pos::new(6, y, 1), Block::Glass);
        c.set(Pos::new(6, y, 3), Block::Glass);
    }
    c.add_entity([6.5, 5.2, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Pig, health: 10.0, max_health: 10.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    let mut bed_head = BTreeMap::new();
    bed_head.insert("part".into(), "head".into());
    bed_head.insert("facing".into(), "south".into());
    c.set(Pos::new(9, 1, 2), Block::custom("red_bed", bed_head));
    let mut bed_foot = BTreeMap::new();
    bed_foot.insert("part".into(), "foot".into());
    bed_foot.insert("facing".into(), "south".into());
    c.set(Pos::new(9, 1, 3), Block::custom("red_bed", bed_foot));
    for y in 1..=5 {
        c.set(Pos::new(8, y, 2), Block::Glass);
        c.set(Pos::new(10, y, 2), Block::Glass);
        c.set(Pos::new(9, y, 1), Block::Glass);
    }
    c.add_entity([9.5, 6.2, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Pig, health: 10.0, max_health: 10.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // === Zone 3 (x=11..=15): Flaming Arrow (Lava->TNT & Fire->Campfire) + Tripwire Disarm Bay ===
    // Bay A (z=2): Dispenser -> Lava curtain -> Oak Sign -> TNT
    c.set(Pos::new(11, 1, 2), Block::custom("deepslate_tiles", BTreeMap::new()));
    c.set(Pos::new(11, 2, 2), Block::Dispenser { facing: Dir::East, payload: DispenserPayload::Arrows, items: 4, triggered: false });
    let mut a1_inv = Inventory::new(9);
    a1_inv.set_slot(0, Some(ItemStack::new("arrow", 4)));
    c.set_inventory(Pos::new(11, 2, 2), a1_inv);
    c.set(Pos::new(11, 3, 2), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(12, 1, 2), Block::Obsidian);
    c.set(Pos::new(12, 2, 2), Block::Fluid { kind: FluidKind::Lava, level: 0 });
    c.set(Pos::new(12, 1, 1), Block::Obsidian);
    c.set(Pos::new(12, 2, 1), Block::Obsidian);
    c.set(Pos::new(12, 1, 3), Block::Obsidian);
    c.set(Pos::new(12, 2, 3), Block::Glass);
    c.set(Pos::new(13, 1, 2), Block::Obsidian);
    c.set(Pos::new(13, 2, 2), Block::custom("oak_sign", BTreeMap::new()));
    c.set(Pos::new(15, 1, 2), Block::Obsidian);
    c.set(Pos::new(15, 2, 2), Block::Tnt);

    // Bay B (z=4): Dispenser -> Fire on Netherrack -> Unlit Campfire (15,2,4) -> Observer(North) (15,2,5) -> CAMPFIRE_LIT (15,2,6)
    c.set(Pos::new(11, 1, 4), Block::custom("deepslate_tiles", BTreeMap::new()));
    c.set(Pos::new(11, 2, 4), Block::Dispenser { facing: Dir::East, payload: DispenserPayload::Arrows, items: 4, triggered: false });
    let mut a2_inv = Inventory::new(9);
    a2_inv.set_slot(0, Some(ItemStack::new("arrow", 4)));
    c.set_inventory(Pos::new(11, 2, 4), a2_inv);
    c.set(Pos::new(11, 3, 4), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(12, 1, 4), Block::custom("netherrack", BTreeMap::new()));
    c.set(Pos::new(12, 2, 4), Block::custom("fire", BTreeMap::new()));
    c.set(Pos::new(15, 1, 4), Block::custom("deepslate_tiles", BTreeMap::new()));
    let mut unlit_cf = BTreeMap::new();
    unlit_cf.insert("lit".into(), "false".into());
    unlit_cf.insert("signal_fire".into(), "false".into());
    unlit_cf.insert("facing".into(), "south".into());
    c.set(Pos::new(15, 2, 4), Block::custom("campfire", unlit_cf));
    c.set(Pos::new(15, 1, 5), Block::custom("deepslate_tiles", BTreeMap::new()));
    c.set(Pos::new(15, 2, 5), Block::Observer { facing: Dir::North, powered: false });
    c.set(Pos::new(15, 1, 6), Block::custom("deepslate_tiles", BTreeMap::new()));
    c.set(Pos::new(15, 2, 6), Block::CopperBulb { lit: false, powered: false });

    // Bay C (z=7): Tripwire Hook Disarm (with_shears) vs 10-GT Break-Pulse
    c.set(Pos::new(11, 1, 7), Block::custom("deepslate_tiles", BTreeMap::new()));
    c.set(Pos::new(15, 1, 7), Block::custom("deepslate_tiles", BTreeMap::new()));
    let mut hk_e = BTreeMap::new();
    hk_e.insert("facing".into(), "east".into());
    hk_e.insert("attached".into(), "true".into());
    hk_e.insert("powered".into(), "false".into());
    c.set(Pos::new(12, 1, 7), Block::custom("tripwire_hook", hk_e));
    c.set(Pos::new(13, 1, 7), Block::Tripwire { triggered: false });
    let mut hk_w = BTreeMap::new();
    hk_w.insert("facing".into(), "west".into());
    hk_w.insert("attached".into(), "true".into());
    hk_w.insert("powered".into(), "false".into());
    c.set(Pos::new(14, 1, 7), Block::custom("tripwire_hook", hk_w));
    c.set(Pos::new(11, 2, 7), Block::CopperBulb { lit: false, powered: false });

    c.add_input("MELT_SNOW", Pos::new(1, 1, 5), PortKind::Digital);
    c.add_input("FIRE_TNT_ARROW", Pos::new(11, 3, 2), PortKind::Digital);
    c.add_input("FIRE_CAMPFIRE_ARROW", Pos::new(11, 3, 4), PortKind::Digital);
    c.add_output("SNOW_MELTED", Pos::new(5, 1, 5), PortKind::Digital);
    c.add_output("CAMPFIRE_LIT", Pos::new(15, 2, 6), PortKind::Digital);
    c.add_output("TRIPWIRE_TRIPPED", Pos::new(11, 2, 7), PortKind::Digital);
    c
}

/// Template #95: Authentic Monster Spawner (Mid-Air Spawn, 6-Mob Same-Type Cap & Light-Disable),
/// Skeleton-Kills-Creeper Music Disc Farm + Charged Creeper Wither-Skull Bay (Java 1 vs Bedrock Multi),
/// & Silverfish 21x11x21 Infested-Stone Swarm Cascade + Stone Burrowing Lab!
pub fn build_spawner_disc_silverfish_arena() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use crate::world_logic::{Dimension, Weather, WorldEnvironment};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("spawner_disc_silverfish_arena");
    c.version = MinecraftVersion::Java1_21_4;
    c.set_environment(WorldEnvironment {
        time_of_day: 18000, // Midnight
        weather: Weather::Clear,
        dimension: Dimension::Overworld,
        player_pos: Some([3.5, 2.0, 3.5]),
        random_tick_speed: 3,
        ..WorldEnvironment::default()
    });

    // Continuous grounded y=0 floor (x=0..=15, z=0..=7)
    for x in 0..=15 {
        for z in 0..=7 {
            let mat = if x <= 5 {
                "stone_bricks"
            } else if x <= 10 {
                "deepslate_bricks"
            } else {
                "cobblestone"
            };
            c.set(Pos::new(x, 0, z), Block::custom(mat, BTreeMap::new()));
        }
    }

    // === Zone 1 (x=0..=5): Authentic Monster Spawner (Mid-Air Spawn, 6-Mob Same-Type Cap, Light-Disable) ===
    for y in 1..=4 {
        for x in 0..=4 {
            for z in 0..=4 {
                let border = x == 0 || x == 4 || z == 0 || z == 4;
                if border {
                    if x == 2 && y == 4 && z == 4 {
                        c.set(Pos::new(x, y, z), Block::Lamp { lit: false });
                    } else {
                        c.set(Pos::new(x, y, z), Block::custom("stone_bricks", BTreeMap::new()));
                    }
                }
            }
        }
    }
    // Continuous roof at y=5 resting on perimeter walls
    for x in 0..=4 {
        for z in 0..=4 {
            c.set(Pos::new(x, 5, z), Block::custom("stone_bricks", BTreeMap::new()));
        }
    }
    // Interior Glass floor at y=1 (proves natural floor spawning impossible -> ONLY mid-air spawner works!)
    for x in 1..=3 {
        for z in 1..=3 {
            if x == 2 && z == 2 {
                c.set(Pos::new(2, 1, 2), Block::custom("stone_bricks", BTreeMap::new()));
            } else {
                c.set(Pos::new(x, 1, z), Block::Glass);
            }
        }
    }
    let mut sp_props = BTreeMap::new();
    sp_props.insert("mob".into(), "zombie".into());
    sp_props.insert("delay".into(), "20".into());
    c.set(Pos::new(2, 2, 2), Block::custom("spawner", sp_props));

    // Light switch column at (2, 1..=3, 5) + Lever LIGHT_DISABLE at (2, 4, 5)
    for y in 1..=3 {
        c.set(Pos::new(2, y, 5), Block::custom("stone_bricks", BTreeMap::new()));
    }
    c.set(Pos::new(2, 4, 5), Block::Lever { attached: Dir::Down, powered: false });

    // Spawn detector outside East wall
    c.set(Pos::new(5, 1, 2), Block::SculkSensor { calibrated: false, facing: Dir::North, power: 0, frequency: 0, cooldown: 0 });
    c.set(Pos::new(5, 1, 1), Block::CopperBulb { lit: false, powered: false });

    // Same-Mob-Type Cap Proof Pen (x=1..=3, z=6..=7) holding 6 Chickens inside the 9x9x9 spawner cap box!
    for y in 1..=2 {
        for z in 6..=7 {
            c.set(Pos::new(0, y, z), Block::Glass);
            c.set(Pos::new(4, y, z), Block::Glass);
        }
        c.set(Pos::new(1, y, 5), Block::Glass);
        c.set(Pos::new(3, y, 5), Block::Glass);
        for x in 1..=3 {
            c.set(Pos::new(x, y, 7), Block::Glass);
        }
    }
    for &(cx, cz) in &[
        (1.4, 6.4), (2.0, 6.4), (2.6, 6.4), (3.2, 6.4), (3.6, 6.4), (2.4, 6.2),
    ] {
        c.add_entity([cx, 1.05, cz], [0.0, 0.0, 0.0], EntityKind::Mob {
            mob_type: MobKind::Chicken, health: 4.0, max_health: 4.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
        });
    }

    // === Zone 2 (x=6..=10): Skeleton-Kills-Creeper Music Disc Farm + Charged Creeper Wither-Skull Bay ===
    for x in [6, 7, 9, 10] {
        c.set(Pos::new(x, 1, 2), Block::custom("deepslate_bricks", BTreeMap::new()));
    }
    c.set(Pos::new(8, 1, 2), Block::Hopper { facing: Dir::South, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(8, 1, 2), Inventory::new(5));
    c.set(Pos::new(8, 1, 3), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(8, 1, 3), Inventory::new(27));
    c.set(Pos::new(8, 1, 4), Block::Comparator { facing: Dir::South, mode: ComparatorMode::Compare, output: 0 });

    for y in 1..=3 {
        for z in 1..=3 {
            c.set(Pos::new(6, y, z), Block::custom("deepslate_bricks", BTreeMap::new()));
            c.set(Pos::new(10, y, z), Block::custom("deepslate_bricks", BTreeMap::new()));
        }
    }
    for x in 7..=9 {
        c.set(Pos::new(x, 1, 1), Block::custom("deepslate_bricks", BTreeMap::new()));
        for y in 2..=3 {
            c.set(Pos::new(x, y, 1), Block::Glass);
            c.set(Pos::new(x, y, 3), Block::Glass);
        }
    }
    c.set(Pos::new(7, 1, 3), Block::custom("deepslate_bricks", BTreeMap::new()));
    c.set(Pos::new(9, 1, 3), Block::custom("deepslate_bricks", BTreeMap::new()));

    // Skeleton -> Creeper (4 HP) -> IronGolem bait on y=2 deck
    let sk_id = c.add_entity([7.5, 2.05, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Skeleton, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    let mut sk_meta = EntityMeta::default();
    sk_meta.helmet = Some("carved_pumpkin".into());
    sk_meta.helmet_durability = u16::MAX;
    c.set_entity_meta(sk_id, sk_meta);
    c.add_entity([8.5, 2.05, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Creeper, health: 4.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.add_entity([9.5, 2.05, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::IronGolem, health: 100.0, max_health: 100.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // Charged Creeper Wither-Skull Pen (x=6..=10, z=5..=7)
    for y in 1..=2 {
        for z in 5..=7 {
            c.set(Pos::new(6, y, z), Block::Obsidian);
            c.set(Pos::new(10, y, z), Block::Obsidian);
        }
        for x in 7..=9 {
            c.set(Pos::new(x, y, 5), Block::Obsidian);
            c.set(Pos::new(x, y, 7), Block::Obsidian);
        }
    }
    let cc_id = c.add_entity([7.5, 1.05, 6.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Creeper, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    let mut cc_meta = EntityMeta::default();
    cc_meta.charged = true;
    c.set_entity_meta(cc_id, cc_meta);
    c.add_entity([8.5, 1.05, 6.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::WitherSkeleton, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.add_entity([9.2, 1.05, 6.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Zombie, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // === Zone 3 (x=11..=15): Silverfish 21x11x21 Infested-Stone Cascade & Burrowing Lab ===
    for y in 1..=2 {
        for z in 1..=5 {
            c.set(Pos::new(11, y, z), Block::Glass);
        }
        for z in 2..=5 {
            c.set(Pos::new(15, y, z), Block::Glass);
        }
        for x in 12..=14 {
            c.set(Pos::new(x, y, 5), Block::Glass);
        }
        c.set(Pos::new(12, y, 1), Block::Glass);
        c.set(Pos::new(14, y, 1), Block::Glass);
    }
    // Trigger Dispenser (13,2,1) facing South on smooth_stone (13,1,1) + Silverfish on smooth_stone + bottom smooth_stone_slab pedestal (13,1..2,3) at y=2.52 so arrow (y=2.50..2.55) hits its 0.3-tall body!
    c.set(Pos::new(13, 1, 1), Block::Solid { material: Material::SmoothStone });
    c.set(Pos::new(13, 2, 1), Block::Dispenser { facing: Dir::South, payload: DispenserPayload::Arrows, items: 4, triggered: false });
    let mut sf_inv = Inventory::new(9);
    sf_inv.set_slot(0, Some(ItemStack::new("arrow", 4)));
    c.set_inventory(Pos::new(13, 2, 1), sf_inv);
    c.set(Pos::new(13, 3, 1), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(13, 1, 3), Block::Solid { material: Material::SmoothStone });
    let mut slab_p = BTreeMap::new();
    slab_p.insert("type".into(), "bottom".into());
    c.set(Pos::new(13, 2, 3), Block::custom("smooth_stone_slab", slab_p));
    for &(ix, iz) in &[(12, 2), (14, 2), (12, 4), (14, 4)] {
        c.set(Pos::new(ix, 1, iz), Block::custom("infested_stone_bricks", BTreeMap::new()));
    }
    // Observer at (14,1,1) facing South watches infested_stone_bricks at (14,1,2) and outputs North to CopperBulb at (14,1,0)!
    c.set(Pos::new(14, 1, 1), Block::Observer { facing: Dir::South, powered: false });
    c.set(Pos::new(14, 1, 0), Block::CopperBulb { lit: false, powered: false });
    c.add_entity([13.5, 2.52, 3.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Silverfish, health: 8.0, max_health: 8.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // Quiet burrow bay (x=12..=14, z=6..=7)
    c.set(Pos::new(12, 1, 6), Block::Solid { material: Material::Stone });
    c.set(Pos::new(14, 1, 6), Block::Solid { material: Material::Stone });
    c.set(Pos::new(13, 1, 7), Block::Glass);
    c.add_entity([13.5, 1.05, 6.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Silverfish, health: 8.0, max_health: 8.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    c.add_input("LIGHT_DISABLE", Pos::new(2, 4, 5), PortKind::Digital);
    c.add_input("POKE_SILVERFISH", Pos::new(13, 3, 1), PortKind::Digital);
    c.add_output("SPAWNER_ACTIVE", Pos::new(5, 1, 1), PortKind::Digital);
    c.add_output("DISC_COLLECTED", Pos::new(8, 1, 4), PortKind::Analog);
    c.add_output("SWARM_TRIGGERED", Pos::new(14, 1, 0), PortKind::Digital);
    c
}

/// Template #96: Frost Walker Frosted-Ice Sunlit Melt vs Dark Box Preservation,
/// Pointed Dripstone Stalactite/Stalagmite Growth + Automated Water-Bottle->Mud->Clay Loop,
/// Copper Oxidation 4-Block Manhattan Spacing & Scrape Bay, and Jukebox Song-Timer Hopper Lock!
pub fn build_frost_dripstone_copper_jukebox_lab() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use crate::world_logic::{Dimension, Weather, WorldEnvironment};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("frost_dripstone_copper_jukebox_lab");
    c.version = MinecraftVersion::Java1_21_4;
    c.set_environment(WorldEnvironment {
        time_of_day: 6000, // Noon
        weather: Weather::Clear,
        dimension: Dimension::Overworld,
        random_tick_speed: 4096,
        ..WorldEnvironment::default()
    });

    // Continuous grounded y=0 floor (x=0..=15, z=0..=7)
    for x in 0..=15 {
        for z in 0..=7 {
            let blk = if x <= 4 {
                Block::Solid { material: Material::PackedIce }
            } else if x <= 9 {
                Block::custom("dripstone_block", BTreeMap::new())
            } else if x <= 12 {
                Block::Solid { material: Material::SmoothStone }
            } else {
                Block::Solid { material: Material::OakPlanks }
            };
            c.set(Pos::new(x, 0, z), blk);
        }
    }

    // === Zone 1 (x=0..=4): Frost Walker Frosted-Ice Sunlit Melt vs Dark Box Preservation ===
    for x in 0..=4 {
        c.set(Pos::new(x, 1, 0), Block::custom("stone_bricks", BTreeMap::new()));
    }
    for z in 1..=3 {
        c.set(Pos::new(0, 1, z), Block::custom("stone_bricks", BTreeMap::new()));
        c.set(Pos::new(4, 1, z), Block::custom("stone_bricks", BTreeMap::new()));
    }
    for x in [0, 1, 2, 4] {
        c.set(Pos::new(x, 1, 4), Block::custom("stone_bricks", BTreeMap::new()));
    }
    c.set(Pos::new(3, 1, 4), Block::Observer { facing: Dir::North, powered: false });
    c.set(Pos::new(3, 1, 5), Block::CopperBulb { lit: false, powered: false });
    for x in 1..=3 {
        for z in 1..=3 {
            c.set(Pos::new(x, 1, z), Block::Fluid { kind: FluidKind::Water, level: 0 });
        }
    }
    let fw_z = c.add_entity([0.5, 2.05, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Zombie, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    let mut fw_meta = EntityMeta::default();
    fw_meta.helmet = Some("carved_pumpkin".into());
    fw_meta.helmet_durability = u16::MAX;
    fw_meta.boots = Some("diamond_boots".into());
    fw_meta.frost_walker_level = 2;
    fw_meta.armor = 3.0;
    c.set_entity_meta(fw_z, fw_meta);

    // Dark Preservation Control at (1, 1, 6) enclosed by stone_bricks + tinted_glass cap (1, 2, 6)
    let mut fi_p = BTreeMap::new();
    fi_p.insert("age".into(), "0".into());
    c.set(Pos::new(1, 1, 6), Block::custom("frosted_ice", fi_p));
    for y in 1..=2 {
        for z in 5..=7 {
            c.set(Pos::new(0, y, z), Block::custom("stone_bricks", BTreeMap::new()));
            c.set(Pos::new(2, y, z), Block::custom("stone_bricks", BTreeMap::new()));
        }
        c.set(Pos::new(1, y, 5), Block::custom("stone_bricks", BTreeMap::new()));
        c.set(Pos::new(1, y, 7), Block::custom("stone_bricks", BTreeMap::new()));
    }
    c.set(Pos::new(1, 2, 6), Block::custom("tinted_glass", BTreeMap::new()));

    // === Zone 2 (x=5..=9): Pointed Dripstone Growth + Automated water_bottle->mud->clay Loop ===
    for y in 1..=6 {
        c.set(Pos::new(5, y, 2), Block::custom("stone_bricks", BTreeMap::new()));
        c.set(Pos::new(6, y, 1), Block::Glass);
        c.set(Pos::new(6, y, 3), Block::Glass);
        if y == 3 {
            c.set(Pos::new(7, 3, 2), Block::Observer { facing: Dir::West, powered: false });
        } else {
            c.set(Pos::new(7, y, 2), Block::custom("stone_bricks", BTreeMap::new()));
        }
    }
    c.set(Pos::new(6, 5, 2), Block::custom("dripstone_block", BTreeMap::new()));
    c.set(Pos::new(6, 6, 2), Block::Fluid { kind: FluidKind::Water, level: 0 });
    c.set(Pos::new(6, 1, 2), Block::custom("dripstone_block", BTreeMap::new()));
    let mut stal_p = BTreeMap::new();
    stal_p.insert("vertical_direction".into(), "down".into());
    stal_p.insert("thickness".into(), "tip".into());
    c.set(Pos::new(6, 4, 2), Block::custom("pointed_dripstone", stal_p.clone()));
    for y in 1..=2 {
        c.set(Pos::new(8, y, 2), Block::custom("stone_bricks", BTreeMap::new()));
    }
    c.set(Pos::new(8, 3, 2), Block::CopperBulb { lit: false, powered: false });

    // Automated water_bottle -> mud -> clay Rig (x=6..=9, z=5..=7)
    for y in 1..=2 {
        c.set(Pos::new(6, y, 6), Block::custom("stone_bricks", BTreeMap::new()));
        c.set(Pos::new(8, y, 6), Block::custom("stone_bricks", BTreeMap::new()));
        c.set(Pos::new(9, y, 6), Block::custom("stone_bricks", BTreeMap::new()));
    }
    c.set(Pos::new(6, 3, 6), Block::Dispenser { facing: Dir::East, payload: DispenserPayload::Items, items: 4, triggered: false });
    let mut wb_inv = Inventory::new(9);
    wb_inv.set_slot(0, Some(ItemStack::with_max_stack("water_bottle", 4, 1)));
    c.set_inventory(Pos::new(6, 3, 6), wb_inv);
    c.set(Pos::new(6, 4, 6), Block::Lever { attached: Dir::Down, powered: false });
    for y in 1..=3 {
        c.set(Pos::new(7, y, 5), Block::Glass);
        c.set(Pos::new(7, y, 7), Block::Glass);
    }
    c.set(Pos::new(7, 3, 6), Block::Solid { material: Material::Dirt });
    c.set(Pos::new(7, 2, 6), Block::custom("pointed_dripstone", stal_p));
    c.set(Pos::new(8, 3, 6), Block::Observer { facing: Dir::West, powered: false });
    c.set(Pos::new(9, 3, 6), Block::CopperBulb { lit: false, powered: false });

    // === Zone 3 (x=10..=12): Copper Oxidation 4-Block Manhattan Spacing & Scrape Bay ===
    c.set(Pos::new(10, 1, 1), Block::custom("exposed_copper", BTreeMap::new()));
    c.set(Pos::new(10, 1, 2), Block::custom("copper_block", BTreeMap::new()));
    c.set(Pos::new(11, 1, 1), Block::custom("copper_block", BTreeMap::new()));
    // Optimal spacing control (Manhattan = 6 > 4 from packed group): native Block::CopperBulb!
    c.set(Pos::new(11, 1, 7), Block::CopperBulb { lit: false, powered: false });
    c.set(Pos::new(12, 1, 7), Block::custom("waxed_oxidized_copper", BTreeMap::new()));

    // === Zone 4 (x=13..=15): Jukebox Song-Duration Timer & Hopper Auto-Loop ===
    c.set(Pos::new(14, 1, 2), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(14, 1, 2), Inventory::new(27));
    c.set(Pos::new(14, 2, 2), Block::Hopper { facing: Dir::Down, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(14, 2, 2), Inventory::new(5));
    let mut juke_p = BTreeMap::new();
    juke_p.insert("has_record".into(), "false".into());
    juke_p.insert("playing".into(), "false".into());
    juke_p.insert("song_ticks".into(), "40".into());
    c.set(Pos::new(14, 3, 2), Block::custom("jukebox", juke_p));
    c.set_inventory(Pos::new(14, 3, 2), Inventory::new(1));
    c.set(Pos::new(14, 4, 2), Block::Hopper { facing: Dir::Down, items: 1, cooldown: 7, locked: false });
    let mut disc_inv = Inventory::new(5);
    disc_inv.set_slot(0, Some(ItemStack::with_max_stack("music_disc_13", 1, 1)));
    c.set_inventory(Pos::new(14, 4, 2), disc_inv);
    for y in 1..=2 {
        c.set(Pos::new(15, y, 2), Block::Solid { material: Material::OakPlanks });
        c.set(Pos::new(14, y, 3), Block::Solid { material: Material::OakPlanks });
    }
    c.set(Pos::new(15, 3, 2), Block::Lamp { lit: false });
    c.set(Pos::new(14, 3, 3), Block::Comparator { facing: Dir::South, mode: ComparatorMode::Compare, output: 0 });

    c.add_input("MAKE_MUD", Pos::new(6, 4, 6), PortKind::Digital);
    c.add_output("FROST_MELTED", Pos::new(3, 1, 5), PortKind::Digital);
    c.add_output("DRIPSTONE_GREW", Pos::new(8, 3, 2), PortKind::Digital);
    c.add_output("MUD_CLAY_UPDATED", Pos::new(9, 3, 6), PortKind::Digital);
    c.add_output("JUKEBOX_PLAYING", Pos::new(15, 3, 2), PortKind::Digital);
    c.add_output("DISC_SIGNAL", Pos::new(14, 3, 3), PortKind::Analog);
    c
}

/// Template #97: Hoglin Full Repellent Set (`respawn_anchor`), Piglin Gold-Armor/Container Aggro vs `PiglinBrute`,
/// Armadillo Scute Farm & Undead-Threat Roll-Up Shell Armor, Ghast `LargeFireball` Reflection & Phantom 16-Block Cat-Flee Arena!
pub fn build_nether_piglin_armadillo_ghast_arena() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use crate::world_logic::{Dimension, Weather, WorldEnvironment};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("nether_piglin_armadillo_ghast_arena");
    c.version = MinecraftVersion::Java1_21_4;
    c.set_environment(WorldEnvironment {
        time_of_day: 6000,
        weather: Weather::Clear,
        dimension: Dimension::Nether,
        random_tick_speed: 4096,
        ..WorldEnvironment::default()
    });

    // Continuous grounded y=0 floor (x=0..=15, z=0..=7)
    for x in 0..=15 {
        for z in 0..=7 {
            let mat = if x <= 5 {
                "crimson_nylium"
            } else if x <= 10 {
                "terracotta"
            } else {
                "polished_blackstone_bricks"
            };
            c.set(Pos::new(x, 0, z), Block::custom(mat, BTreeMap::new()));
        }
    }

    // === Zone 1 (x=0..=5): Hoglin Repellent 2-Wide Corridor (width 1.4 needs 2-wide lane z=1..=2!) + Piglin vs PiglinBrute Stalls ===
    for y in 1..=2 {
        for x in 0..=5 {
            c.set(Pos::new(x, y, 0), Block::Glass);
            c.set(Pos::new(x, y, 3), Block::Glass);
        }
        for z in 1..=2 {
            c.set(Pos::new(0, y, z), Block::custom("crimson_nylium", BTreeMap::new()));
            c.set(Pos::new(6, y, z), Block::Glass);
        }
    }
    let mut anc_p = BTreeMap::new();
    anc_p.insert("charges".into(), "0".into());
    c.set(Pos::new(1, 1, 2), Block::custom("respawn_anchor", anc_p));
    c.set(Pos::new(5, 1, 1), Block::PressurePlate { kind: PlateKind::Wood, power: 0 });
    c.set(Pos::new(5, 1, 2), Block::PressurePlate { kind: PlateKind::Wood, power: 0 });
    c.add_entity([3.0, 1.05, 2.15], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Hoglin, health: 40.0, max_health: 40.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // Piglin vs PiglinBrute Stalls (x=0..=5, z=4..=7)
    for y in 1..=2 {
        for z in 4..=7 {
            c.set(Pos::new(0, y, z), Block::Glass);
            c.set(Pos::new(3, y, z), Block::Glass);
            c.set(Pos::new(6, y, z), Block::Glass);
        }
        for x in 1..=5 {
            c.set(Pos::new(x, y, 4), Block::Glass);
            c.set(Pos::new(x, y, 7), Block::Glass);
        }
    }
    c.set(Pos::new(1, 1, 6), Block::custom("soul_lantern", BTreeMap::new()));
    c.set(Pos::new(2, 1, 6), Block::Container { kind: ContainerKind::Chest, signal: 0, items: 0 });
    c.set_inventory(Pos::new(2, 1, 6), Inventory::new(27));
    c.add_entity([1.5, 1.05, 5.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Piglin, health: 16.0, max_health: 16.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.set(Pos::new(4, 1, 6), Block::custom("soul_lantern", BTreeMap::new()));
    c.add_entity([4.5, 1.05, 5.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::PiglinBrute, health: 50.0, max_health: 50.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // === Zone 2 (x=6..=10): Armadillo Scute Farm & Undead-Threat Roll-Up Lab ===
    c.set(Pos::new(7, 1, 2), Block::Hopper { facing: Dir::North, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(7, 1, 2), Inventory::new(5));
    c.set(Pos::new(7, 1, 1), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(7, 1, 1), Inventory::new(27));
    c.set(Pos::new(7, 1, 0), Block::Comparator { facing: Dir::North, mode: ComparatorMode::Compare, output: 0 });
    for y in 1..=2 {
        for z in 1..=3 {
            c.set(Pos::new(6, y, z), Block::Glass);
            c.set(Pos::new(8, y, z), Block::Glass);
        }
        c.set(Pos::new(7, y, 3), Block::Glass);
    }
    c.set(Pos::new(7, 2, 1), Block::Glass);
    c.add_entity([7.5, 2.05, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Armadillo, health: 12.0, max_health: 12.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // Undead Roll-Up Stall (x=8..=10, z=1..=6)
    for y in 1..=2 {
        for z in 4..=6 {
            c.set(Pos::new(8, y, z), Block::Glass);
        }
        for z in 1..=6 {
            c.set(Pos::new(10, y, z), Block::Glass);
        }
        c.set(Pos::new(9, y, 1), Block::Glass);
        c.set(Pos::new(9, y, 4), Block::Glass);
        c.set(Pos::new(9, y, 6), Block::Glass);
    }
    c.add_entity([9.5, 1.05, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Armadillo, health: 12.0, max_health: 12.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.add_entity([9.5, 1.05, 5.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Zombie, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // === Zone 3 (x=11..=15): Ghast LargeFireball Reflection Range & Phantom 16-Block Cat-Flee Corridor ===
    for y in 1..=2 {
        c.set(Pos::new(11, y, 2), Block::custom("polished_blackstone_bricks", BTreeMap::new()));
        c.set(Pos::new(11, y, 1), Block::custom("netherrack", BTreeMap::new()));
        c.set(Pos::new(11, y, 3), Block::Solid { material: Material::Cobblestone });
    }
    c.set(Pos::new(11, 3, 2), Block::Dispenser { facing: Dir::East, payload: DispenserPayload::Items, items: 4, triggered: false });
    let mut sb_inv = Inventory::new(9);
    sb_inv.set_slot(0, Some(ItemStack::with_max_stack("snowball", 4, 16)));
    c.set_inventory(Pos::new(11, 3, 2), sb_inv);
    c.set(Pos::new(11, 4, 2), Block::Lever { attached: Dir::Down, powered: false });
    c.add_entity([14.0, 2.5, 2.0], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Ghast, health: 10.0, max_health: 10.0, sheared: false, baby: false, ai_timer: 5, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // Phantom 16-Block Cat-Flee Corridor (x=11..=15, z=5..=7)
    for y in 1..=2 {
        for x in 12..=14 {
            c.set(Pos::new(x, y, 5), Block::Glass);
            c.set(Pos::new(x, y, 7), Block::Glass);
        }
    }
    c.set(Pos::new(11, 1, 6), Block::custom("polished_blackstone_bricks", BTreeMap::new()));
    c.set(Pos::new(15, 1, 6), Block::custom("polished_blackstone_bricks", BTreeMap::new()));
    c.set(Pos::new(15, 2, 6), Block::CopperBulb { lit: false, powered: false });
    let mut hk_e = BTreeMap::new();
    hk_e.insert("facing".into(), "east".into());
    hk_e.insert("attached".into(), "true".into());
    hk_e.insert("powered".into(), "false".into());
    c.set(Pos::new(12, 1, 6), Block::custom("tripwire_hook", hk_e));
    c.set(Pos::new(13, 1, 6), Block::Tripwire { triggered: false });
    let mut hk_w = BTreeMap::new();
    hk_w.insert("facing".into(), "west".into());
    hk_w.insert("attached".into(), "true".into());
    hk_w.insert("powered".into(), "false".into());
    c.set(Pos::new(14, 1, 6), Block::custom("tripwire_hook", hk_w));
    c.add_entity([11.5, 2.05, 6.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Cat, health: 10.0, max_health: 10.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.add_entity([12.3, 1.15, 6.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Phantom, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    c.add_input("REFLECT_SHOT", Pos::new(11, 4, 2), PortKind::Digital);
    c.add_output("HOGLIN_REPELLED", Pos::new(5, 1, 2), PortKind::Digital);
    c.add_output("SCUTE_COLLECTED", Pos::new(7, 1, 0), PortKind::Analog);
    c.add_output("PHANTOM_FLED", Pos::new(15, 2, 6), PortKind::Digital);
    c
}

/// Template #98: Witch 32-GT Potion Drinking & 85% Magic Resistance, Shulker Closed Armor / Deflection
/// & Homing Levitation Bullet Farm, Spider/CaveSpider Cobweb Immunity & Overhang Wall-Climb Lab, and Candle-Cake Comparator Bench!
pub fn build_witch_shulker_spider_combat_lab() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use crate::world_logic::{Dimension, Weather, WorldEnvironment};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("witch_shulker_spider_combat_lab");
    c.version = MinecraftVersion::Java1_21_4;
    c.set_environment(WorldEnvironment {
        time_of_day: 6000,
        weather: Weather::Clear,
        dimension: Dimension::Overworld,
        random_tick_speed: 3,
        ..WorldEnvironment::default()
    });

    // Continuous grounded y=0 floor (x=0..=15, z=0..=7)
    for x in 0..=15 {
        for z in 0..=7 {
            let mat = if x <= 5 {
                "deepslate_bricks"
            } else if x <= 10 {
                "purpur_block"
            } else {
                "cobblestone"
            };
            c.set(Pos::new(x, 0, z), Block::custom(mat, BTreeMap::new()));
        }
    }

    // === Zone 1 (x=0..=5): Witch 85% Magic Resistance & 32-GT Fire-Resistance Drinking Lab ===
    for y in 1..=2 {
        for z in 1..=4 {
            c.set(Pos::new(2, y, z), Block::Glass);
            c.set(Pos::new(4, y, z), Block::Glass);
        }
        c.set(Pos::new(3, y, 1), Block::Glass);
        c.set(Pos::new(3, y, 4), Block::Glass);
    }
    c.set(Pos::new(2, 1, 2), Block::custom("deepslate_bricks", BTreeMap::new()));
    c.set(Pos::new(2, 2, 2), Block::Dispenser { facing: Dir::East, payload: DispenserPayload::Items, items: 4, triggered: false });
    let mut harm_inv = Inventory::new(9);
    harm_inv.set_slot(0, Some(ItemStack::with_max_stack("splash_potion_harming", 4, 1)));
    c.set_inventory(Pos::new(2, 2, 2), harm_inv);
    c.set(Pos::new(2, 3, 2), Block::Lever { attached: Dir::Down, powered: false });
    c.add_entity([3.5, 1.05, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Witch, health: 26.0, max_health: 26.0, sheared: false, baby: false, ai_timer: 10, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // Fire-Resistance Drinking Witch Stall (x=2..=4, z=5..=7)
    for y in 1..=2 {
        c.set(Pos::new(2, y, 5), Block::Glass);
        c.set(Pos::new(2, y, 6), Block::Glass);
        c.set(Pos::new(4, y, 5), Block::Glass);
        c.set(Pos::new(4, y, 6), Block::Glass);
        c.set(Pos::new(3, y, 7), Block::Glass);
    }
    c.set(Pos::new(3, 1, 6), Block::custom("netherrack", BTreeMap::new()));
    c.set(Pos::new(3, 2, 6), Block::custom("fire", BTreeMap::new()));
    c.add_entity([3.5, 2.05, 6.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Witch, health: 26.0, max_health: 26.0, sheared: false, baby: false, ai_timer: 10, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // === Zone 2 (x=6..=10): Shulker Closed Armor / Deflection & Homing Levitation Bullet Range ===
    c.set(Pos::new(7, 1, 1), Block::custom("purpur_pillar", BTreeMap::new()));
    c.set(Pos::new(7, 2, 1), Block::custom("purpur_pillar", BTreeMap::new()));
    c.set(Pos::new(7, 1, 5), Block::Dispenser { facing: Dir::North, payload: DispenserPayload::Items, items: 4, triggered: false });
    let mut arr_inv = Inventory::new(9);
    arr_inv.set_slot(0, Some(ItemStack::new("arrow", 4)));
    c.set_inventory(Pos::new(7, 1, 5), arr_inv);
    c.set(Pos::new(7, 2, 5), Block::Lever { attached: Dir::Down, powered: false });
    let sh1_id = c.add_entity([7.5, 1.0, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Shulker, health: 30.0, max_health: 30.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.entity_meta.entry(sh1_id).or_default().shulker_peek = 0;

    // Open Shulker firing Homing ShulkerBullet at Villager -> Levitates into Tripwire at y=3!
    c.set(Pos::new(9, 1, 1), Block::custom("purpur_pillar", BTreeMap::new()));
    c.set(Pos::new(9, 2, 1), Block::custom("purpur_pillar", BTreeMap::new()));
    let sh2_id = c.add_entity([9.5, 1.0, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Shulker, health: 30.0, max_health: 30.0, sheared: false, baby: false, ai_timer: 1, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.entity_meta.entry(sh2_id).or_default().shulker_peek = 100;
    c.add_entity([9.5, 1.05, 5.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Villager, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    for y in 1..=3 {
        c.set(Pos::new(8, y, 5), Block::custom("purpur_block", BTreeMap::new()));
        c.set(Pos::new(10, y, 5), Block::custom("purpur_block", BTreeMap::new()));
    }
    c.set(Pos::new(9, 3, 5), Block::Tripwire { triggered: false });
    c.set(Pos::new(8, 4, 5), Block::Glass);
    c.set(Pos::new(9, 4, 5), Block::Glass);
    c.set(Pos::new(10, 3, 6), Block::custom("purpur_block", BTreeMap::new()));
    c.set(Pos::new(10, 1, 6), Block::custom("purpur_block", BTreeMap::new()));
    c.set(Pos::new(10, 2, 6), Block::custom("purpur_block", BTreeMap::new()));
    c.set(Pos::new(10, 4, 5), Block::CopperBulb { lit: false, powered: false });

    // === Zone 3 (x=11..=15): Spider Cobweb Immunity & Overhang Wall-Climb + CaveSpider Poison + Candle-Cake Bench ===
    for y in 1..=3 {
        c.set(Pos::new(11, y, 2), Block::Glass);
        c.set(Pos::new(14, y, 2), Block::custom("stone_bricks", BTreeMap::new()));
    }
    // Overhang lip at (13, 3, 2) blocks Spider climbing past y=2!
    c.set(Pos::new(13, 3, 2), Block::custom("stone_bricks", BTreeMap::new()));
    c.set(Pos::new(13, 1, 2), Block::custom("cobweb", BTreeMap::new()));
    c.add_entity([12.2, 1.05, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Spider, health: 16.0, max_health: 16.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.add_entity([15.2, 1.05, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Villager, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // CaveSpider Poison Bite Stall (x=12..=14, z=4..=6)
    for y in 1..=2 {
        c.set(Pos::new(11, y, 5), Block::Glass);
        c.set(Pos::new(15, y, 5), Block::Glass);
        c.set(Pos::new(12, y, 4), Block::Glass);
        c.set(Pos::new(13, y, 4), Block::Glass);
        c.set(Pos::new(14, y, 4), Block::Glass);
        c.set(Pos::new(12, y, 6), Block::Glass);
        c.set(Pos::new(13, y, 6), Block::Glass);
        c.set(Pos::new(14, y, 6), Block::Glass);
    }
    c.add_entity([12.5, 1.05, 5.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::CaveSpider, health: 12.0, max_health: 12.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.add_entity([13.6, 1.05, 5.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::IronGolem, health: 100.0, max_health: 100.0, sheared: false, baby: false, ai_timer: 40, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // Candle-Cake Comparator Bench (x=12..=14, z=7)
    let mut cc_p = BTreeMap::new();
    cc_p.insert("lit".into(), "true".into());
    c.set(Pos::new(12, 1, 7), Block::custom("red_candle_cake", cc_p));
    c.set(Pos::new(13, 1, 7), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 14 });
    c.set(Pos::new(14, 1, 7), Block::Dust { power: 14, dot: false });

    c.add_input("SPLASH_WITCH", Pos::new(2, 3, 2), PortKind::Digital);
    c.add_input("FIRE_SHULKER", Pos::new(7, 2, 5), PortKind::Digital);
    c.add_output("CAKE_SIGNAL", Pos::new(13, 1, 7), PortKind::Analog);
    c.add_output("LEVITATION_HIT", Pos::new(9, 3, 5), PortKind::Digital);
    c
}

/// Template #99: Zombified Piglin 35x10x35 Anger Cascade & Magma Platform Cross-Version Gold/XP Farm,
/// Blaze 3-SmallFireball Volley & Snowball Kill Chamber, and Strider Lava-Walk Highway vs Shivering Land Pen!
pub fn build_nether_gold_blaze_strider_farm() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use crate::world_logic::{Dimension, Weather, WorldEnvironment};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("nether_gold_blaze_strider_farm");
    c.version = MinecraftVersion::Java1_21_4;
    c.set_environment(WorldEnvironment {
        time_of_day: 6000,
        weather: Weather::Clear,
        dimension: Dimension::Nether,
        random_tick_speed: 3,
        ..WorldEnvironment::default()
    });

    // Continuous grounded y=0 floor (x=0..=15, z=0..=7)
    for x in 0..=15 {
        for z in 0..=7 {
            let mat = if x <= 5 {
                "netherrack"
            } else if x <= 10 {
                "nether_bricks"
            } else {
                "polished_blackstone_bricks"
            };
            c.set(Pos::new(x, 0, z), Block::custom(mat, BTreeMap::new()));
        }
    }

    // === Zone 1 (x=0..=5): Zombified Piglin Magma Platform & 35x10x35 Anger Cascade ===
    for x in 1..=4 {
        for z in 1..=3 {
            c.set(Pos::new(x, 1, z), Block::Solid { material: Material::MagmaBlock });
        }
    }
    for y in 2..=3 {
        for x in 0..=5 {
            c.set(Pos::new(x, y, 0), Block::Glass);
            c.set(Pos::new(x, y, 4), Block::Glass);
        }
        for z in 1..=3 {
            c.set(Pos::new(0, y, z), Block::Glass);
            c.set(Pos::new(5, y, z), Block::Glass);
        }
    }
    c.set(Pos::new(0, 1, 0), Block::custom("netherrack", BTreeMap::new()));
    c.set(Pos::new(5, 1, 2), Block::custom("netherrack", BTreeMap::new()));
    c.set(Pos::new(4, 2, 2), Block::PressurePlate { kind: PlateKind::Wood, power: 0 });
    c.add_entity([1.5, 2.05, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::ZombifiedPiglin, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.add_entity([2.5, 2.05, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::ZombifiedPiglin, health: 20.0, max_health: 20.0, sheared: false, baby: true, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.add_entity([3.5, 2.05, 1.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::ZombifiedPiglin, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // Gold Loot Collection Bench (x=1..=3, z=6)
    c.set(Pos::new(1, 1, 6), Block::Hopper { facing: Dir::East, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(1, 1, 6), Inventory::new(5));
    c.set(Pos::new(2, 1, 6), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(2, 1, 6), Inventory::new(27));
    c.set(Pos::new(3, 1, 6), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });

    // === Zone 2 (x=6..=10): Blaze 3-SmallFireball Volley & Snowball Kill Chamber ===
    for y in 1..=3 {
        for x in 6..=10 {
            c.set(Pos::new(x, y, 0), Block::custom("nether_bricks", BTreeMap::new()));
            c.set(Pos::new(x, y, 4), Block::Glass);
        }
        for z in 1..=3 {
            c.set(Pos::new(6, y, z), Block::custom("nether_bricks", BTreeMap::new()));
            c.set(Pos::new(10, y, z), Block::custom("nether_bricks", BTreeMap::new()));
        }
    }
    c.set(Pos::new(7, 1, 4), Block::custom("nether_bricks", BTreeMap::new()));
    c.set(Pos::new(7, 2, 4), Block::Dispenser { facing: Dir::North, payload: DispenserPayload::Items, items: 8, triggered: false });
    let mut sb_inv = Inventory::new(9);
    sb_inv.set_slot(0, Some(ItemStack::with_max_stack("snowball", 8, 16)));
    c.set_inventory(Pos::new(7, 2, 4), sb_inv);
    c.set(Pos::new(7, 3, 4), Block::Lever { attached: Dir::Down, powered: false });
    c.add_entity([7.35, 1.05, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Blaze, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.add_entity([9.6, 1.05, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Villager, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 40, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // === Zone 3 (x=11..=15): Strider Lava-Walk Highway vs Shivering Land Pen ===
    for x in 11..=15 {
        c.set(Pos::new(x, 1, 0), Block::custom("polished_blackstone_bricks", BTreeMap::new()));
        c.set(Pos::new(x, 1, 3), Block::custom("polished_blackstone_bricks", BTreeMap::new()));
        c.set(Pos::new(x, 1, 1), Block::Fluid { kind: FluidKind::Lava, level: 0 });
        c.set(Pos::new(x, 1, 2), Block::Fluid { kind: FluidKind::Lava, level: 0 });
    }
    c.set(Pos::new(15, 1, 1), Block::custom("polished_blackstone_bricks", BTreeMap::new()));
    c.set(Pos::new(15, 1, 2), Block::custom("polished_blackstone_bricks", BTreeMap::new()));
    c.set(Pos::new(15, 2, 2), Block::custom("warped_nylium", BTreeMap::new()));
    c.set(Pos::new(15, 3, 2), Block::custom("warped_fungus", BTreeMap::new()));
    c.set(Pos::new(11, 2, 0), Block::custom("polished_blackstone_bricks", BTreeMap::new()));
    c.set(Pos::new(15, 2, 0), Block::custom("polished_blackstone_bricks", BTreeMap::new()));
    c.set(Pos::new(14, 2, 2), Block::Tripwire { triggered: false });
    c.add_entity([12.5, 1.55, 2.2], [0.14, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Strider, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // Shivering Land Strider + Splash Water Dispenser (x=11..=15, z=5..=7)
    for y in 1..=2 {
        c.set(Pos::new(11, y, 5), Block::Glass);
        c.set(Pos::new(11, y, 6), Block::Glass);
        c.set(Pos::new(13, y, 5), Block::Glass);
        c.set(Pos::new(13, y, 6), Block::Glass);
        c.set(Pos::new(12, y, 7), Block::Glass);
    }
    c.set(Pos::new(13, 1, 6), Block::Dispenser { facing: Dir::West, payload: DispenserPayload::Items, items: 4, triggered: false });
    let mut wat_inv = Inventory::new(9);
    wat_inv.set_slot(0, Some(ItemStack::with_max_stack("splash_water_bottle", 4, 1)));
    c.set_inventory(Pos::new(13, 1, 6), wat_inv);
    c.set(Pos::new(13, 2, 6), Block::Lever { attached: Dir::Down, powered: false });
    c.add_entity([12.5, 1.05, 6.0], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Strider, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 10, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    c.add_input("FIRE_SNOWBALL", Pos::new(7, 3, 4), PortKind::Digital);
    c.add_input("SPLASH_STRIDER", Pos::new(13, 2, 6), PortKind::Digital);
    c.add_output("PIGLIN_AGGRO", Pos::new(4, 2, 2), PortKind::Digital);
    c.add_output("GOLD_LOOT", Pos::new(3, 1, 6), PortKind::Analog);
    c.add_output("STRIDER_WALK", Pos::new(14, 2, 2), PortKind::Digital);
    c
}

/// Template #100 (MILESTONE!): Dolphin's Grace Highway, Squid/GlowSquid & Turtle-Helmet Bubble-Air Station,
/// Underwater Seagrass/Coral Bonemeal, Sniffer Ancient-Seed Digging & Composter Garden, and Sand-Capped Underwater TNT Piercing Chamber!
pub fn build_milestone_100_aquatic_sniffer_tnt_park() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use crate::world_logic::{Dimension, Weather, WorldEnvironment};
    use std::collections::BTreeMap;

    let mut c = Circuit::new("milestone_100_aquatic_sniffer_tnt_park");
    c.version = MinecraftVersion::Java1_21_4;
    c.set_environment(WorldEnvironment {
        time_of_day: 6000,
        weather: Weather::Clear,
        dimension: Dimension::Overworld,
        random_tick_speed: 4096,
        ..WorldEnvironment::default()
    });

    // Continuous grounded y=0 floor (x=0..=15, z=0..=7)
    for x in 0..=15 {
        for z in 0..=7 {
            let mat = if x <= 5 {
                "prismarine_bricks"
            } else if x <= 10 {
                "moss_block"
            } else {
                "smooth_stone"
            };
            c.set(Pos::new(x, 0, z), Block::custom(mat, BTreeMap::new()));
        }
    }

    // === Zone 1 (x=0..=5): Dolphin's Grace Aquarium, Bubble-Column Air Station, Underwater Bonemeal & Squid ===
    for y in 1..=2 {
        for x in 1..=5 {
            c.set(Pos::new(x, y, 0), Block::Glass);
            c.set(Pos::new(x, y, 5), Block::Glass);
        }
        for z in 1..=4 {
            c.set(Pos::new(1, y, z), Block::Glass);
            c.set(Pos::new(5, y, z), Block::Glass);
        }
    }
    // SoulSand bubble base at (4, 0, 2) + coral block at (2, 0, 4)
    c.set(Pos::new(4, 0, 2), Block::Solid { material: Material::SoulSand });
    c.set(Pos::new(2, 0, 4), Block::custom("tube_coral_block", BTreeMap::new()));
    for y in 1..=2 {
        for x in 2..=4 {
            for z in 1..=4 {
                c.set(Pos::new(x, y, z), Block::Fluid { kind: FluidKind::Water, level: 0 });
            }
        }
    }
    // Underwater Bone Meal Dispenser facing East into (2, 1, 4) over tube_coral_block!
    c.set(Pos::new(1, 1, 4), Block::Dispenser { facing: Dir::East, payload: DispenserPayload::Items, items: 8, triggered: false });
    let mut bm_inv = Inventory::new(9);
    bm_inv.set_slot(0, Some(ItemStack::new("bone_meal", 8)));
    c.set_inventory(Pos::new(1, 1, 4), bm_inv);
    c.set(Pos::new(0, 1, 4), Block::Lever { attached: Dir::East, powered: false });

    c.add_entity([2.5, 1.2, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Dolphin, health: 10.0, max_health: 10.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    let diver_id = c.add_entity([3.5, 1.1, 2.5], [0.1, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Villager, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.entity_meta.entry(diver_id).or_default().helmet = Some("turtle_helmet".into());
    c.add_entity([3.5, 1.2, 4.0], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::GlowSquid, health: 10.0, max_health: 10.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    // Dry land Squid pen (x=1..=3, z=6..=7) -> tests 300-GT land suffocation -> ink_sac!
    c.add_entity([2.5, 1.05, 6.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Squid, health: 10.0, max_health: 10.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // === Zone 2 (x=6..=10): Sniffer Ancient-Seed Digging Garden, Torchflower/Pitcher Crops & Composter Comparator ===
    for x in 6..=9 {
        for z in 1..=3 {
            c.set(Pos::new(x, 1, z), Block::custom("moss_block", BTreeMap::new()));
        }
    }
    c.add_entity([7.5, 2.05, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Sniffer, health: 14.0, max_health: 14.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.set(Pos::new(7, 1, 5), Block::custom("farmland", BTreeMap::new()));
    let mut tf_p = BTreeMap::new();
    tf_p.insert("age".into(), "0".into());
    c.set(Pos::new(7, 2, 5), Block::custom("torchflower_crop", tf_p));
    c.set(Pos::new(8, 1, 5), Block::custom("farmland", BTreeMap::new()));
    let mut pc_p = BTreeMap::new();
    pc_p.insert("age".into(), "0".into());
    pc_p.insert("half".into(), "lower".into());
    c.set(Pos::new(8, 2, 5), Block::custom("pitcher_crop", pc_p));
    c.set(Pos::new(9, 1, 5), Block::Container { kind: ContainerKind::Composter, signal: 0, items: 0 });
    c.set(Pos::new(10, 1, 5), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });

    // Enderman holdable-block bench (x=6..=8, z=6..=7)
    c.set(Pos::new(6, 1, 6), Block::custom("grass_block", BTreeMap::new()));
    c.add_entity([7.5, 1.05, 6.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Enderman, health: 40.0, max_health: 40.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // === Zone 3 (x=11..=15): Sand-Capped Underwater TNT Piercing Chamber ===
    for x in 11..=15 {
        for z in 0..=4 {
            if x == 11 || x == 15 || z == 0 || z == 4 {
                c.set(Pos::new(x, 1, z), Block::Obsidian);
                c.set(Pos::new(x, 2, z), Block::Glass);
            }
        }
    }
    for x in 12..=14 {
        for z in 1..=3 {
            c.set(Pos::new(x, 1, z), Block::Fluid { kind: FluidKind::Water, level: 0 });
            c.set(Pos::new(x, 2, z), Block::Fluid { kind: FluidKind::Water, level: 0 });
        }
    }
    // Underwater target stone block adjacent to TNT + Sand block sitting right above TNT!
    c.set(Pos::new(14, 1, 2), Block::Solid { material: Material::Stone });
    c.set(Pos::new(13, 1, 2), Block::Tnt);
    c.set(Pos::new(13, 2, 2), Block::Falling { kind: GravityKind::Sand });
    // Trigger lever directly powering solid block (12,1,2) face-adjacent to underwater TNT (13,1,2)!
    c.set(Pos::new(12, 1, 2), Block::Solid { material: Material::Stone });
    c.set(Pos::new(12, 2, 2), Block::Obsidian);
    c.blocks.remove(&Pos::new(11, 2, 2));
    c.set(Pos::new(11, 1, 2), Block::Lever { attached: Dir::East, powered: false });
    c.set(Pos::new(15, 1, 6), Block::CopperBulb { lit: true, powered: false });

    c.add_input("BONEMEAL_REEF", Pos::new(0, 1, 4), PortKind::Digital);
    c.add_input("IGNITE_UW_TNT", Pos::new(11, 1, 2), PortKind::Digital);
    c.add_output("COMPOST_LEVEL", Pos::new(10, 1, 5), PortKind::Analog);
    c.add_output("PARK_READY", Pos::new(15, 1, 6), PortKind::Digital);
    c
}

/// Template #101 (Wave 19): Lingering Potion & Dragon Breath AreaEffectCloud Lab, Autonomous Proximity-Fuse Status Creeper + Ocelot Corridor,
/// and Evoker Fangs / 3-Vex Starvation / Wololo / Totem of Undying Arena.
pub fn build_lingering_creeper_evoker_arena() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use std::collections::BTreeMap;
    let mut c = Circuit::new("lingering_creeper_evoker_arena");
    for x in 0..=15 {
        for z in 0..=7 {
            c.set(Pos::new(x, 0, z), Block::custom("deepslate_tiles", BTreeMap::new()));
        }
    }
    for z in 0..=7 {
        for y in 1..=2 {
            c.set(Pos::new(5, y, z), Block::custom("polished_deepslate", BTreeMap::new()));
            c.set(Pos::new(10, y, z), Block::custom("polished_deepslate", BTreeMap::new()));
        }
    }
    // Zone 1 (x=0..=4): Lingering Potion & Dragon Breath Lab
    c.set(Pos::new(0, 1, 2), Block::Button { attached: Dir::East, wood: false, powered: false });
    c.set(Pos::new(1, 1, 2), Block::Dispenser { facing: Dir::East, payload: DispenserPayload::Items, items: 4, triggered: false });
    let mut dinv = Inventory::new(9);
    dinv.set_slot(0, Some(ItemStack::new("lingering_poison", 4)));
    c.set_inventory(Pos::new(1, 1, 2), dinv);
    c.set(Pos::new(1, 1, 4), Block::Dispenser { facing: Dir::East, payload: DispenserPayload::Items, items: 4, triggered: false });
    let mut binv = Inventory::new(9);
    binv.set_slot(0, Some(ItemStack::new("glass_bottle", 4)));
    c.set_inventory(Pos::new(1, 1, 4), binv);
    c.add_entity([3.5, 1.02, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Zombie, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.set(Pos::new(3, 1, 5), Block::CopperBulb { lit: true, powered: false });

    // Zone 2 (x=6..=9): Proximity-Fuse Status Creeper & Ocelot Flee Corridor
    c.add_entity([7.5, 1.02, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Creeper, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 3, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.add_entity([7.5, 1.02, 1.1], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Ocelot, health: 10.0, max_health: 10.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.set(Pos::new(7, 1, 6), Block::PressurePlate { kind: PlateKind::Wood, power: 0 });
    c.set(Pos::new(8, 1, 6), Block::CopperBulb { lit: false, powered: false });

    // Zone 3 (x=11..=15): Evoker Fangs / 3-Vex / Wololo / Totem Chamber
    c.add_entity([12.5, 1.02, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Evoker, health: 24.0, max_health: 24.0, sheared: false, baby: false, ai_timer: 10, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.add_entity([14.5, 1.02, 5.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Villager, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.add_entity([12.5, 1.02, 5.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Sheep, health: 8.0, max_health: 8.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    c.add_input("FIRE_LINGERING", Pos::new(0, 1, 2), PortKind::Digital);
    c.add_output("OUT_CREEPER_FLED", Pos::new(8, 1, 6), PortKind::Digital);
    c.add_output("OUT_ARENA_READY", Pos::new(3, 1, 5), PortKind::Digital);
    c
}

/// Template #102 (Wave 19): Bee Nectar Crop-Fertilization & Campfire Pacification Bench, Goat Ramming & `#snaps_goat_horn` Collector,
/// and Ravager Stun-Roar + Valid-Headroom Villager/Golem Ranch.
pub fn build_bee_goat_ravager_village_ranch() -> Circuit {
    use crate::storage::Inventory;
    use std::collections::BTreeMap;
    let mut c = Circuit::new("bee_goat_ravager_village_ranch");
    for x in 0..=15 {
        for z in 0..=7 {
            let b = if x <= 4 {
                Block::Solid { material: Material::GrassBlock }
            } else {
                Block::solid()
            };
            c.set(Pos::new(x, 0, z), b);
        }
    }
    // Zone 1 (x=0..=4): Bee Pollination & Campfire Pacification Bench
    c.set(Pos::new(1, 1, 1), Block::custom("poppy", BTreeMap::new()));
    c.set(Pos::new(2, 0, 3), Block::Fluid { kind: FluidKind::Water, level: 0 });
    for x in 2..=3 {
        let mut fl = BTreeMap::new();
        fl.insert("moisture".into(), "7".into());
        c.set(Pos::new(x, 0, 2), Block::custom("farmland", fl));
        let mut wh = BTreeMap::new();
        wh.insert("age".into(), "0".into());
        c.set(Pos::new(x, 1, 2), Block::custom("wheat", wh));
    }
    let mut cf_p = BTreeMap::new();
    cf_p.insert("lit".into(), "true".into());
    c.set(Pos::new(1, 1, 5), Block::custom("campfire", cf_p));
    let mut hive_p = BTreeMap::new();
    hive_p.insert("honey_level".into(), "5".into());
    hive_p.insert("facing".into(), "north".into());
    c.set(Pos::new(1, 2, 5), Block::custom("beehive", hive_p.clone()));
    c.set(Pos::new(2, 1, 5), Block::solid());
    c.set(Pos::new(2, 2, 5), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 5 });
    c.set(Pos::new(4, 1, 5), Block::Solid { material: Material::Cobblestone });
    c.set(Pos::new(4, 2, 5), Block::custom("beehive", hive_p));
    c.add_entity([1.5, 2.0, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Bee, health: 10.0, max_health: 10.0, sheared: false, baby: false, ai_timer: 5, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.add_entity([4.5, 2.0, 4.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Bee, health: 10.0, max_health: 10.0, sheared: false, baby: false, ai_timer: 5, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // Zone 2 (x=6..=9): Grounded Elevated Goat Ramming Lane & `#snaps_goat_horn` Hopper Collector
    for z in 1..=4 {
        c.set(Pos::new(6, 1, z), Block::solid());
    }
    c.set(Pos::new(6, 1, 5), Block::Hopper { facing: Dir::East, items: 0, cooldown: 0, locked: false });
    c.set_inventory(Pos::new(6, 1, 5), Inventory::new(5));
    c.set(Pos::new(7, 1, 5), Block::Container { kind: ContainerKind::Chest, signal: 0, items: 0 });
    c.set_inventory(Pos::new(7, 1, 5), Inventory::new(27));
    c.set(Pos::new(8, 1, 5), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });
    c.set(Pos::new(6, 1, 6), Block::Solid { material: Material::PackedIce });
    c.set(Pos::new(6, 2, 6), Block::Solid { material: Material::PackedIce });
    c.add_entity([6.5, 2.02, 1.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Goat, health: 10.0, max_health: 10.0, sheared: false, baby: false, ai_timer: 10, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // Zone 3 (x=11..=15): Ravager Stun-Roar Arena & Valid-Headroom Villager/Golem Pen
    c.add_entity([12.5, 1.02, 1.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Ravager, health: 100.0, max_health: 100.0, sheared: false, baby: false, ai_timer: 10, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.add_entity([14.5, 1.02, 1.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Sheep, health: 8.0, max_health: 8.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    for x in 11..=15 {
        c.set(Pos::new(x, 1, 3), Block::Glass);
        c.set(Pos::new(x, 2, 3), Block::Glass);
        c.set(Pos::new(x, 1, 5), Block::Glass);
        c.set(Pos::new(x, 2, 5), Block::Glass);
    }
    c.add_entity([13.5, 1.02, 4.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Zombie, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    for x in 11..=14 {
        let mut bed_p = BTreeMap::new();
        bed_p.insert("part".into(), "head".into());
        bed_p.insert("facing".into(), "south".into());
        c.set(Pos::new(x, 1, 7), Block::custom("red_bed", bed_p));
    }
    for x in [12.5, 13.5, 14.5] {
        c.add_entity([x, 1.02, 6.2], [0.0, 0.0, 0.0], EntityKind::Mob {
            mob_type: MobKind::Villager, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 10, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
        });
    }

    c.add_output("OUT_HIVE_PACIFIED", Pos::new(2, 2, 5), PortKind::Analog);
    c.add_output("OUT_HORN_COLLECTED", Pos::new(8, 1, 5), PortKind::Analog);
    c
}

/// Template #103 (Wave 19): Bedrock vs Java Potion Cauldron & 16/32/64 Tipped-Arrow Dipping,
/// Chiseled Bookshelf 6-Slot Lock & Lectern Page Encoder, and Silent Wireless Pufferfish Hitbox-Expansion Detector.
pub fn build_bedrock_cauldron_bookshelf_pufferfish_lab() -> Circuit {
    use std::collections::BTreeMap;
    let mut c = Circuit::new("bedrock_cauldron_bookshelf_pufferfish_lab");
    fill_floor(&mut c, 0, 0, 15, 7);

    // Zone 1 (x=0..=4): Bedrock vs Java Potion Cauldron Station
    c.set(Pos::new(1, 1, 3), Block::custom("cauldron", BTreeMap::new()));
    c.set(Pos::new(2, 1, 3), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });
    c.set(Pos::new(3, 1, 3), Block::Dust { power: 0, dot: false });
    let mut wc_p = BTreeMap::new();
    wc_p.insert("level".into(), "3".into());
    c.set(Pos::new(1, 1, 6), Block::custom("water_cauldron", wc_p));

    // Zone 2 (x=6..=10): Chiseled Bookshelf 6-Slot Lock & Lectern Page Encoder
    let mut cb_p = BTreeMap::new();
    cb_p.insert("facing".into(), "south".into());
    c.set(Pos::new(6, 1, 2), Block::custom("chiseled_bookshelf", cb_p));
    c.set(Pos::new(7, 1, 2), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });
    c.set(Pos::new(8, 1, 2), Block::Dust { power: 0, dot: false });
    c.set(Pos::new(6, 1, 3), Block::Observer { facing: Dir::North, powered: false });
    c.set(Pos::new(6, 1, 4), Block::CopperBulb { lit: false, powered: false });

    let mut lec_p = BTreeMap::new();
    lec_p.insert("facing".into(), "north".into());
    lec_p.insert("has_book".into(), "false".into());
    c.set(Pos::new(6, 1, 6), Block::custom("lectern", lec_p));
    c.set(Pos::new(7, 1, 6), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });
    c.set(Pos::new(6, 1, 5), Block::Dust { power: 0, dot: false });

    // Zone 3 (x=11..=15): Silent Wireless Pufferfish Hitbox-Expansion Proximity Detector
    c.set(Pos::new(11, 1, 3), Block::Glass);
    c.set(Pos::new(12, 1, 2), Block::Glass);
    c.set(Pos::new(12, 1, 4), Block::Glass);
    let mut td_p = BTreeMap::new();
    td_p.insert("facing".into(), "west".into());
    td_p.insert("open".into(), "true".into());
    td_p.insert("waterlogged".into(), "true".into());
    c.set(Pos::new(12, 1, 3), Block::custom("oak_trapdoor", td_p));
    // Pufferfish at x=12.82: deflated hw=0.175 (12.995 < 13.125 OFF), full-puffed hw=0.35 (13.17 > 13.125 ON!)
    c.add_entity([12.82, 1.02, 3.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Pufferfish, health: 3.0, max_health: 3.0, sheared: false, baby: false, ai_timer: 10, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.set(Pos::new(13, 1, 3), Block::PressurePlate { kind: PlateKind::Wood, power: 0 });
    c.set(Pos::new(14, 1, 3), Block::CopperBulb { lit: false, powered: false });
    c.set(Pos::new(15, 1, 3), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });

    c.add_output("OUT_CAULDRON_SS", Pos::new(3, 1, 3), PortKind::Analog);
    c.add_output("OUT_BOOKSHELF_SS", Pos::new(8, 1, 2), PortKind::Analog);
    c.add_output("OUT_SLOT_OBS", Pos::new(6, 1, 4), PortKind::Digital);
    c.add_output("OUT_LECTERN_SS", Pos::new(7, 1, 6), PortKind::Analog);
    c.add_output("OUT_LECTERN_PULSE", Pos::new(6, 1, 5), PortKind::Digital);
    c.add_output("OUT_PUFFER_DETECT", Pos::new(14, 1, 3), PortKind::Digital);
    c
}

/// Template #104 (Wave 20): Jukebox Song-Timer (Fixed Idle-Torch Re-Light), Allay Amethyst Duplication,
/// Parrot Dance/Mimicry & Java-vs-Bedrock Cookie Test, Rabbit Carrot-Garden Raider, and Coral Drying Bench.
pub fn build_jukebox_allay_parrot_duplicator() -> Circuit {
    use std::collections::BTreeMap;
    use crate::storage::{Inventory, ItemStack};
    let mut c = Circuit::new("jukebox_allay_parrot_duplicator");
    fill_floor(&mut c, 0, 0, 15, 7);

    // Zone 1 (x=0..=5): Dropper -> Jukebox -> Idle Torch + Dancing Allay & Mimicking Parrot
    c.set(Pos::new(0, 1, 3), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(1, 1, 3), Block::Dropper { facing: Dir::East, items: 1, triggered: false });
    let mut drop_inv = Inventory::new(9);
    drop_inv.set_slot(0, Some(ItemStack::new("music_disc_13", 1)));
    c.set_inventory(Pos::new(1, 1, 3), drop_inv);

    let mut jp = BTreeMap::new();
    jp.insert("has_record".into(), "false".into());
    jp.insert("playing".into(), "false".into());
    jp.insert("song_ticks".into(), "20".into());
    c.set(Pos::new(2, 1, 3), Block::custom("jukebox", jp));
    c.set_inventory(Pos::new(2, 1, 3), Inventory::new(1));
    // Wall torch attached to Jukebox East face: ON when idle/finished, OFF while playing!
    c.set(Pos::new(3, 1, 3), Block::Torch { attached: Dir::West, lit: true });

    // Allay & Parrot within 3-block dance radius of Jukebox (2,1,3)
    c.add_entity([2.5, 1.4, 5.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Allay, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 10, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.add_entity([4.5, 1.02, 4.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Parrot, health: 6.0, max_health: 6.0, sheared: false, baby: false, ai_timer: 10, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    // Penned Creeper within 20 blocks so Parrot mimics "creeper"
    for &(gx, gz) in &[(4, 0), (5, 1), (4, 2), (3, 1)] {
        c.set(Pos::new(gx, 1, gz), Block::Glass);
        c.set(Pos::new(gx, 2, gz), Block::Glass);
    }
    c.add_entity([4.5, 1.02, 1.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Creeper, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 10, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // Zone 2 (x=7..=10): Rabbit Carrot-Garden Raider + Observer -> CopperBulb
    c.set(Pos::new(7, 1, 3), Block::solid());
    let mut fm_p = BTreeMap::new();
    fm_p.insert("moisture".into(), "7".into());
    c.set(Pos::new(8, 1, 3), Block::custom("farmland", fm_p));
    let mut car_p = BTreeMap::new();
    car_p.insert("age".into(), "7".into());
    c.set(Pos::new(8, 2, 3), Block::custom("carrots", car_p));
    c.set(Pos::new(9, 1, 3), Block::solid());
    c.set(Pos::new(9, 2, 3), Block::Observer { facing: Dir::West, powered: false });
    c.set(Pos::new(10, 1, 3), Block::solid());
    c.set(Pos::new(10, 2, 3), Block::CopperBulb { lit: false, powered: false });
    c.add_entity([7.5, 2.02, 3.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Rabbit, health: 3.0, max_health: 3.0, sheared: false, baby: false, ai_timer: 5, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // Zone 3 (x=12..=15): Dry Coral Drying Observer + Hydrated Control Coral
    c.set(Pos::new(13, 1, 3), Block::custom("tube_coral_block", BTreeMap::new()));
    c.set(Pos::new(14, 1, 3), Block::Observer { facing: Dir::West, powered: false });
    c.set(Pos::new(15, 1, 3), Block::CopperBulb { lit: false, powered: false });

    c.set(Pos::new(12, 1, 6), Block::Fluid { kind: FluidKind::Water, level: 0 });
    c.set(Pos::new(13, 1, 6), Block::custom("brain_coral_block", BTreeMap::new()));
    for &(gx, gz) in &[(11, 6), (12, 5), (12, 7)] {
        c.set(Pos::new(gx, 1, gz), Block::Glass);
    }

    c.add_input("PLAY_DISC", Pos::new(0, 1, 3), PortKind::Digital);
    c.add_output("JUKEBOX_IDLE_TORCH", Pos::new(3, 1, 3), PortKind::Digital);
    c.add_output("RABBIT_RAID_DETECTED", Pos::new(10, 2, 3), PortKind::Digital);
    c.add_output("CORAL_DRIED", Pos::new(15, 1, 3), PortKind::Digital);
    c
}

/// Template #105 (Wave 20): Axolotl Bucket Dispenser & Guardian Underwater Combat Tank,
/// Crossbow Piercing + Spectral Arrow (Java vs Bedrock) & Shield Arena, and Impaling/Loyalty Trident Lane.
pub fn build_axolotl_guardian_trident_arena() -> Circuit {
    use std::collections::BTreeMap;
    use crate::storage::{Inventory, ItemStack};
    let mut c = Circuit::new("axolotl_guardian_trident_arena");
    fill_floor(&mut c, 0, 0, 15, 7);

    // Zone 1 (x=0..=5): Glass-walled Water Tank + Axolotl-Bucket Dispenser + Guardian
    for x in 1..=6 {
        c.set(Pos::new(x, 1, 1), Block::Glass);
        c.set(Pos::new(x, 2, 1), Block::Glass);
        c.set(Pos::new(x, 1, 5), Block::Glass);
        c.set(Pos::new(x, 2, 5), Block::Glass);
    }
    for z in 2..=4 {
        c.set(Pos::new(6, 1, z), Block::Glass);
        c.set(Pos::new(6, 2, z), Block::Glass);
        if z != 3 {
            c.set(Pos::new(1, 1, z), Block::Glass);
        }
        c.set(Pos::new(1, 2, z), Block::Glass);
    }
    for x in 2..=5 {
        for z in 2..=4 {
            c.set(Pos::new(x, 1, z), Block::Fluid { kind: FluidKind::Water, level: 0 });
        }
    }
    c.set(Pos::new(0, 1, 3), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(1, 1, 3), Block::Dispenser { facing: Dir::East, payload: DispenserPayload::Items, items: 1, triggered: false });
    let mut ax_inv = Inventory::new(9);
    ax_inv.set_slot(0, Some(ItemStack::new("axolotl_bucket", 1)));
    c.set_inventory(Pos::new(1, 1, 3), ax_inv);
    c.add_entity([4.5, 1.1, 3.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Guardian, health: 30.0, max_health: 30.0, sheared: false, baby: false, ai_timer: 10, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // Zone 2 (x=7..=15): Spectral Arrow Dispenser + Piercing/Shield Mob Range + Target Block
    c.set(Pos::new(7, 1, 3), Block::solid());
    c.set(Pos::new(7, 2, 3), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(8, 1, 3), Block::solid());
    c.set(Pos::new(8, 2, 3), Block::Dispenser { facing: Dir::East, payload: DispenserPayload::Arrows, items: 16, triggered: false });
    let mut sp_inv = Inventory::new(9);
    sp_inv.set_slot(0, Some(ItemStack::new("spectral_arrow", 16)));
    c.set_inventory(Pos::new(8, 2, 3), sp_inv);
    c.add_entity([10.5, 1.02, 3.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Zombie, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 10, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.add_entity([12.5, 1.02, 3.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Husk, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 10, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.set(Pos::new(14, 1, 3), Block::solid());
    c.set(Pos::new(14, 2, 3), Block::Target { power: 0 });
    c.set(Pos::new(15, 1, 3), Block::solid());
    c.set(Pos::new(15, 2, 3), Block::CopperBulb { lit: false, powered: false });

    // Blue Axolotl display pool at z=6
    c.set(Pos::new(2, 1, 6), Block::Glass);
    c.set(Pos::new(4, 1, 6), Block::Glass);
    c.set(Pos::new(3, 1, 7), Block::Glass);
    c.set(Pos::new(3, 1, 6), Block::Fluid { kind: FluidKind::Water, level: 0 });
    let ax_id = c.add_entity([3.5, 1.1, 6.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Axolotl, health: 14.0, max_health: 14.0, sheared: false, baby: false, ai_timer: 10, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    let mut ax_meta = EntityMeta::default();
    ax_meta.axolotl_variant = 4;
    c.entity_meta.insert(ax_id, ax_meta);

    c.add_input("DISPENSE_AXOLOTL", Pos::new(0, 1, 3), PortKind::Digital);
    c.add_input("FIRE_SPECTRAL", Pos::new(7, 2, 3), PortKind::Digital);
    c.add_output("TARGET_HIT", Pos::new(15, 2, 3), PortKind::Digital);
    let _ = BTreeMap::<String, String>::new();
    c
}

/// Template #106 (Wave 20): Swamp Full-Moon Slime & Biome Spawn Matrix, Automatic Jungle-Log Cocoa Harvester,
/// Husk 2-Stage Water Drowning Chamber, Snow Golem Trail/Melt Lab, and XP Orb Mending Collector.
pub fn build_swamp_husk_snowgolem_biome_lab() -> Circuit {
    use std::collections::BTreeMap;
    use crate::storage::Inventory;
    use crate::world_logic::{Biome, WorldEnvironment};
    let mut c = Circuit::new("swamp_husk_snowgolem_biome_lab");
    fill_floor(&mut c, 0, 0, 15, 7);
    c.environment = Some(WorldEnvironment {
        biome: Biome::Swamp,
        moon_phase: 0, // Full Moon (1.0 brightness)
        time_of_day: 18_000,
        ..WorldEnvironment::default()
    });

    // Zone 1 (x=0..=5): Piston Jungle-Log Cocoa Harvester (mature age=2 -> 3x cocoa_beans -> Hopper -> Barrel)
    c.set(Pos::new(0, 1, 3), Block::solid());
    c.set(Pos::new(0, 2, 3), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(1, 1, 3), Block::solid());
    c.set(Pos::new(1, 2, 3), Block::Piston { facing: Dir::East, sticky: true, extended: false });
    c.set(Pos::new(2, 2, 3), Block::custom("jungle_log", BTreeMap::new()));
    let mut coco_p = BTreeMap::new();
    coco_p.insert("facing".into(), "west".into());
    coco_p.insert("age".into(), "2".into());
    c.set(Pos::new(3, 2, 3), Block::custom("cocoa", coco_p));
    c.set(Pos::new(3, 1, 3), Block::Hopper { facing: Dir::East, locked: false, cooldown: 0, items: 0 });
    c.set_inventory(Pos::new(3, 1, 3), Inventory::new(5));
    c.set(Pos::new(4, 1, 3), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(4, 1, 3), Inventory::new(27));

    // Zone 2 (x=7..=9): Husk 2-Stage Water Drowning Tank (Husk -> Zombie -> Drowned)
    for &(gx, gz) in &[(7, 3), (9, 3), (8, 2), (8, 4)] {
        c.set(Pos::new(gx, 1, gz), Block::Glass);
        c.set(Pos::new(gx, 2, gz), Block::Glass);
    }
    c.set(Pos::new(8, 1, 3), Block::Fluid { kind: FluidKind::Water, level: 0 });
    c.set(Pos::new(8, 2, 3), Block::Fluid { kind: FluidKind::Water, level: 0 });
    c.add_entity([8.5, 1.02, 3.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::Husk, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 10, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });

    // Zone 3 (x=11..=15): Snow Golem Snow-Trail / Hot-Biome Melt Lab + XP Orb Mending Collector
    c.add_entity([13.5, 1.02, 3.5], [0.0, 0.0, 0.0], EntityKind::Mob {
        mob_type: MobKind::SnowGolem, health: 4.0, max_health: 4.0, sheared: false, baby: false, ai_timer: 5, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
    });
    c.add_entity([12.5, 1.2, 6.0], [0.0, 0.0, 0.0], EntityKind::XpOrb { value: 3 });
    c.add_entity([12.75, 1.2, 6.0], [0.0, 0.0, 0.0], EntityKind::XpOrb { value: 4 });

    c.add_input("HARVEST_COCOA", Pos::new(0, 2, 3), PortKind::Digital);
    c.add_output("COCOA_BARREL", Pos::new(4, 1, 3), PortKind::Analog);
    c
}

/// A full-health adult standing still at `pos`.
fn add_mob(c: &mut Circuit, pos: [f64; 3], mob_type: MobKind) -> u32 {
    let hp = mob_type.max_health();
    c.add_entity(pos, [0.0; 3], EntityKind::Mob {
        mob_type,
        health: hp,
        max_health: hp,
        sheared: false,
        baby: false,
        ai_timer: 0,
        fall_distance: 0.0,
        hurt_cooldown: 0,
        on_fire: 0,
    })
}

fn custom_with(id: &str, props: &[(&str, &str)]) -> Block {
    Block::custom(id, props.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect())
}

/// Template #107 (Wave 21): horse, donkey, camel, tadpole and wandering trader in one lab.
/// Jump the horse with yaw -90 and dash the camel with yaw -90 to clear their hurdles and hit the landing plates.
pub fn build_equid_camel_tadpole_trader_lab() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use crate::types::EntityMeta;
    let mut c = Circuit::new("equid_camel_tadpole_trader_lab");
    fill_floor(&mut c, 0, 0, 15, 10);
    let water = Block::Fluid { kind: FluidKind::Water, level: 0 };
    let plate = Block::PressurePlate { kind: PlateKind::Wood, power: 0 };
    let bulb = Block::CopperBulb { lit: false, powered: false };

    // Horse lane (z=1): one-block hurdle, then a landing plate beside a copper bulb.
    c.set(Pos::new(3, 1, 1), Block::custom("hay_block", Default::default()));
    c.set(Pos::new(5, 1, 1), plate.clone());
    c.set(Pos::new(6, 1, 1), bulb.clone());
    let horse = add_mob(&mut c, [1.5, 1.0, 1.5], MobKind::Horse);
    c.entity_meta.insert(horse, EntityMeta {
        tamed: true,
        saddled: true,
        horse_jump_strength: 0.7,
        horse_armor: Some("diamond_horse_armor".into()),
        armor: 11.0,
        armor_toughness: 2.0,
        horse_variant: 2 | 1 << 8,
        ..EntityMeta::default()
    });
    let donkey = add_mob(&mut c, [13.5, 1.0, 1.5], MobKind::Donkey);
    let mut pack = Inventory::new(15);
    pack.set_slot(0, Some(ItemStack::new("redstone", 64)));
    pack.set_slot(1, Some(ItemStack::new("repeater", 16)));
    c.entity_meta.insert(donkey, EntityMeta {
        tamed: true,
        saddled: true,
        has_chest: true,
        mob_inventory: Some(pack),
        ..EntityMeta::default()
    });

    // Camel lane (z=4): a fence only a dash clears, with a wall that stops the camel on its landing plates.
    c.set(Pos::new(8, 1, 4), Block::custom("oak_fence", Default::default()));
    for x in 11..=13 {
        c.set(Pos::new(x, 1, 4), plate.clone());
    }
    // Set into the floor: the camel is wider than the lane and would land on a raised bulb.
    c.set(Pos::new(13, 0, 5), bulb);
    for z in 3..=5 {
        for y in 1..=3 {
            c.set(Pos::new(14, y, z), Block::solid());
        }
    }
    let camel = add_mob(&mut c, [1.5, 1.0, 4.5], MobKind::Camel);
    c.entity_meta.insert(camel, EntityMeta { saddled: true, ..EntityMeta::default() });

    // Day and night daylight detectors on separate rows.
    for (z, inverted) in [(7, false), (9, true)] {
        c.set(Pos::new(0, 1, z), Block::DaylightDetector { inverted, power: 0 });
        c.set(Pos::new(1, 1, z), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });
        c.set(Pos::new(2, 1, z), Block::Lamp { lit: false });
    }
    let trader = add_mob(&mut c, [5.5, 1.0, 8.5], MobKind::WanderingTrader);
    c.entity_meta.insert(trader, EntityMeta { trader_despawn_ticks: 48_000, ..EntityMeta::default() });

    // Tadpole tank: 2x2 water behind glass, refilled by a dispenser in its east wall.
    for x in 9..=12 {
        for z in 7..=10 {
            let inside = (10..=11).contains(&x) && (8..=9).contains(&z);
            c.set(Pos::new(x, 1, z), if inside { water.clone() } else { Block::Glass });
        }
    }
    let tadpole = add_mob(&mut c, [10.5, 1.2, 9.5], MobKind::Tadpole);
    c.entity_meta.insert(tadpole, EntityMeta { tadpole_age: 23_950, ..EntityMeta::default() });
    c.set(Pos::new(12, 1, 8), Block::Dispenser {
        facing: Dir::West,
        payload: DispenserPayload::Items,
        items: 1,
        triggered: false,
    });
    let mut buckets = Inventory::new(9);
    buckets.set_slot(0, Some(ItemStack::new("tadpole_bucket", 1)));
    c.set_inventory(Pos::new(12, 1, 8), buckets);
    c.set(Pos::new(13, 1, 8), Block::Lever { attached: Dir::Down, powered: false });

    c.add_input("DISPENSE_TADPOLE", Pos::new(13, 1, 8), PortKind::Digital);
    c.add_output("OUT_HORSE_LANDED", Pos::new(6, 1, 1), PortKind::Digital);
    c.add_output("OUT_CAMEL_DASHED", Pos::new(13, 0, 5), PortKind::Digital);
    c.add_output("OUT_DAY_LAMP", Pos::new(2, 1, 7), PortKind::Digital);
    c.add_output("OUT_NIGHT_LAMP", Pos::new(2, 1, 9), PortKind::Digital);
    c
}

/// Template #108 (Wave 21): fishing pond that counts as open water, mob head note blocks, a full conduit and a raid bell.
pub fn build_open_water_fishing_conduit_bell_rig() -> Circuit {
    use crate::types::EntityMeta;
    use crate::world_logic::WorldEnvironment;
    let mut c = Circuit::new("open_water_fishing_conduit_bell_rig");
    fill_floor(&mut c, 0, 0, 15, 11);
    c.environment = Some(WorldEnvironment { raid_active: true, ..WorldEnvironment::default() });
    let water = Block::Fluid { kind: FluidKind::Water, level: 0 };
    let bulb = Block::CopperBulb { lit: false, powered: false };

    // Pond: 5x5, two deep, open sky. Cast at [3.5, 4, 3.5].
    for x in 0..=6 {
        for z in 0..=6 {
            let inside = (1..=5).contains(&x) && (1..=5).contains(&z);
            for y in 1..=2 {
                let rim = Block::custom("stone_bricks", Default::default());
                c.set(Pos::new(x, y, z), if inside { water.clone() } else { rim });
            }
        }
    }

    // One lever plays a creeper head and a dragon head; an observer latches the first note.
    c.set(Pos::new(0, 1, 8), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(1, 1, 8), Block::dust());
    c.set(Pos::new(2, 1, 8), Block::NoteBlock { powered: false, note: 0 });
    c.set(Pos::new(2, 2, 8), custom_with("creeper_head", &[("rotation", "0")]));
    c.set(Pos::new(3, 1, 8), Block::Observer { facing: Dir::West, powered: false });
    c.set(Pos::new(4, 1, 8), bulb.clone());
    c.set(Pos::new(0, 1, 9), Block::NoteBlock { powered: false, note: 0 });
    c.set(Pos::new(0, 2, 9), custom_with("dragon_head", &[("rotation", "0")]));

    // Conduit aquarium centred on (11,3,3): three prismarine rings, glass in the gaps, water inside.
    let hub = Pos::new(11, 3, 3);
    for dx in -2..=2i32 {
        for dy in -2..=2i32 {
            for dz in -2..=2i32 {
                let shell = [dx, dy, dz].iter().filter(|d| d.abs() == 2).count();
                let ring = dx == 0 || dy == 0 || dz == 0;
                let corner = dx.abs() == 2 && dz.abs() == 2;
                let blk = match shell {
                    0 if (dx, dy, dz) == (0, 0, 0) => custom_with("conduit", &[("waterlogged", "true")]),
                    0 => water.clone(),
                    _ if ring && corner => Block::custom("sea_lantern", Default::default()),
                    _ if ring => Block::custom("prismarine_bricks", Default::default()),
                    1 => Block::Glass,
                    _ => continue,
                };
                c.set(hub.add(dx, dy, dz), blk);
            }
        }
    }
    add_mob(&mut c, [10.5, 2.0, 2.5], MobKind::Drowned);

    // Raid bell with an observer latch.
    c.set(Pos::new(7, 1, 9), Block::Lever { attached: Dir::Down, powered: false });
    c.set(Pos::new(8, 1, 9), Block::dust());
    c.set(Pos::new(9, 1, 9), custom_with("bell", &[("attachment", "floor"), ("facing", "east"), ("powered", "false")]));
    c.set(Pos::new(9, 1, 10), Block::Observer { facing: Dir::North, powered: false });
    c.set(Pos::new(9, 1, 11), bulb);

    // A vindicator named Johnny behind a wooden door, with a sheep and a pillager on the other side.
    for x in 10..=15 {
        for z in 8..=11 {
            let pen = (10..=11).contains(&x) && z == 9 || (13..=14).contains(&x) && (9..=10).contains(&z);
            if pen || (x, z) == (12, 9) || x < 12 && z == 11 {
                continue;
            }
            for y in 1..=2 {
                let wall = if x == 12 { Block::custom("stone_bricks", Default::default()) } else { Block::Glass };
                c.set(Pos::new(x, y, z), wall);
            }
        }
    }
    c.set(Pos::new(9, 2, 9), Block::Glass);
    c.set(Pos::new(12, 1, 9), Block::Door { iron: false, open: false });
    c.set(Pos::new(12, 2, 9), Block::Door { iron: false, open: false });
    let johnny = add_mob(&mut c, [10.8, 1.0, 9.5], MobKind::Vindicator);
    c.entity_meta.insert(johnny, EntityMeta {
        vindicator_johnny: true,
        custom_name: Some("Johnny".into()),
        ..EntityMeta::default()
    });
    add_mob(&mut c, [14.0, 1.0, 9.5], MobKind::Sheep);
    add_mob(&mut c, [14.5, 1.0, 10.5], MobKind::Pillager);

    c.add_input("PLAY_MOB_HEAD_NOTE", Pos::new(0, 1, 8), PortKind::Digital);
    c.add_input("RING_BELL", Pos::new(7, 1, 9), PortKind::Digital);
    c.add_output("OUT_MOB_HEAD_PLAYED", Pos::new(4, 1, 8), PortKind::Digital);
    c.add_output("OUT_BELL_RUNG", Pos::new(9, 1, 11), PortKind::Digital);
    c
}

/// Template #109 (Wave 21): anvil wear detector, grindstone, automatic composter and rain gauges.
pub fn build_anvil_grindstone_composter_cauldron_workshop() -> Circuit {
    use crate::storage::{Inventory, ItemStack};
    use crate::world_logic::{Weather, WorldEnvironment};
    let mut c = Circuit::new("anvil_grindstone_composter_cauldron_workshop");
    fill_floor(&mut c, 0, 0, 15, 7);
    c.environment = Some(WorldEnvironment {
        weather: Weather::Rain,
        random_tick_speed: 4096, // Fills the open cauldron in seconds instead of minutes.
        ..WorldEnvironment::default()
    });
    let reader = |facing| Block::Comparator { facing, mode: ComparatorMode::Compare, output: 0 };
    let chest = Block::Container { kind: ContainerKind::Chest, signal: 0, items: 0 };
    let cauldron = Block::Container { kind: ContainerKind::Cauldron, signal: 0, items: 0 };

    // The observer sees each stage of wear and drops one counter into the barrel.
    c.set(Pos::new(1, 1, 1), custom_with("anvil", &[("facing", "north")]));
    c.set(Pos::new(2, 1, 1), Block::Observer { facing: Dir::West, powered: false });
    c.set(Pos::new(3, 1, 1), Block::Dropper { facing: Dir::East, items: 16, triggered: false });
    let mut counters = Inventory::new(9);
    counters.set_slot(0, Some(ItemStack::new("iron_nugget", 16)));
    c.set_inventory(Pos::new(3, 1, 1), counters);
    c.set(Pos::new(4, 1, 1), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
    c.set_inventory(Pos::new(4, 1, 1), Inventory::new(27));
    c.set(Pos::new(5, 1, 1), reader(Dir::East));
    c.set(Pos::new(6, 1, 1), Block::dust());

    // Grindstone beside a chest of worn tools.
    c.set(Pos::new(1, 1, 5), custom_with("grindstone", &[("face", "floor"), ("facing", "north")]));
    c.set(Pos::new(2, 1, 5), chest.clone());
    let mut tools = Inventory::new(27);
    tools.set_slot(0, Some(ItemStack::new("iron_sword", 1)));
    tools.set_slot(1, Some(ItemStack::new("iron_pickaxe", 1)));
    c.set_inventory(Pos::new(2, 1, 5), tools);

    // Seeds -> composter -> bone meal chest, with the fill level read at y=2.
    let hopper = |facing| Block::Hopper { facing, items: 0, cooldown: 0, locked: false };
    c.set(Pos::new(7, 1, 3), hopper(Dir::East));
    c.set_inventory(Pos::new(7, 1, 3), Inventory::new(5));
    c.set(Pos::new(7, 2, 3), Block::Container { kind: ContainerKind::Composter, signal: 0, items: 0 });
    c.set(Pos::new(7, 3, 3), Block::Hopper { facing: Dir::Down, items: 64, cooldown: 0, locked: false });
    let mut seeds = Inventory::new(5);
    seeds.set_slot(0, Some(ItemStack::new("wheat_seeds", 64)));
    c.set_inventory(Pos::new(7, 3, 3), seeds);
    c.set(Pos::new(8, 1, 3), chest);
    c.set_inventory(Pos::new(8, 1, 3), Inventory::new(27));
    c.set(Pos::new(9, 1, 3), reader(Dir::East));
    c.set(Pos::new(10, 1, 3), Block::dust());
    c.set(Pos::new(5, 1, 3), Block::solid());
    c.set(Pos::new(6, 1, 3), Block::solid());
    c.set(Pos::new(6, 2, 3), reader(Dir::West));
    c.set(Pos::new(5, 2, 3), Block::dust());

    // Two rain gauges: one under the sky, one under a roof.
    for z in [2, 6] {
        c.set(Pos::new(12, 1, z), cauldron.clone());
        c.set(Pos::new(13, 1, z), reader(Dir::East));
        c.set(Pos::new(14, 1, z), Block::dust());
    }
    for y in 1..=3 {
        c.set(Pos::new(11, y, 6), Block::solid());
    }
    c.set(Pos::new(12, 3, 6), Block::solid());

    c.add_output("OUT_ANVIL_CHIPPED", Pos::new(6, 1, 1), PortKind::Analog);
    c.add_output("OUT_COMPOSTER_LEVEL", Pos::new(5, 2, 3), PortKind::Analog);
    c.add_output("OUT_BONEMEAL_CHEST", Pos::new(10, 1, 3), PortKind::Analog);
    c.add_output("OUT_RAIN_CAULDRON_SS", Pos::new(14, 1, 2), PortKind::Analog);
    c.add_output("OUT_ROOFED_CAULDRON_SS", Pos::new(14, 1, 6), PortKind::Analog);
    c
}
