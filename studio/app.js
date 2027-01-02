/**
 * RSEngineMC Studio Controller
 * Connects Three.js 3D Viewport + rsforge.wasm + Browser NBT + Time-Travel/Branching +
 * Causal Backtrace + Compiled JIT + Parallel Trials + Formal Verifier + Headed MC Bridge.
 */

import { WasmEngine } from './wasm_bridge.js';
import { RedstoneRenderer3D } from './renderer3d.js';
import {
  renderHotbarIcon,
  renderItemIcon,
  initMinecraftAssets,
  getBlockCatalog,
  getCatalogEntry,
  getAssetStatus,
  loadResourcePackZip,
  onAssetsUpdated,
} from './textures.js';
import {
  parseAnySchematicFile,
  parseMcfunctionText,
  inspectRegionMcaBytes,
  parseRegionMcaBytes,
  exportLitematicBytes,
  exportSchemBytes,
  exportSchemV3Bytes,
  exportStructureNbtBytes,
  exportMcstructureBytes,
  exportMcfunctionText,
  exportDatapackZipBytes,
  parseDatapackZipBytes,
  isDatapackZipBytes,
  splitMcfunction,
  buildWaterloggedSet,
  toMinecraftBlockstate,
  blockLookup,
  mergeCircuits,
  mapEntityPositions,
} from './nbt.js';

const TEMPLATE_LABELS = {
  __blank__: 'Blank Canvas (Build)',
  xor_gate: 'Compact XOR Gate',
  minecraft_piston_door: 'Minecraft 2×2 Piston Gatehouse',
  impulsesv_item_sorter: 'ImpulseSV Item Sorter',
  shulker_loader_slice: 'Shulker Box Loader',
  cpu_pipeline_32: '32-Stage CPU Pipeline',
  xor_bulky: 'Bulky XOR Gate (Compact Me)',
  unstackable_sorter: 'Unstackable Item Sorter',
  copper_bulb_tff: 'Copper Bulb T-Flip-Flop',
  sticky_piston_tff: 'Sticky Piston 1-Click Block Spitter',
  tnt_cannon: 'TNT Cannon',
  analog_compare: 'Analog Comparator',
  analog_subtractor: 'Analog Subtractor (0–15)',
  and_gate: 'AND Gate',
  bedrock_movable_chest: 'Movable Chest (Bedrock)',
  blue_ice_item_highway: 'Blue Ice Item Highway',
  cobble_generator: 'Cobblestone Generator',
  concrete_hardener: 'Concrete Hardener',
  daylight_lamp: 'Daylight Sensor Lamp',
  etho_hopper_clock: 'Etho Hopper Clock',
  glass_diode_tower: 'Glass Diode Tower',
  half_adder: 'Half Adder',
  minecart_station: 'Minecart Station',
  nontileable_dust_not: 'Non-Tileable NOT Gate',
  not_gate: 'NOT Gate (Inverter)',
  observer_clock: 'Observer Clock',
  or_gate: 'OR Gate',
  qc_bud_piston: 'Quasi-Connectivity BUD Piston',
  repeater_dlatch: 'Locked Repeater D-Latch',
  sand_gravity_door: 'Sand Gravity Door',
  slime_honey_pusher: 'Slime & Honey Piston Pusher',
  sr_latch: 'SR NOR Latch',
  target_redirect: 'Target Block Redirection',
  tileable_1wide_not: '1-Wide Tileable NOT Gate',
  wireless_sculk_bridge: 'Wireless Sculk Sensor Bridge',
  auto_wool_farm: 'Auto Sheep Wool Farm',
  minecart_unloader_station: 'Minecart Unloader Station',
  iron_golem_farm_killchamber: 'Iron Golem Farm Kill Chamber',
  bonemeal_bamboo_farm: 'Bonemeal Bamboo Farm',
  dropper_item_elevator: 'Dropper Bubble Item Elevator',
  auto_crafter_iron_blocks: '1.21 Auto-Crafter (Iron Blocks)',
  creeper_trapdoor_farm: 'Creeper-Only Trapdoor Farm',
  cobblestone_generator: 'Cobblestone Generator & Stacker',
  daylight_sensor_lamp: 'Daylight & Weather Streetlamp',
  cactus_auto_farm: 'Passive Cactus Auto Farm',
  ender_pearl_stasis_chamber: 'Ender Pearl Stasis Chunk Loader',
  copper_age_wind_shelf_sorter: '26.1 Wind Charge & Copper Shelf Sorter',
  mace_wind_cramming_trap: '1.21 Wind Charge & 24-Cart Cramming Trap',
  instant_wallstone_leafstone: '0-GT Wallstone & 1-GT Leafstone Wires',
  dripstone_lava_basalt_farm: 'Dripstone Lava Cauldron & Basalt Gen',
  beehive_froglight_smelter: 'Beehive, Froglight & Blast Furnace Farm',
  flying_machine_2way: '2-Way Auto-Bounce Flying Machine',
  java_tnt_duper: 'Java Coral-Rail TNT Duper',
  chest_boat_4hopper_unloader: '4-Hopper Chest Boat Super-Unloader',
  villager_iron_farm: 'Villager Gossip Iron Golem Farm',
  piglin_bartering_farm: 'Nether Piglin Gold Bartering Farm',
  portal_chunk_loader_rollercoaster: 'Portal Chunk Loader & Minecart Boost',
  slimestone_mbe_flying_machine: 'Carpet MBE Flying Machine (Chest/Furnace/QC)',
  qc_tree_farm_utf: 'Dustless QC Tree Farm (UTF + Leaf Crusher)',
  slimestone_interleaved_quarry: 'Interleaved Slime & Honey Quarry',
  zero_tick_update_order: '5-Wide 0-Tick Rail Update-Order Generator',
  double_piston_extender: 'Flush Double Piston Extender (ABBA)',
  instant_repeater_wire: '3-Stage 0-GT Instant Piston Repeater Wire',
  piston_feed_tape: '4-State Rotating Piston Feed Tape Ring',
  flush_2x2_jeb_door: 'Flush 2×2 Jeb Piston Door',
  '3x3_spiral_piston_door': '3×3 Spiral Piston Door',
  shulker_box_unloader_1wide: '1-Wide Shulker Box Unloader',
  calibrated_sculk_freq_decoder: 'Calibrated Sculk Frequency Decoder',
  analog_redcoder_16ch: '16-Channel Analog Redcoder',
  instant_vertical_droppervator: 'Instant Vertical Dropper Elevator',
  enderman_xp_farm_endermite: 'Enderman XP Farm (Endermite Lure)',
  hopper_minecart_super_smelter: '8-Furnace Hopper Cart Super-Smelter',
  auto_crafter_honey_recycler: 'Auto-Crafter Honey & Bottle Recycler',
  slime_chunk_farm_lcg: 'Java-LCG Slime Chunk Farm & Crafter',
  auto_brewing_station: 'Auto Multi-Stage Brewing Station',
  diagonal_piston_bolt_segment: 'Diagonal Piston Bolt (20+ bps)',
  multi_item_sorter_mis_1wide: '1-Wide Multi-Item Sorter (MIS)',
  allay_nonstackable_sorter: 'Allay Non-Stackable Item Sorter',
  lightning_rod_storm_lab: 'Lightning Rod & Copper Patina Storm Lab',
  sponge_kelp_bud_lab: 'Sponge Drain, Kelp & Redstone Ore BUD Lab',
  nether_blast_chamber_lab: 'Nether Bed & Respawn Anchor Blast Lab',
  trial_potion_breeze_golem_lab: 'Trial Potions, Breeze & Copper Golem Lab',
  villager_rail_iceboat_cauldron_lab: 'Villager Rail, Ice Boat & Cauldron Lab',
  pale_garden_warden_chorus_lab: 'Pale Garden, Warden Sonic Boom & Chorus Lab',
  wither_tnt_blast_chamber_lab: 'Wither Blue-Skull, 100%-Drop TNT & Dispenser Lab',
  villager_trading_raid_trial_lab: 'Villager Cure/Breed, Raid Bell & Ominous Vault Lab',
  nether_portal_fire_anvil_lab: 'Nether Portal, Soul Fire, Anvil Chip & Scaffolding Lab',
  enchanting_turtle_enderman_lab: 'Level-30 Enchanting, Turtle Hatchery & Enderman Dodge Lab',
  slime_fox_guardian_crystal_lab: 'Slime Split, Fox Berry, Guardian Laser & End Crystal Lab',
  auto_melon_moss_campfire_farm: 'Auto Melon/Pumpkin, 7×5×7 Moss & 4-Slot Campfire Farm',
  end_portal_stronghold_trading_hall: 'Stronghold 12-Eye End Portal, Exit Shrine & Trading Hall',
  frost_honey_flaming_tripwire_lab: 'Snow Layers, Honey Slide, Flame-Arrow TNT-Cart & Tripwire Lab',
  spawner_disc_silverfish_arena: 'Mob Spawner, Skeleton Disc, Silverfish Infest & Cat Lab',
  frost_dripstone_copper_jukebox_lab: 'Frost Walker, Dripstone Cauldron, Copper Scrape & Jukebox Lab',
  nether_piglin_armadillo_ghast_arena: 'Piglin Gold Aggro, Armadillo Scute & Ghast Fireball Lab',
  witch_shulker_spider_combat_lab: 'Witch Potion, Dyed Shulker & Cave Spider Combat Lab',
  nether_gold_blaze_strider_farm: 'Nether Gold, Blaze & Cold Strider Farm',
  milestone_100_aquatic_sniffer_tnt_park: 'Milestone 100: Aquatic, Sniffer & TNT Park',
  lingering_creeper_evoker_arena: 'Lingering Potion, Creeper Swell & Evoker Fangs Arena',
  bee_goat_ravager_village_ranch: 'Beehive Harvest, Goat Ram & Ravager Stun Ranch',
  bedrock_cauldron_bookshelf_pufferfish_lab: 'Potion Cauldron, Bookshelf & Pufferfish Lab',
  jukebox_allay_parrot_duplicator: 'Jukebox, Allay Duplication & Dancing Parrot Lab',
  axolotl_guardian_trident_arena: 'Axolotl, Guardian & Loyalty Trident Arena',
  swamp_husk_snowgolem_biome_lab: 'Swamp, Husk & Snow Golem Biome Lab',
  equid_camel_tadpole_trader_lab: 'Horse, Camel, Tadpole & Wandering Trader Lab',
  open_water_fishing_conduit_bell_rig: 'Open-Water Fishing, Conduit & Raid Bell Rig',
  anvil_grindstone_composter_cauldron_workshop: 'Anvil, Grindstone, Composter & Cauldron Workshop',
};

function formatTemplateName(name) {
  if (!name) return 'Circuit';
  if (TEMPLATE_LABELS[name]) return TEMPLATE_LABELS[name];
  return name.replace(/_/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase());
}

function formatPortLabel(name) {
  const cname = state?.circuit?.name || '';
  if (cname === 'allay_nonstackable_sorter') {
    const scoped = {
      CHIME: 'Note Block Chime',
      DISPENSE: 'Dispense Items',
      SORTED_SWORD: 'Sorted Sword',
      OVERFLOW_OUT: 'Overflow Out',
    };
    if (scoped[name]) return scoped[name];
  } else if (cname === 'lightning_rod_storm_lab') {
    const scoped = {
      STRIKE_TRIG: 'Lightning Strike',
      STRIKE_LATCH: 'Strike Latch',
      ROD_PULSE: 'Rod Pulse',
    };
    if (scoped[name]) return scoped[name];
  } else if (cname === 'sponge_kelp_bud_lab') {
    const scoped = {
      PUSH_SPONGE: 'Push Sponge',
      GROW_KELP: 'Grow Kelp',
      HARVEST_KELP: 'Harvest Kelp',
      EXTINGUISH: 'Extinguish Fire',
      SPONGE_WET: 'Wet Sponge',
      ORE_BUD: 'Redstone Ore BUD',
      CAMPFIRE_OUT: 'Campfire Out',
    };
    if (scoped[name]) return scoped[name];
  } else if (cname === 'nether_blast_chamber_lab') {
    const scoped = {
      CHARGE_ANCHOR: 'Charge Anchor',
      ANCHOR_SIGNAL: 'Anchor Signal',
      BLAST_LATCH: 'Blast Latch',
      BED_DETONATED: 'Bed Detonated',
    };
    if (scoped[name]) return scoped[name];
  } else if (cname === 'trial_potion_breeze_golem_lab') {
    const scoped = {
      SPLASH_POTION: 'Splash Potion',
      KILL_PULSE: 'Kill Pulse',
      FIRE_ARROW: 'Fire Arrow',
      BUILD_GOLEM: 'Build Golem',
      WIND_DEATH_LATCH: 'Wind Death Latch',
      DEFLECT_HIT: 'Deflect Hit',
      BREEZE_BULB: 'Breeze Bulb',
      STATUE_POSE: 'Statue Pose',
    };
    if (scoped[name]) return scoped[name];
  } else if (cname === 'villager_rail_iceboat_cauldron_lab') {
    const scoped = {
      LAUNCH_VILLAGER: 'Launch Villager',
      LAUNCH_SORT: 'Launch Sort',
      HARVEST_EGG: 'Harvest Egg',
      RAIL_DIGITAL: 'Rail Digital',
      RAIL_ANALOG: 'Rail Analog',
      BAY_OCCUPIED: 'Bay Occupied',
      LONG_COAST: 'Long Coast',
      BLUE_FINISH: 'Blue Ice Finish',
      PACKED_FINISH: 'Packed Ice Finish',
      CAULDRON_LVL: 'Cauldron Level',
      EGG_MOVED: 'Dragon Egg Moved',
    };
    if (scoped[name]) return scoped[name];
  } else if (cname === 'pale_garden_warden_chorus_lab') {
    const scoped = {
      POKE_CREAKING: 'Poke Creaking (Resin Farm)',
      WOOL_TEST: 'Diagonal Wool DDA Test',
      PROVOKE_WARDEN: 'Provoke Warden (Sonic Boom)',
      HARVEST_CHORUS: 'Arrow Harvest Chorus Flower',
      HEART_SIGNAL: 'Creaking Heart Comparator',
      RESIN_FARMED: 'Resin Clump Grown',
      EYEBLOSSOM_OPEN: 'Eyeblossom Night Open',
      WOOL_LEAK: 'Wool Baffle Leak (0)',
      CHORUS_COLLECTED: 'Chorus Flower Barrel',
      BOBBER_PLATE: 'Fishing Bobber Plate',
    };
    if (scoped[name]) return scoped[name];
  } else if (cname === 'wither_tnt_blast_chamber_lab') {
    const scoped = {
      SUMMON_WITHER: 'Dispense 3rd Wither Skull',
      FIRE_TNT: 'Fire 100%-Drop TNT Blast',
      WAX_COPPER: 'Dispense Honeycomb Wax',
      LAUNCH_FIREWORK: 'Launch Firework Rocket',
      THROW_XP: 'Throw XP Bottle',
      BLAST_DROPS: 'Blast Chamber Drops',
      COPPER_WAXED: 'Copper Bulb Waxed',
      FIREWORK_BURST: 'Firework Explosion Detected',
    };
    if (scoped[name]) return scoped[name];
  } else if (cname === 'villager_trading_raid_trial_lab') {
    const scoped = {
      SPLASH_WEAKNESS: 'Splash Weakness Potion',
      RING_BELL: 'Ring Raid Highlight Bell',
      VAULT_PULSE: 'Vault 4-Block Proximity Pulse',
    };
    if (scoped[name]) return scoped[name];
  } else if (cname === 'nether_portal_fire_anvil_lab') {
    const scoped = {
      IGNITE_PORTAL: 'Ignite Portal',
      EXTINGUISH_PORTAL: 'Extinguish Portal',
      DROP_ANVIL: 'Drop Anvil',
      DROP_DAMAGED: 'Drop Damaged Anvil',
      COLLAPSE_SCAF: 'Collapse Scaffolding',
      PORTAL_STATE: 'Portal State',
      SCAF_LANDED: 'Scaffolding Landed',
    };
    if (scoped[name]) return scoped[name];
  } else if (cname === 'enchanting_turtle_enderman_lab') {
    const scoped = {
      DIAL_LOWER: 'Dial Lower Bookshelves',
      FIRE_ARROW: 'Fire Arrow',
      SPLASH_WATER: 'Splash Water Potion',
      EGG_HATCHED: 'Turtle Egg Hatched',
      EGG_STOMPED: 'Turtle Egg Stomped',
      ENDERMAN_TP: 'Enderman Teleported',
    };
    if (scoped[name]) return scoped[name];
  } else if (cname === 'slime_fox_guardian_crystal_lab') {
    const scoped = {
      FIRE_CRYSTAL: 'Fire End Crystal',
      BERRY_HARVESTED: 'Berry Harvested',
      SKELE_FLED: 'Skeleton Fled Wolf',
    };
    if (scoped[name]) return scoped[name];
  } else if (cname === 'auto_melon_moss_campfire_farm') {
    const scoped = {
      BONEMEAL_MOSS: 'Bonemeal 7×5×7 Moss',
      HARVEST_MELON: 'Harvest Melon/Pumpkin',
      COOK_CAMPFIRE: 'Campfire Cook',
      EXTINGUISH_CAMPFIRE: 'Extinguish Campfire',
      MOSS_SPREAD: 'Moss Spread Count',
      MELON_HARVESTED: 'Melon/Pumpkin Barrel',
      CAMPFIRE_COOKED: 'Campfire Food Cooked',
    };
    if (scoped[name]) return scoped[name];
  } else if (cname === 'end_portal_stronghold_trading_hall') {
    const scoped = {
      INSERT_EYE: 'Insert 12th Ender Eye',
      RING_TRADE: 'Villager Trade Restock',
      PORTAL_LIT: 'End Portal Activated',
      FRAME_SS: 'Portal Frame Signal',
      TRADE_DISCOUNT: 'Cured Trade Discount',
    };
    if (scoped[name]) return scoped[name];
  } else if (cname === 'frost_honey_flaming_tripwire_lab') {
    const scoped = {
      FIRE_FLAME_ARROW: 'Fire Flaming Arrow',
      LAUNCH_TNT_CART: 'Launch TNT Minecart',
      TEST_TRIPWIRE: 'Tripwire Test',
      SHEARS_DISARM: 'Shears Disarm Wire',
      HOOK_PULSE: 'Tripwire Hook Pulse',
      HONEY_SLIDE: 'Honey Slide Detected',
      SNOW_FREEZE: 'Powder Snow Freeze',
    };
    if (scoped[name]) return scoped[name];
  } else if (cname === 'spawner_disc_silverfish_arena') {
    const scoped = {
      SPAWN_CYCLE: 'Spawner Cycle',
      FIRE_DISC: 'Skeleton Disc Shot',
      INFEST_TRIG: 'Silverfish Infest',
      CAT_LURE: 'Cat Creeper Repel',
      DISC_OUT: 'Music Disc Hopper',
      SPAWNER_ACTIVE: 'Spawner Active',
    };
    if (scoped[name]) return scoped[name];
  } else if (cname === 'frost_dripstone_copper_jukebox_lab') {
    const scoped = {
      WALK_FROST: 'Frost Walker Step',
      DRIP_CAULDRON: 'Dripstone Fill',
      SCRAPE_COPPER: 'Axe Scrape Copper',
      PLAY_DISC: 'Jukebox Disc Play',
      CAULDRON_SS: 'Cauldron Signal',
      JUKEBOX_SS: 'Jukebox Signal',
    };
    if (scoped[name]) return scoped[name];
  } else if (cname === 'nether_piglin_armadillo_ghast_arena') {
    const scoped = {
      OPEN_CHEST: 'Piglin Chest Trigger',
      BRUSH_SCUTE: 'Brush Armadillo Scute',
      REFLECT_BALL: 'Reflect Ghast Fireball',
      PIGLIN_AGGRO: 'Piglin Aggro State',
      SCUTE_OUT: 'Armadillo Scute Drop',
      FIREBALL_HIT: 'Reflected Fireball Hit',
    };
    if (scoped[name]) return scoped[name];
  }
  const map = {
    FILTER_SS: 'Filter Signal',
    SORTED_SS: 'Sorted Signal',
    UNLOCKED: 'Unlocked',
    CAUGHT_SHULKER: 'Caught Shulker',
    SHULKER_SS: 'Shulker Signal',
    OR_OUT: 'OR Out',
    OUT_A: 'Out A',
    OUT_B: 'Out B',
    PUSH: 'Push',
    PULSE: 'Pulse',
    WOOL_SS: 'Wool Barrel',
    OBSERVER: 'Observer',
    SHEAR_NOW: 'Shear Now',
    CHEST_SS: 'Unloaded Chest',
    UNLOADING_RAIL: 'Station Rail',
    RETURNED: 'Returned',
    IRON_CHEST_SS: 'Iron Chest',
    SPAWN: 'Spawn Golem',
    BAMBOO_SS: 'Bamboo Barrel',
    HARVESTER: 'Harvester',
    BONEMEAL: 'Bone Meal',
    TOP_CHEST_SS: 'Top Chest',
    DROPPER_SS: 'Dropper',
    BLOCKS_SS: 'Iron Blocks',
    CRAFTER_SS: 'Crafter Fill',
    PAUSE: 'Pause Hopper',
    GUNPOWDER_SS: 'Gunpowder Barrel',
    AUTO: 'Auto Stack',
    PISTON: 'Piston',
    COBBLE_1: 'Cobble #1',
    COBBLE_2: 'Cobble #2',
    SENSOR_SS: 'Daylight Sensor',
    THRESHOLD_SS: 'Threshold Wire',
    LAMP: 'Streetlamp',
    BARREL_SS: 'Cactus Barrel',
    HOPPER_SS: 'Hopper',
    TRIGGER: state?.circuit?.name === 'pearl_stasis_chamber' ? 'Close Trapdoor' : 'Trigger',
    TRAPDOOR: 'Trapdoor',
    WIND_FIRE: 'Fire Wind Charge',
    BULB: 'Copper Bulb',
    SHELF_BIN: 'Shelf 3-Bit',
    WALL_TRIG: 'Wallstone Trigger',
    LEAF_TRIG: 'Leafstone Trigger',
    WALL_OUT: 'Wallstone Bulb',
    LEAF_OUT: 'Leafstone Bulb',
    LAVA_CAULDRON_SS: 'Lava Cauldron',
    HARVEST_HIVE: 'Harvest Hive',
    HIVE_SS: 'Hive Honey Level',
    HONEY_BARREL: 'Honeycomb Barrel',
    FROGLIGHT_SS: 'Froglight Barrel',
    SMELT_SS: 'Smelted Iron',
    LEFT_A: 'Left Trigger (0-Tick)',
    RIGHT_B: 'Right Trigger (Blocked)',
    LAUNCH: 'Launch',
    LAUNCH_SLIME: 'Launch Slime Lane',
    PUSH_HONEY: 'Push Honey Lane',
    WEST_DOCK: 'West Dock',
    EAST_DOCK: 'East Dock',
    CHEST_ARRIVED_SS: 'Arrived Chest',
    FURNACE_ARRIVED: 'Arrived Furnace',
    LOG_BASE_HARVESTED: 'Base Log',
    LOG_TOP_HARVESTED: 'Top Log',
    SAPLING_BARREL: 'Sapling Barrel',
    SLIME_EAST: 'Slime East Dock',
    HONEY_STAYED_UNGLUED: 'Honey Unstuck',
    GLAZED_STAYED: 'Glazed Non-Stick',
    CLOSE: 'Close Door',
    DOOR_BL: 'Door Bottom-Left',
    DOOR_BR: 'Door Bottom-Right',
    DOOR_TL: 'Door Top-Left',
    DOOR_TR: 'Door Top-Right',
    EXTEND: 'Extend',
    HOME: 'Home',
    EXTENDED: 'Extended',
    TRIG: 'Trigger',
    INSTANT_OUT: 'Instant Out',
    STEP: 'Step Tape',
    POS_NW: 'Pos NW',
    POS_N: 'Pos N',
    POS_E: 'Pos E',
    POS_S: 'Pos S',
    BLOOM_SEEN: 'Catalyst Bloom',
    LOCK_BRIDGE: 'Lock Bridge',
    TILT_SEEN: 'Trap Tilted',
    LOCKED_TILT: 'Locked Lane',
    CHIME: 'Play Chime',
    DONE: 'Chime Done',
    PLAY_DISC: 'Play Disc',
    JUKEBOX_IDLE_TORCH: 'Jukebox Idle',
    RABBIT_RAID_DETECTED: 'Rabbit Ate Crop',
    CORAL_DRIED: 'Coral Dried',
    DISPENSE_AXOLOTL: 'Dispense Axolotl',
    FIRE_SPECTRAL: 'Fire Spectral Arrow',
    TARGET_HIT: 'Target Hit',
    HARVEST_COCOA: 'Harvest Cocoa',
    COCOA_BARREL: 'Cocoa Barrel',
    DISPENSE_TADPOLE: 'Dispense Tadpole',
    OUT_HORSE_LANDED: 'Horse Landed',
    OUT_CAMEL_DASHED: 'Camel Dashed',
    OUT_DAY_LAMP: 'Day Lamp',
    OUT_NIGHT_LAMP: 'Night Lamp',
    PLAY_MOB_HEAD_NOTE: 'Play Mob Head Note',
    RING_BELL: 'Ring Bell',
    OUT_MOB_HEAD_PLAYED: 'Mob Head Played',
    OUT_BELL_RUNG: 'Bell Rung',
    OUT_ANVIL_CHIPPED: 'Anvil Chipped',
    OUT_BONEMEAL_CHEST: 'Bone Meal Chest',
    OUT_COMPOSTER_LEVEL: 'Composter Level',
    OUT_RAIN_CAULDRON_SS: 'Open-Sky Cauldron',
    OUT_ROOFED_CAULDRON_SS: 'Roofed Cauldron',
  };
  return map[name] || name;
}

const CARDINAL_DIRS = ['north', 'east', 'south', 'west'];
const SIX_DIRS = ['north', 'east', 'south', 'west', 'up', 'down'];
const DIRECTIONAL_KINDS = new Set(['repeater', 'comparator', 'piston', 'sticky_piston', 'observer', 'hopper', 'dropper', 'dispenser']);
const SIX_DIR_KINDS = new Set(['piston', 'sticky_piston', 'observer', 'hopper', 'dropper', 'dispenser']);
const ATTACHABLE_KINDS = new Set(['torch', 'lever', 'button']);

const DEFAULT_SPECS = {
  xor_gate: 'Y = A ^ B',
  xor_bulky: 'Y = A ^ B',
  not_gate: 'Y = !A',
  and_gate: 'Y = A & B',
  or_gate: 'Y = A | B',
  half_adder: 'S = A ^ B; C = A & B',
  full_adder: 'S = A ^ B ^ Cin; Cout = (A & B) | (Cin & (A ^ B))',
  mux_2to1: 'Y = (!S & A) | (S & B)',
  analog_subtractor: 'Y = sub(A, B)',
  ripple_adder_4bit: 'S0 = A0 ^ B0',
  cpu_pipeline_32: 'OUT_A = A; OUT_B = B; OR_OUT = A | B',
};

const VERSION_LABELS = {
  java_beta_1_7: 'Java Beta 1.7.3',
  java_1_5: 'Java 1.5–1.7',
  java_1_8: 'Java 1.8–1.10',
  java_1_11: 'Java 1.11–1.12',
  java_1_13: 'Java 1.13–1.15',
  java_1_16: 'Java 1.16–1.17',
  java_1_18: 'Java 1.18–1.20',
  java_1_21: 'Java 1.21.0–1.21.1',
  java_1_21_4: 'Java 1.21.2–1.21.8',
  java_1_21_exp: 'Java 1.21.2+ Experiments',
  java_26_1: 'Java 1.21.9–26.1 (Latest)',
  bedrock_1_21: 'Bedrock 1.21+',
};

// Placeable blocks. The first nine fill the hotbar; the rest swap in through the "all blocks" menu.
const BLOCK_LABELS = {
  dust: 'Redstone dust',
  repeater: 'Repeater',
  comparator: 'Comparator',
  torch: 'Redstone torch',
  lever: 'Lever',
  observer: 'Observer',
  piston: 'Piston',
  sticky_piston: 'Sticky piston',
  smooth_stone: 'Smooth stone',
  lamp: 'Redstone lamp',
  copper_bulb: 'Copper bulb',
  hopper: 'Hopper',
  button: 'Stone button',
  target: 'Target block',
  redstone_block: 'Redstone block',
  obsidian: 'Obsidian',
  slime: 'Slime block',
  honey: 'Honey block',
  glass: 'Glass',
  top_slab: 'Top slab',
};
const BLOCK_KINDS = Object.keys(BLOCK_LABELS);
const HOTBAR_SIZE = 9;

const PHASE_NAMES = ['Input', 'Tile tick', 'Block event', 'Block entity', 'Physics', 'Instant propagation'];
const MAX_EVENT_CHIPS = 60;

function getBlockLabel(kind) {
  if (!kind) return 'Block';
  if (BLOCK_LABELS[kind]) return BLOCK_LABELS[kind];
  const cat = getCatalogEntry(kind);
  if (cat?.name) return cat.name;
  return kind.replace(/_/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase());
}

const CONTAINER_DIRECT_TYPES = new Set([
  'barrel', 'chest', 'trapped_chest', 'copper_chest', 'furnace', 'blast_furnace', 'smoker',
  'lectern', 'composter', 'cauldron', 'crafter', 'shulker_box', 'shelf',
]);
const STORAGE_INV_TYPES = new Set([
  'hopper', 'dropper', 'dispenser', 'container', 'barrel', 'chest', 'trapped_chest',
  'copper_chest', 'furnace', 'blast_furnace', 'smoker', 'crafter', 'shulker_box', 'shelf',
  'brewing_stand', 'chiseled_bookshelf', 'jukebox', 'decorated_pot',
]);

function isLecternBlock(blk) {
  return !!blk && (blk.type === 'lectern' || (blk.type === 'container' && blk.kind === 'lectern'));
}

function isStorageContainer(blk) {
  if (!blk) return false;
  if (isLecternBlock(blk)) return false;
  return STORAGE_INV_TYPES.has(blk.type) || blk.type?.endsWith('_shulker_box');
}

const isDaylightInverted = (blk) => !!(blk?.inverted || blk?.props?.inverted === 'true');
/** The engine reads the top-level flag, exporters and the renderer may read the block state: keep both in step. */
const daylightPatch = (blk, inverted) => ({ inverted, props: { ...(blk.props || {}), inverted: String(inverted) } });

const WALL_HUNG_KINDS = new Set(['ladder', 'tripwire_hook']);

function isDirectionalBlock(kind) {
  if (DIRECTIONAL_KINDS.has(kind) || WALL_HUNG_KINDS.has(kind)) return true;
  const cat = getCatalogEntry(kind);
  if (!cat) return false;
  if (cat.shape === 'stairs' || cat.shape === 'chest' || cat.shape === 'lectern' || cat.shape === 'door' || cat.shape === 'trapdoor' || cat.shape === 'gate' || cat.shape === 'anvil') return true;
  if (kind.endsWith('_log') || kind.endsWith('_wood') || kind.endsWith('_stem') || kind.endsWith('_pillar') || kind === 'hay_block' || kind === 'basalt' || kind === 'bone_block') {
    return true;
  }
  if (
    kind.endsWith('_glazed_terracotta') || kind === 'chiseled_bookshelf' || kind === 'barrel' ||
    kind === 'furnace' || kind === 'blast_furnace' || kind === 'smoker' || kind === 'crafter' ||
    kind === 'loom' || kind === 'beehive' || kind === 'bee_nest' || kind === 'carved_pumpkin' ||
    kind === 'jack_o_lantern' || kind === 'vault' || kind === 'calibrated_sculk_sensor' ||
    kind === 'stonecutter' || kind === 'grindstone' || kind === 'end_portal_frame' || kind === 'bell' ||
    kind.endsWith('command_block')
  ) {
    return true;
  }
  return false;
}

const state = {
  engine: null,
  cosmetics: new Map(),
  raidActive: false,
  traderSpawning: false,
  mountUi: { power: 100, armor: 'diamond_horse_armor', rider: '' },
  nameEdit: null,
  lastBobberId: null,
  workshop: { mode: 'anvil', result: null },
  renderer: null,
  circuit: null,
  originalCircuit: null,
  optimizedCircuit: null,
  showingBefore: false,
  beforeAfterSource: null,
  beforeAfterObjective: null,
  lastWorldLogicOpt: null,
  lastCannonReport: null,
  cannonPreviewActive: false,
  lastMaceReport: null,
  _maceDebounceTimer: 0,
  version: 'java_1_21_4',
  timelineId: null,
  tlState: null,
  blockByPos: new Map(),
  _blocksDirty: false,
  allTemplates: [],
  allVersions: [],
  diffScope: 'core',
  tplGalleryCat: 'all',
  tplGalleryTag: 'all',
  tplGalleryQuery: '',
  tplGalleryFocusIdx: -1,
  tplFavorites: new Set(),
  _tplMetaCache: new Map(),
  lastBenchRows: null,
  jitId: null,
  tool: 'interact',
  placeFacing: 'east',
  manualFacing: false,
  breakpoints: [],
  lastBreakpointHit: null,
  _nextBpId: 1,
  finder: { query: '', filter: 'all', matches: [], index: -1, keepHighlights: false },
  hotbar: BLOCK_KINDS.slice(0, HOTBAR_SIZE),
  slot: HOTBAR_SIZE - 1,
  selectedPos: null,
  selectedInvSlot: null,
  loadedTemplateId: null,
  loadedTemplateClean: false,
  playing: false,
  playRaf: 0,
  visualTrials: [],
  trialMode: 'blocks',
  browserCat: 'all',
  browserQuery: '',
  browserRenderedCount: 0,
  browserFiltered: [],
  codeLang: 'pseudocode',
  decompileReport: null,
  decompileTimer: null,
  decompileDirty: false,
  lightOverlayActive: false,
  subtickOverlayActive: false,
  lastSubtickEvents: [],
  worldLogicReport: null,
  _worldLogicReqSeq: 0,
  _lastSubtickDomMs: 0,
  _lastSubtickSummary: '',
  _subtickDirty: false,
  _entitiesDirty: false,
  _entitiesSig: '',
  _inspectorDirty: false,
  _inspectorSig: '',
  undoStack: [],
  redoStack: [],
  worldSeed64: 0n,
  worldSeedRaw: '0',
  chunkBordersVisible: false,
  layerGuide: { active: false, y: 0, minY: 0, maxY: 0, ghostPrev: true },
  bomScope: 'total',
  bomLayerY: 'all',
  bomHighlightKey: null,
  tickDiffPin: null,
  redstoneNetActive: false,
  measure: { a: null, b: null },
  region: { a: null, b: null, clipboard: null },
  diffBaseline: null,
  schematicDiff: null,
  diffFilter: { added: true, removed: true, modified: true },
  expandedDiffKey: null,
  quickXrayActive: false,
  quickXrayPrevSolid: 100,
  heatmapMode: 'off',
  heatmapBadges: false,
  heatmapPeakPos: null,
  activityCounts: new Map(),
  bookmarks: [],
  subtickFilter: { phases: [true, true, true, true, true, true], query: '', matchIdx: -1 },
  activeProjectId: null,
  draftTimer: 0,
  profiler: {
    msptSamples: [],
    drawCallSamples: [],
    entitySamples: [],
    peakMspt: 0,
    phaseCounts: [0, 0, 0, 0, 0, 0],
    lastPhaseGt: -1,
    lastUiMs: 0,
  },
  mcaPicker: {
    buf: null,
    fileName: '',
    info: null,
    merge: false,
    selectedChunk: null,
  },
  ssCalc: {
    mode: 'compare',
    rear: 12,
    side: 5,
    container: 'chest',
    target: 8,
    stackSize: 64,
  },
  abCompare: {
    circuitA: null,
    labelA: 'Build A',
    circuitB: null,
    labelB: 'Build B',
    overlayVisible: true,
    mode: 'baseline',
  },
  sliceHud: {
    open: false,
    axis: 'y',
    bounds: { x: [0, 10], y: [0, 10], z: [0, 10] },
    cut: { x: null, y: null, z: null },
    flip: { x: false, y: false, z: false },
  },
  cmdPalette: {
    query: '',
    items: [],
    activeIndex: 0,
  },
  cameraViewpoints: [],
  activeCameraPreset: null,
  lastDelayMatrix: null,
};

// --- DOM helpers ---
const $ = (id) => document.getElementById(id);
const JIT_LOG_IDLE = $('jitLog').textContent;
const VERIFY_IDLE = $('verifyOutput').textContent;
const TRIALS_IDLE = $('trialResultsList').textContent;
const WORLD_LOGIC_IDLE = $('worldLogicSummary')?.textContent || '';

function isSidebarVisible() {
  const shell = $('appShell');
  return !shell.classList.contains('panel-hidden') && !shell.classList.contains('panel-collapsed');
}

function isInspectorVisible() {
  return isSidebarVisible() && !$('tab-inspector').hidden;
}

function isCodeTabVisible() {
  return isSidebarVisible() && !$('tab-code').hidden;
}

/** Build an element. Children are appended as text, so names from imported files are never parsed as HTML. */
function h(tag, props = {}, ...children) {
  const el = document.createElement(tag);
  for (const [key, val] of Object.entries(props)) {
    if (val === null || val === undefined || val === false) continue;
    if (key.startsWith('on')) el[key] = val;
    else el.setAttribute(key, val === true ? '' : val);
  }
  el.append(...children.flat().filter((c) => c !== null && c !== undefined && c !== false));
  return el;
}

function svg(tag, attrs = {}, ...children) {
  const el = document.createElementNS('http://www.w3.org/2000/svg', tag);
  for (const [key, val] of Object.entries(attrs)) el.setAttribute(key, val);
  el.append(...children);
  return el;
}

const icon = (name, cls = 'i') => svg('svg', { class: cls, 'aria-hidden': 'true' }, svg('use', { href: `#i-${name}` }));
const hint = (text) => h('p', { class: 'hint' }, text);
const kvRow = (key, val) => h('div', {}, h('dt', {}, key), h('dd', {}, val));
const samePos = (a, b) => a[0] === b[0] && a[1] === b[1] && a[2] === b[2];
const posStr = (pos) => `${pos[0]},${pos[1]},${pos[2]}`;
const fmtPos = (pos) => pos.join(', ');

/**
 * The engine keeps one bulb and one shulker box, without copper age, dye colour or lid state.
 * Studio remembers those per position and puts them back on every state it receives.
 */
function rememberCosmetics(pos, blk) {
  const key = posStr(pos);
  const id = String(blk?.props?._mc_id || blk?._mc_id || blk?.type || '').replace(/^minecraft:/, '');
  const base = id.endsWith('copper_bulb') ? 'copper_bulb' : (id.endsWith('shulker_box') || blk?.kind === 'shulker_box' ? 'shulker_box' : '');
  if (!base) { state.cosmetics.delete(key); return; }
  const mcId = id.endsWith(base) && id !== base ? id : '';
  const open = base === 'shulker_box' && !!blk.open;
  const facing = base === 'shulker_box' ? blk.props?.facing : undefined;
  if (mcId || open || facing) state.cosmetics.set(key, { base, mcId, open, facing });
  else state.cosmetics.delete(key);
}

function applyCosmetics(blk, key) {
  const c = state.cosmetics.get(key);
  if (!c || (blk.type !== c.base && blk.kind !== c.base && blk.type !== c.mcId)) return;
  if (c.mcId && blk.type !== c.mcId) blk.props = { ...(blk.props || {}), _mc_id: c.mcId };
  if (c.facing && !blk.props?.facing) blk.props = { ...(blk.props || {}), facing: c.facing };
  if (c.base === 'shulker_box') blk.open = c.open;
}

const isShulkerBox = (blk) => !!blk && (String(blk.type || '').endsWith('shulker_box') || blk.kind === 'shulker_box');

function toggleShulkerLid(blk) {
  const next = { ...blk, open: !blk.open };
  rememberCosmetics(blk.pos, next);
  state.blockByPos.set(posStr(blk.pos), next);
  state._blocksDirty = true;
  renderTimelineState(false);
  toast(`Shulker box ${next.open ? 'open' : 'closed'}`);
}

function rebuildBlockIndex(blocks) {
  state.blockByPos.clear();
  state._blocksDirty = false;
  if (!blocks) return;
  for (let i = 0; i < blocks.length; i++) {
    const b = blocks[i];
    if (!b?.pos) continue;
    const key = posStr(b.pos);
    if (state.cosmetics.size) applyCosmetics(b, key);
    state.blockByPos.set(key, b);
  }
}

function getBlocksArray() {
  if (!state.tlState) return [];
  if (state._blocksDirty || !Array.isArray(state.tlState.blocks)) {
    state.tlState.blocks = Array.from(state.blockByPos.values());
    state._blocksDirty = false;
  }
  return state.tlState.blocks;
}

function applyDeltaState(delta) {
  if (!state.tlState || !delta) return;
  const changed = delta.changed_blocks || [];
  const removed = delta.removed_positions || [];
  if (changed.length || removed.length) {
    for (let i = 0; i < removed.length; i++) {
      const rp = removed[i];
      const rk = posStr(rp);
      const prevB = state.blockByPos.get(rk);
      state.blockByPos.delete(rk);
      const rec = state.activityCounts.get(rk);
      if (rec) rec.count++;
      else state.activityCounts.set(rk, { pos: [...rp], count: 1, type: prevB?.type || 'air' });
    }
    for (let i = 0; i < changed.length; i++) {
      const b = changed[i];
      if (!b?.pos) continue;
      const ck = posStr(b.pos);
      if (b.type === 'air') state.blockByPos.delete(ck);
      else {
        if (state.cosmetics.size) applyCosmetics(b, ck);
        state.blockByPos.set(ck, b);
      }
      const rec = state.activityCounts.get(ck);
      if (rec) { rec.count++; rec.type = b.type; }
      else state.activityCounts.set(ck, { pos: [...b.pos], count: 1, type: b.type });
    }
    state._blocksDirty = true;
  }
  state.tlState.gt = delta.gt;
  state.tlState.max_gt = delta.max_gt;
  state.tlState.active_branch = delta.active_branch;
  state.tlState.keyframe_count = delta.keyframe_count;
  state.tlState.version = delta.version;
  state.tlState.quiescent = delta.quiescent;
  state.tlState.burnout_count = delta.burnout_count;
  state.tlState.items_lost = delta.items_lost;
  state.tlState.pending_ticks = delta.pending_ticks;
  state.tlState.outputs = delta.outputs;
  state.tlState.entities = delta.entities;
  state.tlState.inventories = delta.inventories;
  state.tlState.branches = delta.branches;
  state.tlState.edit_ticks = delta.edit_ticks;
  state.tlState.last_note_played = delta.last_note_played ?? null;
  state.tlState.active_bells = delta.active_bells || [];
  state.tlState.villages = delta.villages || [];
  if (delta.raid_active !== undefined) state.tlState.raid_active = delta.raid_active;
  if (delta.trader_spawning !== undefined) state.tlState.trader_spawning = delta.trader_spawning;
  state.tlState.subtick_stage = 'idle';
  state.tlState.subtick_step = null;
}
const plural = (n, word) => `${n} ${word}${n === 1 ? '' : 's'}`;
const fileBase = (name) => (name || 'rsenginemc_circuit').replace(/[^a-zA-Z0-9_-]/g, '_');

function announceSr(msg) {
  const sr = $('srAnnounce');
  if (!sr) return;
  sr.textContent = '';
  requestAnimationFrame(() => { sr.textContent = String(msg || ''); });
}

function toast(msg, ms = 2600) {
  const el = $('toast');
  el.textContent = msg;
  el.classList.add('show');
  clearTimeout(toast._t);
  toast._t = setTimeout(() => el.classList.remove('show'), ms);
  announceSr(msg);
}

/** Status readouts are a small dot plus text; tone is 'pass' | 'warn' | 'fail' | ''. */
function setStatus(id, text, tone = '') {
  $(id).textContent = text;
  $(id).dataset.tone = tone;
}

function setPressed(buttons, isActive) {
  for (const btn of buttons) btn.setAttribute('aria-pressed', String(isActive(btn)));
}

/** Wrap an engine-backed handler so failures surface as a toast instead of dying in the console. */
function guard(fn) {
  return async (...args) => {
    if (!state.engine) return toast('The engine is still loading.');
    try {
      await fn(...args);
    } catch (err) {
      console.error(err);
      toast(`Error: ${err.message}`, 4000);
    }
  };
}

/** Disable a button and swap its label while work runs, yielding once so the label paints first. */
async function withBusy(id, label, fn) {
  const btn = $(id);
  const text = btn.querySelector('span') || btn;
  const idle = text.textContent;
  btn.disabled = true;
  text.textContent = label;
  try {
    await new Promise((resolve) => setTimeout(resolve, 20));
    return await fn();
  } finally {
    btn.disabled = false;
    text.textContent = idle;
  }
}

function downloadBlob(blob, filename) {
  const url = URL.createObjectURL(blob);
  const a = h('a', { href: url, download: filename });
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

function formatTps(tps) {
  if (!isFinite(tps) || tps <= 0) return '--';
  if (tps >= 1e6) return `${(tps / 1e6).toFixed(2)}M TPS`;
  if (tps >= 1e3) return `${(tps / 1e3).toFixed(1)}K TPS`;
  return `${Math.round(tps)} TPS`;
}

/** Page-lifetime observers and timers, released when the page is really going away. */
const pageCleanups = [];

function observeResize(el, cb) {
  const ro = new ResizeObserver(cb);
  ro.observe(el);
  pageCleanups.push(() => ro.disconnect());
}

function onPageHide(e) {
  stopPlayback();
  // A persisted page sits in the back/forward cache and comes back with its state, so keep everything.
  if (e.persisted) return;
  for (const fn of pageCleanups.splice(0)) fn();
  state.engine?.terminateWorkers?.();
  state.renderer?.dispose();
}

// --- Circuit & Timeline Management ---

function getCurrentLiveCircuit() {
  if (!state.circuit) return null;
  const blocks = state.tlState ? getBlocksArray() : (state.circuit.blocks || []);
  const occupied = new Set(blocks.map((b) => b.pos.join(',')));
  return {
    ...state.circuit,
    blocks,
    inputs: (state.circuit.inputs || []).filter((p) => occupied.has(p.pos.join(','))),
    outputs: (state.circuit.outputs || []).filter((p) => occupied.has(p.pos.join(','))),
    inventories: state.tlState?.inventories || state.circuit.inventories,
    entities: state.tlState?.entities || state.circuit.entities,
  };
}

// --- Deterministic 64-Bit World Seed & Exact Java-LCG / Bedrock-MT19937 Slime Chunk Oracle ---
function javaStringHashCode(str) {
  let h = 0;
  for (let i = 0; i < str.length; i++) {
    h = (Math.imul(31, h) + str.charCodeAt(i)) | 0;
  }
  return BigInt(h);
}

function parseWorldSeedInput(raw) {
  const s = String(raw ?? '').trim();
  if (!s || s === '0') {
    return { seed64: 0n, numSeed: 0, timelineSeed: 0, rawText: '0', isText: false };
  }
  let seed64 = 0n;
  let isText = false;
  if (/^-?\d+$/.test(s)) {
    try {
      seed64 = BigInt.asIntN(64, BigInt(s));
    } catch {
      seed64 = javaStringHashCode(s);
      isText = true;
    }
  } else {
    seed64 = javaStringHashCode(s);
    isText = true;
  }
  const numSeed = Number(BigInt.asIntN(53, seed64));
  const timelineSeed = seed64 < 0n ? Number(BigInt.asUintN(53, seed64)) : Number(BigInt.asUintN(53, seed64));
  return { seed64, numSeed, timelineSeed, rawText: isText ? s : seed64.toString(), isText };
}

/** Exact Minecraft Java Edition WorldgenRandom.seedSlimeChunk (BigInt 64-bit LCG). */
function isJavaSlimeChunk(seed64, cx, cz) {
  const bx = BigInt(cx | 0);
  const bz = BigInt(cz | 0);
  const s = BigInt.asIntN(64,
    BigInt.asIntN(64, seed64)
    + BigInt.asIntN(64, BigInt.asIntN(32, bx * bx * 0x4c1906n))
    + BigInt.asIntN(64, BigInt.asIntN(32, bx * 0x5ac0dbn))
    + BigInt.asIntN(64, BigInt.asIntN(32, bz * bz)) * 0x4307a7n
    + BigInt.asIntN(64, BigInt.asIntN(32, bz * 0x5f24fn))
  ) ^ 0x3ad8025fn;
  const mask48 = (1n << 48n) - 1n;
  let rng = (s ^ 0x5deece66dn) & mask48;
  while (true) {
    rng = (rng * 0x5deece66dn + 0xbn) & mask48;
    const bits = Number(rng >> 17n);
    const val = bits % 10;
    if (bits - val + 9 >= 0) return val === 0;
  }
}

/** Exact Minecraft Bedrock Edition MT19937 Slime Chunk algorithm (seed-independent). */
function isBedrockSlimeChunk(cx, cz) {
  const ucx = (cx | 0) >>> 0;
  const ucz = (cz | 0) >>> 0;
  const seed = (Math.imul(ucx, 0x1f1f1f1f) ^ ucz) >>> 0;
  const mt = new Uint32Array(624);
  mt[0] = seed;
  for (let i = 1; i < 624; i++) {
    mt[i] = (Math.imul(1812433253, mt[i - 1] ^ (mt[i - 1] >>> 30)) + i) >>> 0;
  }
  const y0 = (mt[0] & 0x80000000) | (mt[1] & 0x7fffffff);
  let y = (mt[397] ^ (y0 >>> 1) ^ ((y0 & 1) ? 0x9908b0df : 0)) >>> 0;
  y ^= y >>> 11;
  y ^= (y << 7) & 0x9d2c5680;
  y ^= (y << 15) & 0xefc60000;
  y ^= y >>> 18;
  return ((y >>> 0) % 10) === 0;
}

function getBuildOriginChunk() {
  const blocks = state.tlState ? getBlocksArray() : (state.circuit?.blocks || []);
  if (!blocks.length) return [0, 0];
  let sumX = 0, sumZ = 0;
  for (let i = 0; i < blocks.length; i++) {
    sumX += blocks[i].pos[0];
    sumZ += blocks[i].pos[2];
  }
  return [Math.floor(sumX / blocks.length / 16), Math.floor(sumZ / blocks.length / 16)];
}

function isSlimeChunkAt(cx, cz) {
  if ($('envSlimeChunk')?.checked) return true;
  if (String(state.version || '').startsWith('bedrock')) return isBedrockSlimeChunk(cx, cz);
  return isJavaSlimeChunk(state.worldSeed64, cx, cz);
}

function updateSlimeChunkOracleUI() {
  const pill = $('slimeChunkPill');
  if (!pill) return;
  const [cx, cz] = getBuildOriginChunk();
  const isBedrock = String(state.version || '').startsWith('bedrock');
  const overrideOn = !!$('envSlimeChunk')?.checked;
  const isSlime = overrideOn || (isBedrock ? isBedrockSlimeChunk(cx, cz) : isJavaSlimeChunk(state.worldSeed64, cx, cz));
  pill.dataset.slime = String(isSlime);
  const modeTag = overrideOn ? 'Override' : (isBedrock ? 'Bedrock MT' : 'Java LCG');
  pill.textContent = `Chunk (${cx},${cz}): ${isSlime ? 'SLIME CHUNK' : 'Not slime chunk'} (${modeTag})`;
  if (state.chunkBordersVisible) {
    state.renderer?.setChunkBordersVisible(true, isSlimeChunkAt);
  }
}

function findNextSlimeSeed() {
  const [cx, cz] = getBuildOriginChunk();
  let candidate = state.worldSeed64 + 1n;
  for (let i = 0; i < 10000; i++) {
    if (isJavaSlimeChunk(candidate, cx, cz)) break;
    candidate += 1n;
  }
  const parsed = setWorldSeedInputs(candidate.toString());
  if (state.circuit) {
    state.circuit.environment = getSelectedWorldEnvironment();
    openCircuit(state.circuit, { resetCamera: false, preserveLightOverlay: state.lightOverlayActive, seed: parsed.timelineSeed });
  }
  toast(`Found slime chunk seed ${parsed.seed64.toString()} for Chunk (${cx},${cz})`);
}

function setChunkBordersVisible(visible) {
  state.chunkBordersVisible = !!visible;
  if ($('chkChunkBorders')) $('chkChunkBorders').checked = state.chunkBordersVisible;
  if ($('chkChunkBordersCam')) $('chkChunkBordersCam').checked = state.chunkBordersVisible;
  state.renderer?.setChunkBordersVisible(state.chunkBordersVisible, isSlimeChunkAt);
}

function syncWorldEnvInputs(env) {
  const timeSel = $('envTimeOfDay');
  const weatherSel = $('envWeather');
  const dimSel = $('envDimension');
  if (!timeSel || !weatherSel || !dimSel) return;
  const tod = Number(env?.time_of_day ?? 6000);
  if (tod >= 15000 || tod < 1000) timeSel.value = '18000';
  else if (tod >= 11500) timeSel.value = '12800';
  else timeSel.value = '6000';
  const w = env?.weather || 'clear';
  weatherSel.value = ['clear', 'rain', 'thunder'].includes(w) ? w : 'clear';
  const d = env?.dimension || 'overworld';
  dimSel.value = ['overworld', 'nether', 'end'].includes(d) ? d : 'overworld';
  const rtsSel = $('envRandomTickSpeed');
  if (rtsSel) {
    const rts = Number(env?.random_tick_speed ?? 3);
    rtsSel.value = rts >= 4000 ? '4096' : (rts >= 30 ? '60' : '3');
  }
  const mbeSel = $('envMovableBE');
  if (mbeSel) {
    if (env?.movable_block_entities === true) mbeSel.value = 'on';
    else if (env?.movable_block_entities === false) mbeSel.value = 'off';
    else mbeSel.value = 'auto';
  }
  const biomeSel = $('envBiome');
  if (biomeSel) {
    const b = String(env?.biome || 'plains').toLowerCase();
    const validBiomes = ['plains', 'swamp', 'desert', 'snowy_plains', 'mushroom_fields', 'deep_dark', 'jungle', 'badlands', 'savanna'];
    biomeSel.value = validBiomes.includes(b) ? b : 'plains';
  }
  const moonSel = $('envMoonPhase');
  if (moonSel) {
    const mp = Number(env?.moon_phase ?? 0);
    moonSel.value = String((Number.isFinite(mp) ? mp : 0) & 7);
  }
  if ($('envSlimeChunk')) $('envSlimeChunk').checked = !!env?.slime_chunk;
  if ($('envNetherFortress')) $('envNetherFortress').checked = !!env?.nether_fortress;
  if ($('envOceanMonument')) $('envOceanMonument').checked = !!env?.ocean_monument;
  if ($('envWitchHut')) $('envWitchHut').checked = !!env?.witch_hut;
  if ($('envPillagerOutpost')) $('envPillagerOutpost').checked = !!env?.pillager_outpost;
  setWorldSeedInputs(env?.world_seed ?? 0);
}

function getSelectedWorldEnvironment() {
  const base = state.circuit?.environment ? { ...state.circuit.environment } : {};
  const timeSel = $('envTimeOfDay');
  const weatherSel = $('envWeather');
  const dimSel = $('envDimension');
  const biomeSel = $('envBiome');
  const moonSel = $('envMoonPhase');
  const rtsSel = $('envRandomTickSpeed');
  const mbeSel = $('envMovableBE');
  const parsedSeed = getSelectedWorldSeedParsed();
  const out = {
    ...base,
    time_of_day: timeSel ? Number(timeSel.value || 6000) : (base.time_of_day ?? 6000),
    weather: weatherSel ? (weatherSel.value || 'clear') : (base.weather || 'clear'),
    dimension: dimSel ? (dimSel.value || 'overworld') : (base.dimension || 'overworld'),
    biome: biomeSel ? (biomeSel.value || 'plains') : (base.biome || 'plains'),
    moon_phase: moonSel ? ((Number(moonSel.value || 0) | 0) & 7) : ((Number(base.moon_phase ?? 0) | 0) & 7),
    random_tick_speed: rtsSel ? Number(rtsSel.value || 3) : (base.random_tick_speed ?? 3),
    world_seed: parsedSeed.numSeed,
    slime_chunk: $('envSlimeChunk') ? $('envSlimeChunk').checked : !!base.slime_chunk,
    nether_fortress: $('envNetherFortress') ? $('envNetherFortress').checked : !!base.nether_fortress,
    ocean_monument: $('envOceanMonument') ? $('envOceanMonument').checked : !!base.ocean_monument,
    witch_hut: $('envWitchHut') ? $('envWitchHut').checked : !!base.witch_hut,
    pillager_outpost: $('envPillagerOutpost') ? $('envPillagerOutpost').checked : !!base.pillager_outpost,
  };
  // Not a form field of its own here: a full environment update without it would end a running raid.
  if (state.raidActive) out.raid_active = true;
  else delete out.raid_active;
  if (state.traderSpawning) out.trader_spawning = true;
  else delete out.trader_spawning;
  if (mbeSel) {
    if (mbeSel.value === 'on') out.movable_block_entities = true;
    else if (mbeSel.value === 'off') out.movable_block_entities = false;
    else delete out.movable_block_entities;
  }
  return out;
}

function getSelectedWorldSeedParsed() {
  const el = $('envWorldSeed') || $('trialWorldSeed');
  return parseWorldSeedInput(el ? el.value : state.worldSeedRaw);
}

function getSelectedWorldSeed() {
  return getSelectedWorldSeedParsed().timelineSeed;
}

function setWorldSeedInputs(val) {
  const parsed = parseWorldSeedInput(val);
  state.worldSeed64 = parsed.seed64;
  state.worldSeedRaw = parsed.rawText;
  if ($('envWorldSeed')) $('envWorldSeed').value = parsed.rawText;
  if ($('trialWorldSeed')) $('trialWorldSeed').value = parsed.rawText;
  updateSlimeChunkOracleUI();
  return parsed;
}

function describeUndoEntry(entry) {
  if (!entry) return 'Edit';
  if (entry.label) return entry.label;
  if (entry.batch) return `Batch (${plural(entry.batch.length, 'block')})`;
  if (entry.prevInvs !== undefined) return 'Inventory edit';
  const prevT = entry.prev?.type || 'air';
  const nextT = entry.next?.type || 'air';
  const coord = entry.pos ? ` (${fmtPos(entry.pos)})` : '';
  if (prevT === 'air' && nextT !== 'air') return `Place ${getBlockLabel(entry.next?.kind || nextT)}${coord}`;
  if (prevT !== 'air' && nextT === 'air') return `Erase ${getBlockLabel(entry.prev?.kind || prevT)}${coord}`;
  return `Edit ${getBlockLabel(entry.next?.kind || nextT)}${coord}`;
}

function jumpHistoryTo(targetUndoCount) {
  if (state.timelineId === null) return;
  const target = Math.max(0, Math.min(state.undoStack.length + state.redoStack.length, Number(targetUndoCount) | 0));
  const cur = state.undoStack.length;
  if (target === cur) return;
  if (target < cur) {
    const steps = cur - target;
    for (let i = 0; i < steps; i++) undoBuildEdit();
  } else {
    const steps = target - cur;
    for (let i = 0; i < steps; i++) redoBuildEdit();
  }
  try { $('historyPopover')?.hidePopover(); } catch {}
}

function renderHistoryPopover() {
  const listEl = $('historyPopList');
  const countEl = $('historyPopCount');
  const menuBtn = $('btnHistoryMenu');
  const uLen = state.undoStack.length;
  const rLen = state.redoStack.length;
  const total = uLen + rLen;
  if (menuBtn) {
    menuBtn.textContent = String(uLen);
    menuBtn.title = `View edit history (${uLen} undo, ${rLen} redo)`;
  }
  if (countEl) countEl.textContent = `${plural(uLen, 'edit')}${rLen ? ` · ${rLen} redo` : ''}`;
  if (!listEl) return;
  if (!total) {
    listEl.replaceChildren(h('div', { class: 'hint' }, 'No edits yet. Place, erase, or modify blocks to track history.'));
    return;
  }
  // Build chronological timeline (last 20 states max, newest at top)
  const timeline = [
    ...state.undoStack.map((e, i) => ({ idx: i + 1, label: describeUndoEntry(e), isRedo: false, isCurrent: i === uLen - 1 })),
    ...state.redoStack.slice().reverse().map((e, i) => ({ idx: uLen + i + 1, label: describeUndoEntry(e), isRedo: true, isCurrent: false })),
  ];
  const recent = timeline.slice(-20).reverse();
  const rows = recent.map((item) => h('button', {
    type: 'button',
    class: `${item.isCurrent ? 'is-current' : ''}${item.isRedo ? ' is-redo' : ''}`.trim(),
    title: item.isCurrent ? 'Current state' : `Jump to edit #${item.idx}`,
    onclick: guard(() => jumpHistoryTo(item.idx)),
  },
    h('span', { class: 'history-pop-label' }, item.label),
    h('span', { class: 'dim mono' }, item.isCurrent ? 'NOW' : `#${item.idx}`)));
  rows.push(h('button', {
    type: 'button',
    class: uLen === 0 ? 'is-current' : '',
    title: 'Jump back to initial state before edits',
    onclick: guard(() => jumpHistoryTo(0)),
  },
    h('span', { class: 'history-pop-label' }, 'Initial state'),
    h('span', { class: 'dim mono' }, uLen === 0 ? 'NOW' : '#0')));
  listEl.replaceChildren(...rows);
}

function syncUndoRedoButtons() {
  const uLen = state.undoStack.length;
  const rLen = state.redoStack.length;
  const noUndo = uLen === 0;
  const noRedo = rLen === 0;
  if ($('btnUndoBuild')) $('btnUndoBuild').disabled = noUndo;
  if ($('btnRedoBuild')) $('btnRedoBuild').disabled = noRedo;
  if ($('btnHistoryUndo')) $('btnHistoryUndo').disabled = noUndo;
  if ($('btnHistoryRedo')) $('btnHistoryRedo').disabled = noRedo;
  if ($('mobileUndoBtn')) $('mobileUndoBtn').disabled = noUndo;
  if ($('mobileRedoBtn')) $('mobileRedoBtn').disabled = noRedo;
  if ($('mobileUndoCode')) $('mobileUndoCode').textContent = uLen ? `${uLen} · Ctrl+Z` : 'Ctrl+Z';
  if ($('mobileRedoCode')) $('mobileRedoCode').textContent = rLen ? `${rLen} · Ctrl+Y` : 'Ctrl+Y';
  renderHistoryPopover();
}

function recordBuildUndo(pos, prevBlk, nextBlk, label = '') {
  const entry = {
    pos: [...pos],
    prev: prevBlk ? structuredClone(prevBlk) : { type: 'air' },
    next: nextBlk ? structuredClone(nextBlk) : { type: 'air' },
  };
  entry.label = label || describeUndoEntry(entry);
  state.undoStack.push(entry);
  if (state.undoStack.length > 80) state.undoStack.shift();
  state.redoStack.length = 0;
  syncUndoRedoButtons();
}

function recordBatchUndo(batch, label = 'region edit') {
  if (!batch || !batch.length) return;
  state.undoStack.push({
    batch: batch.map((item) => ({
      pos: [...item.pos],
      prev: item.prev ? structuredClone(item.prev) : { type: 'air' },
      next: item.next ? structuredClone(item.next) : { type: 'air' },
    })),
    label,
  });
  if (state.undoStack.length > 80) state.undoStack.shift();
  state.redoStack.length = 0;
  syncUndoRedoButtons();
}

function applyBatchBlockChanges(changes, label = 'region edit', { recordUndo = true } = {}) {
  if (!changes || !changes.length || !state.circuit) return;
  const normalized = [];
  for (let i = 0; i < changes.length; i++) {
    const ch = changes[i];
    if (!ch?.pos) continue;
    const prev = ch.prev !== undefined ? ch.prev : (state.blockByPos.get(posStr(ch.pos)) || { type: 'air' });
    const next = ch.next ? { ...ch.next, pos: [...ch.pos] } : { type: 'air', pos: [...ch.pos] };
    normalized.push({ pos: [...ch.pos], prev, next });
  }
  if (!normalized.length) return;
  if (recordUndo) recordBatchUndo(normalized, label);

  const map = new Map();
  for (const b of getBlocksArray()) {
    if (b?.pos && b.type !== 'air') map.set(posStr(b.pos), structuredClone(b));
  }
  for (let i = 0; i < normalized.length; i++) {
    const { pos, next } = normalized[i];
    const k = posStr(pos);
    if (!next || next.type === 'air') {
      map.delete(k);
      pruneCircuitPortsAt(pos);
    } else {
      map.set(k, structuredClone({ ...next, pos: [...pos] }));
    }
  }
  const nextCircuit = {
    ...state.circuit,
    blocks: Array.from(map.values()),
    entities: structuredClone(state.tlState?.entities || state.circuit.entities || []),
    inventories: structuredClone(state.tlState?.inventories || state.circuit.inventories || []),
  };
  state.loadedTemplateClean = false;
  openCircuit(nextCircuit, { resetCamera: false, preserveLightOverlay: state.lightOverlayActive });
  scheduleDraftAutosave();
}

function applyInventoryUndoEntry(entry, isRedo) {
  if (!state.circuit) return;
  const invs = structuredClone(isRedo ? entry.nextInvs : entry.prevInvs);
  const blocks = getBlocksArray().map((b) => structuredClone(b));
  const blkSwap = isRedo ? entry.nextBlk : entry.prevBlk;
  if (blkSwap && entry.invPos) {
    const idx = blocks.findIndex((b) => b?.pos && samePos(b.pos, entry.invPos));
    if (idx >= 0) blocks[idx] = structuredClone({ ...blkSwap, pos: [...entry.invPos] });
  }
  const nextCircuit = {
    ...state.circuit,
    blocks,
    entities: structuredClone(state.tlState?.entities || state.circuit.entities || []),
    inventories: invs,
  };
  state.loadedTemplateClean = false;
  openCircuit(nextCircuit, { resetCamera: false, preserveLightOverlay: state.lightOverlayActive });
  if (entry.invPos) {
    state.selectedPos = [...entry.invPos];
    state.renderer?.setSelectedPos(entry.invPos);
    updateInspector(entry.invPos, true);
  }
}

function undoBuildEdit() {
  if (!state.undoStack.length || state.timelineId === null) return;
  const entry = state.undoStack.pop();
  state.redoStack.push(entry);
  if (entry.batch) {
    const rev = entry.batch.map((it) => ({ pos: it.pos, prev: it.next, next: it.prev }));
    applyBatchBlockChanges(rev, entry.label, { recordUndo: false });
    syncUndoRedoButtons();
    toast(`Undid ${entry.label || 'batch edit'} (${plural(entry.batch.length, 'block')})`);
    return;
  }
  if (entry.prevInvs !== undefined) {
    applyInventoryUndoEntry(entry, false);
    syncUndoRedoButtons();
    toast(`Undid ${entry.label || 'inventory edit'}`);
    return;
  }
  applyTimelineAction({ type: 'set_block', pos: entry.pos, block: structuredClone(entry.prev) });
  syncUndoRedoButtons();
  toast(`Undid edit at ${fmtPos(entry.pos)}`);
}

function redoBuildEdit() {
  if (!state.redoStack.length || state.timelineId === null) return;
  const entry = state.redoStack.pop();
  state.undoStack.push(entry);
  if (entry.batch) {
    applyBatchBlockChanges(entry.batch, entry.label, { recordUndo: false });
    syncUndoRedoButtons();
    toast(`Redid ${entry.label || 'batch edit'} (${plural(entry.batch.length, 'block')})`);
    return;
  }
  if (entry.nextInvs !== undefined) {
    applyInventoryUndoEntry(entry, true);
    syncUndoRedoButtons();
    toast(`Redid ${entry.label || 'inventory edit'}`);
    return;
  }
  applyTimelineAction({ type: 'set_block', pos: entry.pos, block: structuredClone(entry.next) });
  syncUndoRedoButtons();
  toast(`Redid edit at ${fmtPos(entry.pos)}`);
}

/** resetCamera marks a different layout: it also clears the selection and any results for the previous one. */
function openCircuit(circuit, { resetCamera = true, actions = null, preserveLightOverlay = false, seed = null } = {}) {
  stopPlayback();
  if (state.timelineId !== null) {
    try { state.engine.call('timeline_close', { timeline_id: state.timelineId }); } catch {}
    state.timelineId = null;
  }
  resetJit();

  state.circuit = structuredClone(circuit);
  state.cosmetics.clear();
  for (const b of state.circuit.blocks || []) if (b?.pos) rememberCosmetics(b.pos, b);
  state.nameEdit = null;
  state.decompileReport = null;
  state.decompileDirty = true;
  state._entitiesSig = '';
  state._inspectorSig = '';
  state._lastSubtickSummary = '';
  showCausalEdges([]);
  state.renderer.setDiffHighlights([]);
  if (resetCamera) {
    state.undoStack.length = 0;
    state.redoStack.length = 0;
    syncUndoRedoButtons();
    clearSelection();
    clearResults();
    clearRegionSelection(true);
    clearSchematicDiff(true);
    state.diffBaseline = null;
    if ($('schematicDiffMeta')) $('schematicDiffMeta').textContent = 'No baseline';
    state.activityCounts.clear();
  resetSimProfiler(true);
    if (!preserveLightOverlay) setLightOverlayActive(false);
  }

  const params = {
    circuit: state.circuit,
    version: state.version,
    keyframe_interval: 8,
  };
  const rawSeed = seed !== null && seed !== undefined ? Number(seed) : getSelectedWorldSeed();
  const effSeed = Number.isFinite(rawSeed) && rawSeed > 0 ? Math.floor(rawSeed) : 0;
  if (effSeed > 0) {
    params.world_seed = effSeed;
    params.bedrock_seed = effSeed;
  }
  if (actions && actions.length) params.actions = actions;
  const opened = state.engine.call('timeline_open', params);
  state.timelineId = opened.timeline_id;
  state.tlState = opened.state;
  state.lastSubtickEvents = [];
  rebuildBlockIndex(state.tlState?.blocks);
  ruler.reset();
  waveform.reset(resetCamera);

  // Update 3-axis (X/Y/Z) slice bounds & Layer Guide bounds (keep "All" unbounded so newly built blocks never clip)
  const blkList = state.tlState.blocks || [];
  let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity, minZ = Infinity, maxZ = -Infinity;
  for (let i = 0; i < blkList.length; i++) {
    const p = blkList[i]?.pos;
    if (!p) continue;
    if (p[0] < minX) minX = p[0]; if (p[0] > maxX) maxX = p[0];
    if (p[1] < minY) minY = p[1]; if (p[1] > maxY) maxY = p[1];
    if (p[2] < minZ) minZ = p[2]; if (p[2] > maxZ) maxZ = p[2];
  }
  if (!Number.isFinite(minX)) { minX = 0; maxX = 10; minY = 0; maxY = 10; minZ = 0; maxZ = 10; }
  const sliderMaxY = maxY === minY ? minY + 10 : maxY;
  $('cutMinY').min = minY; $('cutMinY').max = sliderMaxY; $('cutMinY').value = minY; $('cutMinYVal').textContent = minY;
  $('cutMaxY').min = minY; $('cutMaxY').max = sliderMaxY; $('cutMaxY').value = sliderMaxY; $('cutMaxYVal').textContent = 'All';
  state.sliceHud.bounds = {
    x: [minX, maxX === minX ? minX + 1 : maxX],
    y: [minY, maxY === minY ? minY + 1 : maxY],
    z: [minZ, maxZ === minZ ? minZ + 1 : maxZ],
  };
  state.layerGuide.minY = minY;
  state.layerGuide.maxY = maxY;
  if (resetCamera) {
    state.layerGuide.active = false;
    state.layerGuide.y = minY;
    state.bomHighlightKey = null;
    state.renderer.setBomHighlights([]);
    clearMeasure(true);
    state.sliceHud.cut = { x: null, y: null, z: null };
    state.sliceHud.flip = { x: false, y: false, z: false };
    state.renderer.setSlicePlanePreview?.({ visible: false });
  }
  state.renderer.xray.minX = -Infinity;
  state.renderer.xray.maxX = Infinity;
  state.renderer.xray.minY = -Infinity;
  state.renderer.xray.maxY = Infinity;
  state.renderer.xray.minZ = -Infinity;
  state.renderer.xray.maxZ = Infinity;
  state.renderer.xray.ghostY = null;
  if (!resetCamera) applySliceHudToXray(false);
  syncSliceHudUi();

  renderTimelineState(resetCamera);
  if (resetCamera) {
    state.breakpoints = [];
    state.lastBreakpointHit = null;
    hideBreakpointHitBanner();
  }
  refreshBreakpointPortSelect();
  renderBreakpointsList();
  syncLayerGuideUi();
  renderMaterialListBom();
  updateSlimeChunkOracleUI();
  if (state.heatmapMode !== 'off') refreshHeatmapOverlay();
  scheduleDecompile(true);
  if (state.lightOverlayActive) {
    refreshWorldLogic({ updateOverlay: true, silent: true }).catch(() => {});
  } else if ((state.tlState?.blocks || []).some((b) => b.type === 'beacon' || b.type === 'conduit' || b.type === 'enchanting_table')) {
    // Lazily populate Beacon, Conduit & Enchanting Table World-Logic inspector card on load
    refreshWorldLogic({ updateOverlay: false, silent: true }).catch(() => {});
  }
}

function syncVersionUi() {
  const verSel = $('versionSelect');
  if (verSel && [...verSel.options].some((o) => o.value === state.version)) {
    verSel.value = state.version;
  }
  const ml = $('mobileVersionLabel');
  if (ml) ml.textContent = (VERSION_LABELS[state.version] || state.version).replace(/^Java\s+/, '');
}

/** Open an unrelated circuit: load its default spec and trials, and drop the last compaction. */
function openFresh(circuit, { templateId = null, bookmarks = null, viewpoints = null } = {}) {
  state.loadedTemplateId = templateId;
  state.loadedTemplateClean = !!templateId;
  state.bookmarks = normalizeBookmarks(bookmarks || []);
  state.cameraViewpoints = normalizeCameraViewpoints(viewpoints || circuit?.camera_viewpoints || []);
  state.activeCameraPreset = null;
  state.lastDelayMatrix = null;
  state.bomLayerY = 'all';
  clearTickDiff(true);
  clearRedstoneNet(true);
  // Auto-select specialized version rules when opening 26.1 Copper Age or Bedrock templates
  if (circuit?.version && (circuit.version === 'java_26_1' || circuit.version === 'bedrock_1_21')) {
    const verSel = $('versionSelect');
    if (verSel && [...verSel.options].some((o) => o.value === circuit.version)) {
      state.version = circuit.version;
    }
  }
  syncVersionUi();
  syncWorldEnvInputs(circuit?.environment);
  openCircuit(circuit, { resetCamera: true });
  syncWeOffsetInputs();
  renderCameraViewpointsUi();
  syncCameraPresetStripUi();
  renderBookmarksUi();
  if (DEFAULT_SPECS[circuit.name]) $('specInput').value = DEFAULT_SPECS[circuit.name];
  generatePresetTrials();
  state.beforeAfterSource = null;
  state.beforeAfterObjective = null;
  $('btnToggleBeforeAfter').hidden = true;
  if ($('btnToggleSpawnProofBefore')) $('btnToggleSpawnProofBefore').hidden = true;
  $('climbSummary').replaceChildren();
  const isTntCannon = templateId === 'tnt_cannon' || circuit?.name === 'tnt_cannon';
  if ($('cannonFirePort')) {
    const defPort = circuit?.inputs?.[0]?.name || 'FIRE';
    $('cannonFirePort').value = defPort;
  }
  const cannonCard = $('tntCannonCard');
  if (cannonCard) {
    if (isTntCannon) {
      cannonCard.open = true;
      if ($('cannonAimX')) $('cannonAimX').value = '36';
      if ($('cannonAimY')) $('cannonAimY').value = '2';
      if ($('cannonAimZ')) $('cannonAimZ').value = '2';
    }
  }
}

function clearResults() {
  $('verifyOutput').textContent = VERIFY_IDLE;
  const vdb = $('versionDiffBox');
  if (vdb) {
    vdb.hidden = true;
    vdb.replaceChildren();
  }
  state.lastDelayMatrix = null;
  const dmb = $('delayMatrixBox');
  if (dmb) {
    dmb.hidden = true;
    dmb.replaceChildren();
  }
  $('trialStats').textContent = '';
  $('trialResultsList').replaceChildren(hint(TRIALS_IDLE));
  state.worldLogicReport = null;
  state.lastWorldLogicOpt = null;
  if ($('worldLogicSummary')) $('worldLogicSummary').replaceChildren(hint(WORLD_LOGIC_IDLE));
  const bcCard = $('worldBeaconConduitCard');
  if (bcCard) {
    bcCard.hidden = true;
    bcCard.classList.add('hidden');
    bcCard.replaceChildren();
  }
  state.lastCannonReport = null;
  state.cannonPreviewActive = false;
  state.renderer?.setCannonTrajectory?.(null);
  if ($('cannonStatusBadge')) $('cannonStatusBadge').textContent = 'Idle';
  if ($('cannonOutOfReachBanner')) {
    $('cannonOutOfReachBanner').hidden = true;
    $('cannonOutOfReachBanner').textContent = '';
  }
  if ($('cannonSummary')) {
    $('cannonSummary').replaceChildren(hint('Set target coordinates and click Optimize cannon to tune charge TNT count and payload repeater timing.'));
  }
  if ($('cannonChangesWrap')) {
    $('cannonChangesWrap').hidden = true;
    $('cannonChangesWrap').replaceChildren();
  }
  if ($('cannonShotsWrap')) {
    $('cannonShotsWrap').hidden = true;
    $('cannonShotsWrap').replaceChildren();
  }
  if ($('btnPreviewCannon3d')) {
    $('btnPreviewCannon3d').disabled = true;
    $('btnPreviewCannon3d').setAttribute('aria-pressed', 'false');
    $('btnPreviewCannon3d').textContent = 'Preview in 3D';
  }
  if ($('btnApplyCannon')) $('btnApplyCannon').disabled = true;
  const qt = $('btnQuickTest');
  if (qt) {
    qt.dataset.tone = '';
    $('quickTestLabel').textContent = 'Run tests';
  }
}

function _syncTimelineUi(st, blockCount, entities) {
  // Top-left HUD (clean, readable, zero cryptic FPS/branch clutter)
  const branches = st.branches || [];
  $('hudCircuitName').textContent = formatTemplateName(state.circuit?.name);
  const entWord = entities.every((e) => e.type === 'item') ? 'item' : 'entity';
  $('hudCircuitInfo').textContent =
    plural(blockCount, 'block') + (entities.length ? `, ${entities.length === 1 ? `1 ${entWord}` : `${entities.length} ${entWord === 'entity' ? 'entities' : 'items'}`}` : '');
  renderEntitiesList(entities);
  if (st.raid_active !== undefined) {
    state.raidActive = !!st.raid_active;
    if ($('envRaidActive')) $('envRaidActive').checked = state.raidActive;
  }
  if (st.trader_spawning !== undefined) {
    state.traderSpawning = !!st.trader_spawning;
    if ($('envTraderSpawning')) $('envTraderSpawning').checked = state.traderSpawning;
  }
  const showBranch = branches.length > 1;
  $('hudBranchWrap').hidden = !showBranch;
  if (showBranch) $('hudBranch').textContent = st.active_branch === 0 ? 'Main' : `Branch #${st.active_branch}`;
  renderPorts();

  // Overview scrubber. The CSS gradient needs the thumb centre, which is inset by half its 8px width.
  const maxGt = Math.max(st.max_gt || 0, st.gt || 0, 20);
  const scrubber = $('tlScrubber');
  const at = (gt) => `calc(4px + (100% - 8px) * ${(gt / maxGt).toFixed(4)})`;
  scrubber.max = maxGt;
  scrubber.value = st.gt;
  scrubber.style.setProperty('--pos', at(st.gt));
  scrubber.style.setProperty('--sim', at(st.max_gt || 0));
  const stageLabels = {
    tile_ticks: 'P1 Tile',
    block_events: 'P2 Piston',
    block_entities: 'P3 BE',
    world_physics: 'P4 Phys',
  };
  const compactStages = {
    tile_ticks: 'P1',
    block_events: 'P2',
    block_entities: 'P3',
    world_physics: 'P4',
  };
  const isCompactDock = window.innerWidth <= 560;
  const midStage = st.subtick_stage && st.subtick_stage !== 'idle'
    ? ((isCompactDock ? compactStages[st.subtick_stage] : stageLabels[st.subtick_stage]) || st.subtick_stage)
    : '';
  $('gtDisplay').textContent = isCompactDock
    ? (midStage ? `T${st.gt} ${midStage}` : `T${st.gt}/${st.max_gt}`)
    : (midStage ? `Tick ${st.gt} · ${midStage}` : `Tick ${st.gt} / ${st.max_gt}`);
  const subBtn = $('btnStepSubtick');
  if (subBtn) subBtn.dataset.midtick = String(!!midStage);
  const forkBtn = $('btnForkBranch');
  if (forkBtn) forkBtn.hidden = !((st.gt | 0) < (st.max_gt | 0));

  renderBranches();
  waveform.sample(st);
  refreshSubticks(st.gt);
  syncSubtickOverlay();
  ruler.draw();
  ruler.scheduleFill();
  if (state.selectedPos) updateInspector(state.selectedPos);
}

function renderTimelineState(frameCam = false) {
  const st = state.tlState;
  if (!st) return;
  const blocks = getBlocksArray();
  const entities = st.entities || [];

  state.renderer.updateScene(blocks, entities, st.inventories || state.circuit?.inventories || null);
  state.renderer.setActiveBells(st.active_bells);
  if (frameCam) state.renderer.frameCircuit(blocks);
  _syncTimelineUi(st, blocks.length, entities);
  if (state.heatmapMode !== 'off') refreshHeatmapOverlay();
  if (state.tickDiffPin) refreshTickDiffOverlay();
  updateChunkFootprintUi();
  refreshSimProfilerUi(false);
}

function renderTimelineDelta(delta) {
  const st = state.tlState;
  if (!st) return;
  const entities = st.entities || [];

  state.renderer.applySceneDelta(
    delta?.changed_blocks || [],
    delta?.removed_positions || [],
    entities,
    getBlocksArray,
    st.inventories || state.circuit?.inventories || null,
  );
  _syncTimelineUi(st, state.blockByPos.size, entities);
  if (state.heatmapMode !== 'off') refreshHeatmapOverlay();
  if (state.tickDiffPin) refreshTickDiffOverlay();
  refreshSimProfilerUi(false);
}

/**
 * Clean, intuitive Input toggle buttons & Output signal readouts (no confusing red/green lights).
 */
function renderPorts() {
  const st = state.tlState;
  const inputs = state.circuit.inputs || [];
  const validOutputNames = Array.isArray(state.circuit?.outputs)
    ? new Set(state.circuit.outputs.map((p) => p.name))
    : null;
  const outputs = Object.entries(st.outputs || {}).filter(([name]) => !validOutputNames || validOutputNames.has(name));
  const isAnalogIn = (p) => p.kind === 'analog' || p.analog === true;
  const isAnalogOut = (name) => {
    const portDef = (state.circuit.outputs || []).find((p) => p.name === name);
    return portDef?.kind === 'analog' || name.endsWith('_SS');
  };
  const readInput = (p) => {
    const blk = state.blockByPos.get(posStr(p.pos));
    const on = !!blk && (!!blk.powered || (blk.signal | 0) > 0);
    return { on, value: isAnalogIn(p) ? (blk?.signal ?? 0) : (on ? 1 : 0) };
  };

  const key = JSON.stringify([inputs, outputs.map(([name]) => name)]);
  if (renderPorts.key !== key) {
    renderPorts.key = key;
    $('hudInputs').replaceChildren(...inputs.map((p) => h('button', {
      class: 'port',
      title: isAnalogIn(p) ? `Click to adjust analog signal ${p.name} (0–15)` : `Click to flip ${formatPortLabel(p.name)} ON / OFF`,
      onclick: guard(() => {
        const cur = readInput(p);
        applyTimelineAction({ type: 'set_input', port: p.name, value: isAnalogIn(p) ? (cur.value + 5) % 16 : (cur.on ? 0 : 1) });
      }),
    }, h('span', { class: 'pname' }, formatPortLabel(p.name)), h('span', { class: 'pval' }))));

    $('hudOutputs').replaceChildren(...outputs.map(([name]) => {
      const analog = isAnalogOut(name);
      return h('div', {
        class: 'port',
        title: analog ? `${formatPortLabel(name)} redstone signal strength (0–15)` : `${formatPortLabel(name)} output state`,
      },
      h('span', { class: 'pname' }, formatPortLabel(name)),
      h('span', { class: 'pval' }));
    }));
  }

  inputs.forEach((p, i) => {
    const el = $('hudInputs').children[i];
    const { on, value } = readInput(p);
    el.dataset.on = String(on);
    el.querySelector('.pval').textContent = isAnalogIn(p) ? `${value}/15` : (on ? 'ON' : 'OFF');
  });
  outputs.forEach(([name, value], i) => {
    const el = $('hudOutputs').children[i];
    const analog = isAnalogOut(name);
    el.dataset.on = String(value > 0);
    el.querySelector('.pval').textContent = analog ? `${value}/15` : (value > 0 ? 'ON' : 'OFF');
  });
}

function renderBranches() {
  const st = state.tlState;
  const branches = st.branches || [];
  $('branchField').hidden = branches.length <= 1;
  const sel = $('branchSelect');
  const labels = branches.map((br) => (br.id === 0 ? 'Main timeline' : `Branch #${br.id} (from Tick ${br.forked_at_gt})`));
  const key = labels.join('\n');
  if (renderBranches.key !== key) {
    renderBranches.key = key;
    sel.replaceChildren(...branches.map((br, i) => h('option', { value: br.id }, labels[i])));
  }
  sel.value = String(st.active_branch);
}

function getFilteredSubtickEvents() {
  const evs = state.lastSubtickEvents || [];
  const f = state.subtickFilter;
  const q = String(f?.query || '').trim().toLowerCase();
  const phases = f?.phases || [true, true, true, true, true, true];
  const allPhasesOn = phases.every(Boolean);
  if (allPhasesOn && !q) return evs;
  return evs.filter((ev) => {
    const p = ev.phase | 0;
    if (p >= 0 && p < phases.length && !phases[p]) return false;
    if (!q) return true;
    const posCsv = ev.pos ? ev.pos.join(',') : '';
    const posSp = ev.pos ? ev.pos.join(' ') : '';
    const hay = `p${p} ${PHASE_NAMES[p] || ''} ${ev.kind || ''} ${ev.detail || ''} ${posCsv} ${posSp}`.toLowerCase();
    return hay.includes(q);
  });
}

function renderSubtickEvents(gt = state.tlState?.gt ?? 0) {
  const allEvs = state.lastSubtickEvents || [];
  const filtered = getFilteredSubtickEvents();
  const isFiltered = filtered.length !== allEvs.length || !!state.subtickFilter.query.trim() || !state.subtickFilter.phases.every(Boolean);
  const summaryText = isFiltered
    ? `${filtered.length}/${allEvs.length}`
    : plural(allEvs.length, 'event');
  if (state._lastSubtickSummary !== summaryText) {
    state._lastSubtickSummary = summaryText;
    $('subtickSummary').textContent = summaryText;
  }

  const strip = $('subtickStrip');
  if (!allEvs.length) {
    strip.replaceChildren(hint(`No sub-tick events at GT ${gt}. Step forward or toggle an input.`));
    if (strip.scrollLeft !== 0) strip.scrollLeft = 0;
    return;
  }
  if (!filtered.length) {
    strip.replaceChildren(hint(`0 of ${allEvs.length} events match filter at GT ${gt}.`));
    if (strip.scrollLeft !== 0) strip.scrollLeft = 0;
    return;
  }
  const activeIdx = state.subtickFilter.matchIdx;
  const shown = filtered.slice(0, MAX_EVENT_CHIPS);
  const chips = shown.map((ev, idx) => h('button', {
    class: `micro-chip p${ev.phase}${idx === activeIdx ? ' match-active' : ''}`,
    title: `Phase ${ev.phase}: ${PHASE_NAMES[ev.phase] ?? 'Unknown'}${ev.detail ? `\n${ev.detail}` : ''}`,
    onclick: guard(() => {
      state.subtickFilter.matchIdx = idx;
      if (!ev.pos) return;
      state.renderer.focusBlock(ev.pos);
      updateInspector(ev.pos);
      traceCausalAt(ev.pos);
    }),
  },
  h('span', {}, h('span', { class: 'phase' }, `P${ev.phase}`), ev.kind),
  h('span', { class: 'detail' }, [ev.pos ? fmtPos(ev.pos) : '', ev.detail || ''].filter(Boolean).join('  '))));
  if (filtered.length > MAX_EVENT_CHIPS) chips.push(hint(`+${filtered.length - MAX_EVENT_CHIPS} more`));
  strip.replaceChildren(...chips);
  const inMidTick = state.tlState?.subtick_stage && state.tlState.subtick_stage !== 'idle';
  if (activeIdx >= 0 && activeIdx < shown.length) {
    strip.children[activeIdx]?.scrollIntoView?.({ block: 'nearest', inline: 'center' });
  } else if (inMidTick) strip.scrollLeft = strip.scrollWidth;
  else if (strip.scrollLeft !== 0) strip.scrollLeft = 0;
}

function stepSubtickFilterMatch(delta) {
  const filtered = getFilteredSubtickEvents();
  if (!filtered.length) return toast('No matching sub-tick events at this tick.');
  const maxShown = Math.min(filtered.length, MAX_EVENT_CHIPS);
  let idx = state.subtickFilter.matchIdx;
  if (idx < 0 || idx >= maxShown) idx = delta > 0 ? 0 : maxShown - 1;
  else idx = (idx + delta + maxShown) % maxShown;
  state.subtickFilter.matchIdx = idx;
  renderSubtickEvents();
  const ev = filtered[idx];
  if (ev?.pos) {
    state.renderer?.focusBlock(ev.pos);
    updateInspector(ev.pos);
  }
  toast(`Event ${idx + 1}/${filtered.length}: P${ev.phase} ${ev.kind}${ev.pos ? ` (${fmtPos(ev.pos)})` : ''}`, 1800);
}

function exportSubtickEvents(fmt) {
  const gt = state.tlState?.gt ?? 0;
  const evs = getFilteredSubtickEvents();
  if (!evs.length) return toast('No matching sub-tick events to export.');
  const base = `${fileBase(state.circuit?.name)}_subticks_gt${gt}`;
  if (fmt === 'json') {
    const payload = {
      circuit: state.circuit?.name || 'circuit',
      version: state.version,
      gt,
      count: evs.length,
      events: evs,
    };
    downloadBlob(new Blob([JSON.stringify(payload, null, 2)], { type: 'application/json' }), `${base}.json`);
    toast(`Exported ${plural(evs.length, 'event')} as JSON`);
    return;
  }
  const csvEsc = (v) => {
    const s = String(v ?? '');
    return /[",\n\r]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
  };
  const lines = ['gt,phase,phase_name,kind,x,y,z,detail'];
  for (const ev of evs) {
    const p = ev.pos || ['', '', ''];
    lines.push([
      gt,
      ev.phase ?? '',
      csvEsc(PHASE_NAMES[ev.phase] || ''),
      csvEsc(ev.kind || ''),
      p[0] ?? '',
      p[1] ?? '',
      p[2] ?? '',
      csvEsc(ev.detail || ''),
    ].join(','));
  }
  downloadBlob(new Blob([lines.join('\n')], { type: 'text/csv;charset=utf-8' }), `${base}.csv`);
  toast(`Exported ${plural(evs.length, 'event')} as CSV`);
}

function refreshSubticks(gt, force = false) {
  if (state.timelineId === null) return;
  if (state.playing && !force) {
    const pending = state.tlState?.pending_ticks ?? 0;
    const lightText = pending > 0 ? `${pending} queued` : `GT ${gt}`;
    if (state._lastSubtickSummary !== lightText) {
      state._lastSubtickSummary = lightText;
      $('subtickSummary').textContent = lightText;
    }
    state._subtickDirty = true;
    return;
  }
  state._lastSubtickDomMs = performance.now();
  state._subtickDirty = false;
  const evs = state.engine.call('timeline_subticks', { timeline_id: state.timelineId, gt }).events || [];
  state.lastSubtickEvents = evs;
  state.subtickFilter.matchIdx = -1;
  recordProfilerPhases(gt, evs);
  ruler.record(gt, evs.length);
  waveform.recordPhases(gt, evs);
  renderSubtickEvents(gt);
}

// --- Wave 15: Timeline Tick Bookmarks (K, [, ]) ---
function normalizeBookmarks(list) {
  if (!Array.isArray(list)) return [];
  const byGt = new Map();
  for (const item of list) {
    const gt = Math.max(0, Math.floor(Number(item?.gt)));
    if (!Number.isFinite(gt)) continue;
    const label = String(item?.label || `GT ${gt}`).trim().slice(0, 64) || `GT ${gt}`;
    byGt.set(gt, { gt, label });
  }
  return Array.from(byGt.values()).sort((a, b) => a.gt - b.gt);
}

function renderBookmarksUi() {
  const bms = state.bookmarks || [];
  const badge = $('bmBadge');
  if (badge) {
    badge.textContent = String(bms.length);
    badge.hidden = bms.length === 0;
  }
  const curGt = state.tlState?.gt ?? 0;
  const listEl = $('bookmarkList');
  if (listEl) {
    if (!bms.length) {
      listEl.replaceChildren(hint('No tick bookmarks yet. Press K or click Pin GT to bookmark the current tick.'));
    } else {
      listEl.replaceChildren(...bms.map((bm) => h('div', { class: `bm-row${bm.gt === curGt ? ' is-current' : ''}` },
        h('button', {
          type: 'button',
          class: 'bm-jump',
          title: `Seek to GT ${bm.gt}`,
          onclick: guard(() => {
            stopPlayback();
            seekTimeline(bm.gt);
            renderBookmarksUi();
          }),
        },
          h('span', { class: 'bm-diamond', 'aria-hidden': 'true' }),
          h('span', { class: 'bm-gt mono' }, `GT ${bm.gt}`),
          h('span', { class: 'bm-label' }, bm.label)),
        h('button', {
          type: 'button',
          class: 'ghost icon-only sm',
          'aria-label': `Remove bookmark at GT ${bm.gt}`,
          title: 'Remove bookmark',
          onclick: () => {
            state.bookmarks = state.bookmarks.filter((x) => x.gt !== bm.gt);
            renderBookmarksUi();
            toast(`Removed bookmark at GT ${bm.gt}`, 1600);
          },
        }, icon('x', 'i i-sm')))));
    }
  }
  ruler.draw();
  if (waveform.open) waveform.draw();
}

function pinOrToggleBookmark(customLabel = null, { toggleIfSame = true } = {}) {
  if (!state.tlState) return;
  const gt = state.tlState.gt | 0;
  const existingIdx = state.bookmarks.findIndex((b) => b.gt === gt);
  const trimmed = customLabel !== null ? String(customLabel).trim().slice(0, 64) : '';
  if (existingIdx >= 0 && toggleIfSame && !trimmed) {
    state.bookmarks.splice(existingIdx, 1);
    renderBookmarksUi();
    toast(`Removed bookmark at GT ${gt}`, 1800);
    return;
  }
  const label = trimmed || `GT ${gt}`;
  if (existingIdx >= 0) {
    state.bookmarks[existingIdx].label = label;
  } else {
    state.bookmarks.push({ gt, label });
    state.bookmarks = normalizeBookmarks(state.bookmarks);
  }
  renderBookmarksUi();
  toast(`Bookmarked GT ${gt}${label !== `GT ${gt}` ? `: ${label}` : ''} ([ / ] to jump)`, 2000);
}

function jumpBookmark(delta) {
  const bms = state.bookmarks || [];
  if (!bms.length) return toast('No timeline bookmarks yet (press K to pin current GT).', 2000);
  const curGt = state.tlState?.gt ?? 0;
  let target = null;
  if (delta > 0) {
    target = bms.find((b) => b.gt > curGt) || bms[0];
  } else {
    for (let i = bms.length - 1; i >= 0; i--) {
      if (bms[i].gt < curGt) { target = bms[i]; break; }
    }
    if (!target) target = bms[bms.length - 1];
  }
  if (!target) return;
  stopPlayback();
  seekTimeline(target.gt);
  renderBookmarksUi();
  toast(`Bookmark GT ${target.gt}: ${target.label}`, 1800);
}

function pruneCircuitPortsAt(pos) {
  if (!state.circuit || !Array.isArray(pos)) return;
  if (Array.isArray(state.circuit.inputs)) {
    state.circuit.inputs = state.circuit.inputs.filter((p) => !samePos(p.pos, pos));
  }
  if (Array.isArray(state.circuit.outputs)) {
    state.circuit.outputs = state.circuit.outputs.filter((p) => !samePos(p.pos, pos));
  }
}

function applyTimelineAction(action, gt = null) {
  if (state.timelineId === null) return;
  if (action && ['set_block', 'insert_item', 'spawn_item', 'spawn_entity', 'set_environment'].includes(action.type)) {
    state.loadedTemplateClean = false;
  }
  if (action?.type === 'set_block' && action.block?.type === 'air' && Array.isArray(action.pos)) {
    pruneCircuitPortsAt(action.pos);
  }
  const targetGt = gt !== null ? gt : state.tlState.gt;
  const prevBranch = state.tlState.active_branch;
  const res = state.engine.call('timeline_edit_at', {
    timeline_id: state.timelineId,
    gt: targetGt,
    action,
  });
  state.tlState = res.state;
  if (action?.type === 'set_block' && Array.isArray(action.pos)) rememberCosmetics(action.pos, action.block);
  rebuildBlockIndex(state.tlState?.blocks);
  ruler.reset();
  waveform.truncateAfter(targetGt);
  if (res.branch_id !== prevBranch) toast(`Edited GT ${targetGt} in the past. Now on branch #${res.branch_id}.`);
  renderTimelineState(false);
  if (action?.type === 'set_block') {
    scheduleDecompile(false);
    scheduleDraftAutosave();
    if (state.lightOverlayActive) refreshWorldLogic({ updateOverlay: true, silent: true }).catch(() => {});
  } else if (action?.type === 'insert_item') {
    scheduleDraftAutosave();
  } else if (action?.type === 'set_environment') {
    if (state.lightOverlayActive || state.worldLogicReport) {
      refreshWorldLogic({ updateOverlay: state.lightOverlayActive, silent: true }).catch(() => {});
    }
  }
}

function _stepTimelineCore(ticks) {
  if (state.timelineId === null) return;
  const t0 = performance.now();
  if (state.tlState && state.blockByPos.size > 0) {
    try {
      const delta = state.engine.call('timeline_step_delta', { timeline_id: state.timelineId, ticks });
      const dt = Math.max(0.001, performance.now() - t0);
      recordProfilerMspt(dt / Math.max(1, ticks));
      applyDeltaState(delta);
      renderTimelineDelta(delta);
      return;
    } catch {}
  }
  state.tlState = state.engine.call('timeline_step', { timeline_id: state.timelineId, ticks });
  const dt = Math.max(0.001, performance.now() - t0);
  recordProfilerMspt(dt / Math.max(1, ticks));
  rebuildBlockIndex(state.tlState?.blocks);
  renderTimelineState(false);
}

function stepTimeline(ticks) {
  if (state.timelineId === null) return false;
  const n = Math.max(1, ticks | 0);
  if (hasArmedBreakpoints()) {
    // Step strictly 1 GT per evaluation so a breakpoint NEVER overshoots its exact trigger tick!
    for (let s = 0; s < n; s++) {
      _stepTimelineCore(1);
      const hit = evaluateBreakpoints();
      if (hit) {
        handleBreakpointHit(hit);
        return true;
      }
    }
    return false;
  }
  _stepTimelineCore(n);
  return false;
}

function stepSubtick() {
  if (state.timelineId === null) return;
  stopPlayback();
  state.renderer?.setTickInterpolation?.(1.0);
  state.tlState = state.engine.call('timeline_step_subtick', { timeline_id: state.timelineId });
  rebuildBlockIndex(state.tlState?.blocks);
  renderTimelineState(false);
  if (state.subtickOverlayActive) syncSubtickOverlay();
  const step = state.tlState?.subtick_step;
  if (step) {
    if (step.pos) state.renderer?.setSelectedPos(step.pos);
    const tail = step.finished_gt
      ? `GT ${step.gt} complete`
      : `${step.remaining_in_phase} left in ${step.phase_name}`;
    toast(`P${step.phase} ${step.phase_name}: ${step.label} (${tail})`, 2200);
  }
}

function forkTimelineAtCurrentGt() {
  if (state.timelineId === null || !state.tlState) return;
  stopPlayback();
  const targetGt = state.tlState.gt | 0;
  if (targetGt >= (state.tlState.max_gt | 0)) {
    toast('Scrub earlier in the timeline to fork a new branch.');
    return;
  }
  const blocks = getBlocksArray();
  const anchor = blocks[0];
  const action = anchor
    ? { type: 'set_block', pos: [...anchor.pos], block: structuredClone(anchor) }
    : { type: 'set_block', pos: [0, -64, 0], block: { type: 'air' } };
  const res = state.engine.call('timeline_edit_at', {
    timeline_id: state.timelineId,
    gt: targetGt,
    action,
  });
  state.tlState = res.state;
  rebuildBlockIndex(state.tlState?.blocks);
  ruler.reset();
  waveform.truncateAfter(targetGt);
  renderTimelineState(false);
  toast(`Forked Branch #${res.branch_id} at GT ${targetGt}`);
}

function seekTimeline(gt) {
  if (state.timelineId === null) return;
  state.renderer?.setTickInterpolation?.(1.0);
  state.tlState = state.engine.call('timeline_seek', { timeline_id: state.timelineId, gt: Math.max(0, gt | 0) });
  rebuildBlockIndex(state.tlState?.blocks);
  renderTimelineState(false);
}

function setPlaying(playing) {
  state.playing = playing;
  state.renderer?.setPlaybackActive?.(playing);
  $('btnPlay').classList.toggle('playing', playing);
  $('btnPlay').setAttribute('aria-label', playing ? 'Pause' : 'Play');
  const qs = $('btnQuickSim');
  if (qs) {
    qs.dataset.active = String(playing);
    $('quickSimLabel').textContent = playing ? 'Pause' : 'Simulate';
  }
}

function startPlayback(stopAtGt = null) {
  if (state.playing || state.timelineId === null) return;
  setPlaying(true);
  let last = performance.now();
  let accum = 0;
  const stepFrame = (now) => {
    if (!state.playing) return;
    const dt = Math.min(250, Math.max(0, now - last));
    last = now;
    const tps = Math.max(1, Number($('playSpeed').value || 20));
    const tickMs = 1000 / tps;
    const maxPerFrame = Math.max(4, Math.min(32, Math.ceil(tps / 15)));
    accum += dt;
    let ticks = 0;
    while (accum >= tickMs && ticks < maxPerFrame) {
      accum -= tickMs;
      ticks++;
    }
    if (stopAtGt !== null && state.tlState) {
      const rem = stopAtGt - state.tlState.gt;
      if (rem <= 0) {
        stopPlayback();
        return;
      }
      ticks = Math.min(ticks, rem);
    }
    if (ticks > 0) {
      try {
        const hitBp = stepTimeline(ticks);
        if (hitBp) return;
        if (stopAtGt !== null && state.tlState && state.tlState.gt >= stopAtGt) {
          stopPlayback();
          return;
        }
      } catch (err) {
        stopPlayback();
        toast(`Playback stopped: ${err.message}`, 4000);
        return;
      }
    }
    if (state.playing) {
      const alpha = Math.min(1, Math.max(0, accum / tickMs));
      state.renderer?.setTickInterpolation?.(alpha);
      state.playRaf = requestAnimationFrame(stepFrame);
    }
  };
  try {
    const hitBp = stepTimeline(1);
    if (hitBp) return;
    if (stopAtGt !== null && state.tlState && state.tlState.gt >= stopAtGt) {
      stopPlayback();
      return;
    }
  } catch (err) {
    stopPlayback();
    toast(`Playback stopped: ${err.message}`, 4000);
    return;
  }
  if (state.playing) {
    last = performance.now();
    state.renderer?.setTickInterpolation?.(0);
    state.playRaf = requestAnimationFrame(stepFrame);
  }
}

function stopPlayback() {
  const wasPlaying = state.playing;
  setPlaying(false);
  state.renderer?.setTickInterpolation?.(1.0);
  if (state.playRaf) {
    cancelAnimationFrame(state.playRaf);
    state.playRaf = 0;
  }
  if (wasPlaying) {
    if (state._subtickDirty && state.tlState) {
      refreshSubticks(state.tlState.gt, true);
      syncSubtickOverlay();
    }
    ruler.scheduleFill();
  }
}

const togglePlayback = () => (state.playing ? stopPlayback() : startPlayback());
const stepBy = (ticks) => {
  stopPlayback();
  state.renderer?.setTickInterpolation?.(1.0);
  if (ticks < 0) seekTimeline((state.tlState?.gt || 0) + ticks);
  else stepTimeline(ticks);
};

// --- Tick Ruler: a paged close-up of the timeline with per-tick update activity ---
const ruler = {
  TICK_W: 14,
  start: 0,
  dragging: false,
  activity: new Map(), // gt -> { count, final }; the newest tick can still gain events, so it is not final
  fillTimer: 0,
  tooSlow: false,
  _w: 0,
  _h: 0,
  _left: 0,
  _ctx: null,

  reset() {
    this.activity.clear();
    this.tooSlow = false;
  },

  record(gt, count) {
    this.activity.set(gt, { count, final: gt < state.tlState.max_gt });
  },

  /** Fetch missing activity counts for the visible ticks in short slices, only while paused. */
  scheduleFill() {
    clearTimeout(this.fillTimer);
    if (state.playing || this.tooSlow) return;
    this.fillTimer = setTimeout(() => this.fill(), 30);
  },

  fill() {
    const st = state.tlState;
    if (!st || state.timelineId === null || state.playing) return;
    const w = this._w || $('tickRuler').clientWidth;
    const last = Math.min(st.max_gt, this.start + Math.ceil(w / this.TICK_W));
    const sliceStart = performance.now();
    for (let gt = this.start; gt <= last; gt++) {
      const known = this.activity.get(gt);
      if (known && (known.final || gt >= st.max_gt)) continue;
      const callStart = performance.now();
      const sub = state.engine.call('timeline_subticks', { timeline_id: state.timelineId, gt });
      const evList = sub.events || [];
      this.record(gt, evList.length);
      waveform.recordPhases(gt, evList);
      const now = performance.now();
      if (now - callStart > 12) { this.tooSlow = true; break; }
      if (now - sliceStart > 5) {
        this.fillTimer = setTimeout(() => this.fill(), 0);
        break;
      }
    }
    this.draw();
  },

  draw() {
    const canvas = $('tickRuler');
    if (!this._w || !this._h) {
      this._w = canvas.clientWidth;
      this._h = canvas.clientHeight;
    }
    const w = this._w;
    const hgt = this._h;
    const st = state.tlState;
    if (!w || !hgt || !st) return;

    const dpr = window.devicePixelRatio || 1;
    const pw = Math.round(w * dpr);
    const ph = Math.round(hgt * dpr);
    if (canvas.width !== pw || canvas.height !== ph) { canvas.width = pw; canvas.height = ph; }
    const ctx = this._ctx || (this._ctx = canvas.getContext('2d'));
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, hgt);

    // Page the window only when the playhead leaves it, and never mid-drag (the target would run away)
    const { TICK_W } = this;
    const cols = Math.floor(w / TICK_W);
    if (!this.dragging && (st.gt < this.start || st.gt > this.start + cols - 2)) {
      this.start = Math.max(0, st.gt - Math.floor(cols / 4));
    }
    const mid = (gt) => (gt - this.start) * TICK_W + TICK_W / 2;

    const isLight = document.documentElement.dataset.theme === 'light';
    const colHatch = isLight ? '#dde2ec' : '#181b21';
    const colMajor = isLight ? '#b4bccb' : '#363b48';
    const colMinor = isLight ? '#d1d6e2' : '#252832';
    const colLabel = isLight ? '#555d6e' : '#8a909e';
    const colBar = isLight ? '#7e889b' : '#595f6d';
    const colEdit = isLight ? '#181b23' : '#e4e7ec';
    const colPlayhead = isLight ? '#0b6bcb' : '#7cc4fa';

    // Hatch the ticks that have not been simulated yet
    const simEnd = Math.max(0, (st.max_gt + 1 - this.start) * TICK_W);
    if (simEnd < w) {
      ctx.save();
      ctx.beginPath();
      ctx.rect(simEnd, 0, w - simEnd, hgt);
      ctx.clip();
      ctx.strokeStyle = colHatch;
      ctx.lineWidth = 1;
      ctx.beginPath();
      for (let x = simEnd - (simEnd % 6) - hgt; x < w; x += 6) { ctx.moveTo(x, hgt); ctx.lineTo(x + hgt, 0); }
      ctx.stroke();
      ctx.restore();
    }

    ctx.font = "10px 'JetBrains Mono', ui-monospace, 'Cascadia Mono', Consolas, monospace";
    ctx.textBaseline = 'middle';
    for (let gt = this.start; gt <= this.start + cols; gt++) {
      const x = Math.floor(mid(gt));
      const major = gt % 5 === 0;
      ctx.fillStyle = major ? colMajor : colMinor;
      ctx.fillRect(x, 0, 1, major ? 10 : 4);
      if (major) {
        ctx.fillStyle = colLabel;
        ctx.fillText(String(gt), x + 4, 7);
      }
      const count = this.activity.get(gt)?.count || 0;
      if (count) {
        const bar = Math.min(12, Math.round(2 + 2 * Math.log2(count)));
        ctx.fillStyle = colBar;
        ctx.fillRect(x - 2, hgt - bar, 5, bar);
      }
    }

    // Ticks where an input or block was edited, and where this branch forked
    ctx.fillStyle = colEdit;
    for (const gt of new Set(st.edit_ticks || [])) {
      if (gt >= this.start && gt <= this.start + cols) ctx.fillRect(Math.floor(mid(gt)) - 1, 0, 3, 3);
    }
    const branch = (st.branches || []).find((b) => b.id === st.active_branch);
    if (branch && branch.id > 0 && branch.forked_at_gt >= this.start) {
      ctx.strokeStyle = colLabel;
      ctx.setLineDash([2, 2]);
      ctx.beginPath();
      ctx.moveTo(Math.floor(mid(branch.forked_at_gt)) + 0.5, 0);
      ctx.lineTo(Math.floor(mid(branch.forked_at_gt)) + 0.5, hgt);
      ctx.stroke();
      ctx.setLineDash([]);
    }

    // Timeline Tick Bookmarks (geometric diamond markers)
    if (state.bookmarks && state.bookmarks.length) {
      for (let i = 0; i < state.bookmarks.length; i++) {
        const bm = state.bookmarks[i];
        if (bm.gt < this.start || bm.gt > this.start + cols) continue;
        const bx = Math.floor(mid(bm.gt)) + 0.5;
        ctx.strokeStyle = 'rgba(245, 158, 11, 0.55)';
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.moveTo(bx, 0);
        ctx.lineTo(bx, hgt);
        ctx.stroke();
        const cy = Math.min(hgt - 6, 13);
        const r = 3.5;
        ctx.fillStyle = '#f59e0b';
        ctx.strokeStyle = isLight ? '#ffffff' : '#0d1015';
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.moveTo(bx, cy - r);
        ctx.lineTo(bx + r, cy);
        ctx.lineTo(bx, cy + r);
        ctx.lineTo(bx - r, cy);
        ctx.closePath();
        ctx.fill();
        ctx.stroke();
        if (bm.label && bm.label !== `GT ${bm.gt}`) {
          ctx.fillStyle = isLight ? '#b45309' : '#fbbf24';
          ctx.fillText(bm.label.slice(0, 12), bx + 5, cy);
        }
      }
    }

    const px = Math.floor(mid(st.gt));
    ctx.fillStyle = colPlayhead;
    ctx.fillRect(px, 0, 1, hgt);
    ctx.fillRect(px - 3, 0, 7, 3);
    if (waveform.open) waveform.draw();
  },

  wire() {
    const canvas = $('tickRuler');
    this._w = canvas.clientWidth;
    this._h = canvas.clientHeight;
    let dragRaf = 0;
    let pendingX = null;
    const seekAtX = (clientX) => {
      const w = this._w || canvas.clientWidth;
      const cols = Math.floor(w / this.TICK_W);
      const col = Math.floor((clientX - this._left) / this.TICK_W);
      const gt = this.start + Math.max(0, Math.min(cols - 1, col));
      if (gt !== state.tlState?.gt) seekTimeline(gt);
    };
    const dragSeek = guard(seekAtX);
    canvas.onpointerdown = guard((e) => {
      if (e.button !== 0) return;
      canvas.setPointerCapture(e.pointerId);
      this.dragging = true;
      this._left = canvas.getBoundingClientRect().left;
      stopPlayback();
      seekAtX(e.clientX);
    });
    canvas.onpointermove = (e) => {
      if (!this.dragging) return;
      pendingX = e.clientX;
      if (!dragRaf) {
        dragRaf = requestAnimationFrame(() => {
          dragRaf = 0;
          const x = pendingX;
          pendingX = null;
          if (this.dragging && x !== null) dragSeek(x);
        });
      }
    };
    canvas.onpointerup = canvas.onpointercancel = () => {
      this.dragging = false;
      if (dragRaf) { cancelAnimationFrame(dragRaf); dragRaf = 0; }
      pendingX = null;
      this.draw();
      this.scheduleFill();
    };
    observeResize($('rulerWrap'), (entries) => {
      const cr = entries[0]?.contentRect;
      this._w = cr ? Math.round(cr.width) : canvas.clientWidth;
      this._h = cr ? Math.round(cr.height) : canvas.clientHeight;
      this.draw();
      this.scheduleFill();
    });
  },
};

// --- 3D Sub-Tick Update Order & Java QC/BUD Overlay ---
function syncSubtickOverlay() {
  if (!state.renderer) return;
  if (!state.subtickOverlayActive || !state.tlState) {
    state.renderer.setSubtickOverlay(null, null);
    return;
  }
  state.renderer.setSubtickOverlay(state.lastSubtickEvents || [], getBlocksArray(), {
    activeStep: state.tlState.subtick_step || null,
    enableQc: state.version !== 'bedrock_1_21',
  });
}

function setSubtickOverlayActive(active) {
  state.subtickOverlayActive = !!active;
  const topBtn = $('btnSubtickOverlay');
  if (topBtn) topBtn.setAttribute('aria-pressed', String(state.subtickOverlayActive));
  const chk = $('chkSubtickOverlay');
  if (chk) chk.checked = state.subtickOverlayActive;
  const legend = $('phaseLegend');
  if (legend) legend.hidden = !state.subtickOverlayActive;
  if (state.subtickOverlayActive && state.tlState && state.timelineId !== null) {
    refreshSubticks(state.tlState.gt, true);
  }
  syncSubtickOverlay();
}

function toggleSubtickOverlayUI() {
  const next = !state.subtickOverlayActive;
  setSubtickOverlayActive(next);
  toast(next
    ? (state.version === 'bedrock_1_21'
      ? '3D sub-tick order overlay enabled'
      : '3D sub-tick order & Java QC/BUD overlay enabled')
    : '3D sub-tick order overlay hidden');
}

// --- Docked Sub-Tick Logic-Analyzer Waveform Drawer ---
const WAVE_PHASE_COLORS = {
  1: '#d97706',
  2: '#9333ea',
  3: '#16a34a',
  4: '#0284c7',
  5: '#e11d48',
};

function extractBlockVal(blk) {
  if (!blk) return { val: 0, analog: false };
  const t = blk.type;
  if (t === 'moving_piston') return { val: -1, analog: false };
  if (t === 'dust') return { val: blk.power | 0, analog: true };
  if (t === 'comparator') return { val: blk.output | 0, analog: true };
  if (
    t === 'container' || CONTAINER_DIRECT_TYPES.has(t) || t.endsWith('_shulker_box') ||
    t === 'hopper' || t === 'dropper' || t === 'dispenser'
  ) {
    return { val: blk.signal | 0, analog: true };
  }
  if (
    t === 'daylight_detector' || t === 'target' ||
    t === 'sculk_sensor' || t === 'calibrated_sculk_sensor' || t.endsWith('_pressure_plate')
  ) {
    if (typeof blk.power === 'number') return { val: blk.power | 0, analog: true };
    return { val: blk.powered ? 1 : 0, analog: false };
  }
  if (t === 'lever' || t === 'button' || t === 'repeater' || t === 'observer') {
    return { val: blk.powered ? 1 : 0, analog: false };
  }
  if (t === 'lamp' || t === 'torch' || t === 'copper_bulb') {
    return { val: blk.lit ? 1 : 0, analog: false };
  }
  if (t === 'piston' || t === 'sticky_piston') {
    return { val: blk.extended ? 1 : 0, analog: false };
  }
  if (t === 'piston_head' || t === 'redstone_block') {
    return { val: 1, analog: false };
  }
  if (
    t === 'trapdoor' || t.endsWith('_trapdoor') ||
    t === 'iron_door' || t === 'oak_door' || t.endsWith('_door') ||
    t === 'oak_fence_gate' || t.endsWith('_fence_gate')
  ) {
    return { val: (blk.open || blk.props?.open === 'true') ? 1 : 0, analog: false };
  }
  if (typeof blk.power === 'number') return { val: blk.power | 0, analog: true };
  if (typeof blk.signal === 'number') return { val: blk.signal | 0, analog: true };
  if (blk.powered !== undefined) return { val: blk.powered ? 1 : 0, analog: false };
  if (blk.lit !== undefined) return { val: blk.lit ? 1 : 0, analog: false };
  return { val: 0, analog: false };
}

const waveform = {
  LABEL_W: 88,
  open: false,
  showPhases: true,
  pins: [], // { key, pos, label, analog }
  samples: new Map(), // gt -> Map<channelKey, number>
  phases: new Map(), // gt -> Set<number>
  goldenVcd: null, // { fileName, parsed, byChannelKey: Map<string, sig>, mismatches: number[], mismatchIdx: number }
  dragging: false,
  _w: 0,
  _h: 0,
  _left: 0,
  _ctx: null,

  reset(clearPins = true) {
    this.samples.clear();
    this.phases.clear();
    if (clearPins) {
      this.pins = [];
      this.goldenVcd = null;
      this.syncGoldenVcdUi();
    } else if (this.goldenVcd) {
      this.recomputeGoldenDiff();
    }
    this.syncPinButton();
    if (this.open) this.draw();
  },

  truncateAfter(gt) {
    for (const k of this.samples.keys()) {
      if (k > gt) this.samples.delete(k);
    }
    for (const k of this.phases.keys()) {
      if (k > gt) this.phases.delete(k);
    }
  },

  getChannels() {
    const out = [];
    const inputs = state.circuit?.inputs || [];
    for (let i = 0; i < inputs.length; i++) {
      const p = inputs[i];
      out.push({
        key: `in:${p.name}`,
        label: formatPortLabel(p.name),
        kind: 'in',
        color: '#7cc4fa',
        analog: p.kind === 'analog' || p.analog === true,
        pos: p.pos,
        name: p.name,
      });
    }
    const outputs = state.circuit?.outputs || [];
    for (let i = 0; i < outputs.length; i++) {
      const p = outputs[i];
      out.push({
        key: `out:${p.name}`,
        label: formatPortLabel(p.name),
        kind: 'out',
        color: '#22c55e',
        analog: p.kind === 'analog' || p.analog === true || p.name.endsWith('_SS'),
        pos: p.pos,
        name: p.name,
      });
    }
    for (let i = 0; i < this.pins.length; i++) {
      const pin = this.pins[i];
      out.push({
        key: `pin:${pin.key}`,
        label: pin.label,
        kind: 'pin',
        color: '#f59e0b',
        analog: !!pin.analog,
        pos: pin.pos,
      });
    }
    return out;
  },

  sample(st) {
    if (!st || !state.circuit) return;
    const gt = st.gt | 0;
    let row = this.samples.get(gt);
    if (!row) {
      row = new Map();
      this.samples.set(gt, row);
    }
    const inputs = state.circuit.inputs || [];
    for (let i = 0; i < inputs.length; i++) {
      const p = inputs[i];
      const blk = p.pos ? state.blockByPos.get(posStr(p.pos)) : null;
      row.set(`in:${p.name}`, extractBlockVal(blk).val);
    }
    const outputs = state.circuit.outputs || [];
    for (let i = 0; i < outputs.length; i++) {
      const p = outputs[i];
      if (st.outputs && st.outputs[p.name] !== undefined) {
        row.set(`out:${p.name}`, Number(st.outputs[p.name]) | 0);
      } else {
        const blk = p.pos ? state.blockByPos.get(posStr(p.pos)) : null;
        row.set(`out:${p.name}`, extractBlockVal(blk).val);
      }
    }
    for (let i = 0; i < this.pins.length; i++) {
      const pin = this.pins[i];
      const blk = state.blockByPos.get(pin.key);
      const ex = extractBlockVal(blk);
      if (ex.analog) pin.analog = true;
      row.set(`pin:${pin.key}`, ex.val);
    }
  },

  recordPhases(gt, evs) {
    if (!evs || !evs.length) {
      if (!this.phases.has(gt)) this.phases.set(gt, new Set());
      return;
    }
    let set = this.phases.get(gt);
    if (!set) {
      set = new Set();
      this.phases.set(gt, set);
    }
    for (let i = 0; i < evs.length; i++) {
      const p = evs[i]?.phase | 0;
      if (p >= 1 && p <= 5) set.add(p);
    }
  },

  isPinned(pos) {
    if (!pos) return false;
    const key = posStr(pos);
    return this.pins.some((p) => p.key === key);
  },

  syncPinButton() {
    const btn = $('btnPinWave');
    if (!btn) return;
    const pinned = !!state.selectedPos && this.isPinned(state.selectedPos);
    btn.setAttribute('aria-pressed', String(pinned));
    btn.textContent = pinned ? 'Pinned' : 'Pin';
  },

  togglePin(pos) {
    if (!pos) {
      toast('Select a block first.');
      return;
    }
    const key = posStr(pos);
    const idx = this.pins.findIndex((p) => p.key === key);
    if (idx >= 0) {
      const removed = this.pins.splice(idx, 1)[0];
      this.syncPinButton();
      if (this.open) this.draw();
      toast(`Unpinned ${removed.label} from waveform`);
      return;
    }
    const blk = state.blockByPos.get(key);
    const ex = extractBlockVal(blk);
    const baseName = blk ? getBlockLabel(blk.kind || blk.type).split(' ')[0] : 'Block';
    const label = `${baseName} ${pos[0]},${pos[1]},${pos[2]}`;
    this.pins.push({ key, pos: [...pos], label, analog: ex.analog });
    if (state.tlState) this.sample(state.tlState);
    this.syncPinButton();
    if (this.open) this.draw();
    toast(this.open ? `Pinned ${label}` : `Pinned ${label} (press G for waveform)`);
  },

  clearPins() {
    if (!this.pins.length) return;
    this.pins = [];
    this.syncPinButton();
    if (this.open) this.draw();
    toast('Cleared pinned waveform channels');
  },

  setOpen(nextOpen) {
    const val = !!nextOpen;
    this.open = val;
    const wrap = $('waveformWrap');
    if (wrap) wrap.hidden = !val;
    $('appShell')?.classList.toggle('wave-open', val);
    const btn = $('btnWaveform');
    if (btn) btn.setAttribute('aria-pressed', String(val));
    this._w = 0;
    this._h = 0;
    state.renderer?.resize();
    if (val) {
      if (state.tlState) this.sample(state.tlState);
      requestAnimationFrame(() => this.draw());
    }
  },

  capture() {
    if (state.timelineId === null || !state.tlState) return;
    stopPlayback();
    const origGt = state.tlState.gt | 0;
    const origMax = state.tlState.max_gt | 0;
    const targetMax = origMax === 0 ? 20 : origMax;
    const stayAtEnd = origMax === 0 && origGt === 0;

    for (let gt = 0; gt <= targetMax; gt++) {
      const row = this.samples.get(gt);
      const missingChannel = !row || this.pins.some((p) => !row.has(`pin:${p.key}`));
      if (missingChannel || !this.phases.has(gt)) {
        const st = gt <= (state.tlState?.max_gt || 0)
          ? state.engine.call('timeline_seek', { timeline_id: state.timelineId, gt })
          : state.engine.call('timeline_step', { timeline_id: state.timelineId, ticks: gt - (state.tlState?.gt || 0) });
        state.tlState = st;
        rebuildBlockIndex(st?.blocks);
        this.sample(st);
        const sub = state.engine.call('timeline_subticks', { timeline_id: state.timelineId, gt });
        const evs = sub.events || [];
        ruler.record(gt, evs.length);
        this.recordPhases(gt, evs);
      }
    }

    const finalGt = stayAtEnd ? targetMax : origGt;
    if ((state.tlState?.gt | 0) !== finalGt) {
      state.tlState = state.engine.call('timeline_seek', { timeline_id: state.timelineId, gt: finalGt });
      rebuildBlockIndex(state.tlState?.blocks);
    }
    renderTimelineState(false);
    toast(`Captured ${targetMax + 1} ticks into Logic Analyzer`);
  },

  draw() {
    const canvas = $('waveCanvas');
    if (!this.open || !canvas || !state.tlState) return;
    if (!this._w || !this._h) {
      this._w = canvas.clientWidth;
      this._h = canvas.clientHeight;
    }
    const w = this._w;
    const hgt = this._h;
    if (!w || !hgt) return;

    const dpr = window.devicePixelRatio || 1;
    const pw = Math.round(w * dpr);
    const ph = Math.round(hgt * dpr);
    if (canvas.width !== pw || canvas.height !== ph) {
      canvas.width = pw;
      canvas.height = ph;
    }
    const ctx = this._ctx || (this._ctx = canvas.getContext('2d'));
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    const isLight = document.documentElement.dataset.theme === 'light';
    const bgCol = isLight ? '#f1f3f7' : '#0c0d10';
    const gutterCol = isLight ? '#ffffff' : '#111317';
    const gridMinor = isLight ? '#e2e6ef' : '#1a1d26';
    const gridMajor = isLight ? '#cbd3e1' : '#282d3a';
    const rowSep = isLight ? '#d4dae4' : '#20242e';
    const textCol = isLight ? '#11151d' : '#e4e7ec';
    const dimCol = isLight ? '#4b5565' : '#8a909e';

    ctx.fillStyle = bgCol;
    ctx.fillRect(0, 0, w, hgt);

    const LABEL_W = this.LABEL_W;
    const TICK_W = ruler.TICK_W;
    const startGt = ruler.start;
    const plotW = Math.max(1, w - LABEL_W);
    const cols = Math.ceil(plotW / TICK_W) + 1;
    const endGt = startGt + cols;
    const st = state.tlState;
    const channels = this.getChannels();
    if (this.goldenVcd) this.recomputeGoldenDiff(channels);

    const meta = $('waveMeta');
    if (meta) {
      const vcdNote = this.goldenVcd ? ` · VCD ${this.goldenVcd.byChannelKey.size} matched` : '';
      meta.textContent = `${plural(channels.length, 'signal')} · ${this.samples.size} ticks${vcdNote}`;
    }

    // Left label gutter background
    ctx.fillStyle = gutterCol;
    ctx.fillRect(0, 0, LABEL_W, hgt);
    ctx.fillStyle = gridMajor;
    ctx.fillRect(LABEL_W - 1, 0, 1, hgt);

    // Vertical tick grid lines synced with ruler.start & ruler.TICK_W
    for (let gt = startGt; gt <= endGt; gt++) {
      const x = Math.floor(LABEL_W + (gt - startGt) * TICK_W);
      if (x < LABEL_W || x > w) continue;
      ctx.fillStyle = gt % 5 === 0 ? gridMajor : gridMinor;
      ctx.fillRect(x, 0, 1, hgt);
    }

    if (!channels.length) {
      ctx.fillStyle = dimCol;
      ctx.font = "11px 'Inter', system-ui, sans-serif";
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText('Pin any block (Pin) or open a circuit with ports to view traces', LABEL_W + plotW / 2, hgt / 2);
      return;
    }

    const phaseStripH = this.showPhases ? 10 : 0;
    const availH = Math.max(16, hgt - phaseStripH);
    const rowH = Math.max(16, Math.min(26, Math.floor(availH / channels.length)));
    const curRow = this.samples.get(st.gt);

    ctx.font = "10px 'JetBrains Mono', ui-monospace, Consolas, monospace";
    ctx.textBaseline = 'middle';

    for (let ri = 0; ri < channels.length; ri++) {
      const ch = channels[ri];
      const yTop = ri * rowH;
      const yBot = yTop + rowH;
      if (yTop >= availH) break;

      // Row divider
      ctx.fillStyle = rowSep;
      ctx.fillRect(0, yBot - 1, w, 1);

      // Left gutter channel bar + truncated name + live value
      ctx.fillStyle = ch.color;
      ctx.fillRect(0, yTop + 2, 2, rowH - 5);

      const curVal = curRow?.get(ch.key);
      const valStr = curVal === undefined ? '-' : (curVal === -1 ? 'B36' : String(curVal));
      ctx.fillStyle = ch.color;
      ctx.textAlign = 'right';
      ctx.fillText(valStr, LABEL_W - 4, yTop + rowH / 2);

      ctx.save();
      ctx.beginPath();
      ctx.rect(5, yTop, LABEL_W - 26, rowH);
      ctx.clip();
      ctx.fillStyle = textCol;
      ctx.textAlign = 'left';
      ctx.fillText(ch.label, 6, yTop + rowH / 2);
      ctx.restore();

      // Trace geometry inside plot area
      const yHi = yTop + 3;
      const yLo = yBot - 4;
      const spanY = Math.max(4, yLo - yHi);

      ctx.save();
      ctx.beginPath();
      ctx.rect(LABEL_W, yTop, plotW, rowH - 1);
      ctx.clip();

      // Draw translucent fill & B36 orange hatch cells first
      for (let gt = startGt; gt <= endGt; gt++) {
        const v = this.samples.get(gt)?.get(ch.key);
        if (v === undefined) continue;
        const x0 = LABEL_W + (gt - startGt) * TICK_W;
        if (v === -1) {
          // B36 moving_piston hatched transit cell
          ctx.fillStyle = 'rgba(249, 115, 22, 0.24)';
          ctx.fillRect(x0, yHi, TICK_W, spanY);
          ctx.strokeStyle = '#f97316';
          ctx.lineWidth = 1;
          ctx.beginPath();
          for (let hx = x0 - spanY; hx < x0 + TICK_W; hx += 4) {
            ctx.moveTo(Math.max(x0, hx), yLo);
            ctx.lineTo(Math.min(x0 + TICK_W, hx + spanY), yHi);
          }
          ctx.stroke();
          ctx.strokeRect(x0 + 0.5, yHi + 0.5, TICK_W - 1, spanY - 1);
        } else if (ch.analog) {
          if (v > 0) {
            const frac = Math.min(1, Math.max(0, v / 15));
            const vy = yLo - frac * spanY;
            ctx.fillStyle = ch.kind === 'in'
              ? 'rgba(124, 196, 250, 0.16)'
              : (ch.kind === 'out' ? 'rgba(34, 197, 94, 0.16)' : 'rgba(245, 158, 11, 0.16)');
            ctx.fillRect(x0, vy, TICK_W, yLo - vy);
          }
        } else if (v > 0) {
          ctx.fillStyle = ch.kind === 'in'
            ? 'rgba(124, 196, 250, 0.18)'
            : (ch.kind === 'out' ? 'rgba(34, 197, 94, 0.18)' : 'rgba(245, 158, 11, 0.18)');
          ctx.fillRect(x0, yHi, TICK_W, spanY);
        }
      }

      // Draw crisp stepped stroke polyline
      ctx.strokeStyle = ch.color;
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      let prevY = null;
      let prevGt = null;
      for (let gt = startGt; gt <= endGt; gt++) {
        const v = this.samples.get(gt)?.get(ch.key);
        if (v === undefined || v === -1) {
          prevY = null;
          prevGt = null;
          continue;
        }
        const x0 = LABEL_W + (gt - startGt) * TICK_W;
        const x1 = x0 + TICK_W;
        const y = ch.analog
          ? yLo - (Math.min(15, Math.max(0, v)) / 15) * spanY
          : (v > 0 ? yHi : yLo);
        if (prevY !== null && prevGt === gt - 1) {
          ctx.lineTo(x0, prevY);
          ctx.lineTo(x0, y);
        } else {
          ctx.moveTo(x0, y);
        }
        ctx.lineTo(x1, y);
        prevY = y;
        prevGt = gt;
      }
      ctx.stroke();

      // Golden VCD overlay: crimson mismatch intervals + dashed cyan ghost trace
      const gSig = this.goldenVcd?.byChannelKey?.get(ch.key);
      if (gSig && gSig.transitions.length) {
        // 1. Shade mismatch ticks crimson
        for (let gt = startGt; gt <= endGt; gt++) {
          const liveV = this.samples.get(gt)?.get(ch.key);
          if (liveV === undefined || liveV === -1) continue;
          const gV = lookupVcdSignalAt(gSig, gt);
          if (gV === undefined || gV === -1) continue;
          const normLive = ch.analog ? liveV : (liveV > 0 ? 1 : 0);
          const normGold = ch.analog ? gV : (gV > 0 ? 1 : 0);
          if (normLive !== normGold) {
            const x0 = LABEL_W + (gt - startGt) * TICK_W;
            ctx.fillStyle = 'rgba(239, 68, 68, 0.28)';
            ctx.fillRect(x0, yTop + 1, TICK_W, rowH - 2);
            ctx.fillStyle = '#ef4444';
            ctx.fillRect(x0, yTop + 1, TICK_W, 2);
          }
        }
        // 2. Dashed cyan ghost line for golden trace
        ctx.save();
        ctx.strokeStyle = '#22d3ee';
        ctx.lineWidth = 1.5;
        ctx.setLineDash([4, 3]);
        ctx.beginPath();
        let gPrevY = null;
        let gPrevGt = null;
        for (let gt = startGt; gt <= endGt; gt++) {
          const gv = lookupVcdSignalAt(gSig, gt);
          if (gv === undefined || gv === -1) {
            gPrevY = null;
            gPrevGt = null;
            continue;
          }
          const x0 = LABEL_W + (gt - startGt) * TICK_W;
          const x1 = x0 + TICK_W;
          const gy = ch.analog
            ? yLo - (Math.min(15, Math.max(0, gv)) / 15) * spanY
            : (gv > 0 ? yHi : yLo);
          if (gPrevY !== null && gPrevGt === gt - 1) {
            ctx.lineTo(x0, gPrevY);
            ctx.lineTo(x0, gy);
          } else {
            ctx.moveTo(x0, gy);
          }
          ctx.lineTo(x1, gy);
          gPrevY = gy;
          gPrevGt = gt;
        }
        ctx.stroke();
        ctx.setLineDash([]);
        ctx.restore();
      }

      // Analog numeric labels centered on contiguous positive runs
      if (ch.analog) {
        ctx.fillStyle = textCol;
        ctx.textAlign = 'center';
        ctx.font = "9px 'JetBrains Mono', ui-monospace, Consolas, monospace";
        let runVal = null;
        let runStart = 0;
        const flushRun = (endIdx) => {
          if (runVal !== null && runVal > 0) {
            const xA = LABEL_W + (runStart - startGt) * TICK_W;
            const xB = LABEL_W + (endIdx - startGt) * TICK_W;
            if (xB - xA >= 12) {
              ctx.fillText(String(runVal), (xA + xB) / 2, yTop + rowH / 2);
            }
          }
        };
        for (let gt = startGt; gt <= endGt; gt++) {
          const v = this.samples.get(gt)?.get(ch.key);
          const norm = (v !== undefined && v > 0) ? v : null;
          if (norm !== runVal) {
            flushRun(gt);
            runVal = norm;
            runStart = gt;
          }
        }
        flushRun(endGt + 1);
        ctx.font = "10px 'JetBrains Mono', ui-monospace, Consolas, monospace";
      }

      ctx.restore();
    }

    // Bottom sub-tick phase pips (P1-P5)
    if (this.showPhases) {
      const py = hgt - 7;
      ctx.fillStyle = gutterCol;
      ctx.fillRect(0, hgt - phaseStripH, LABEL_W - 1, phaseStripH);
      ctx.fillStyle = dimCol;
      ctx.textAlign = 'left';
      ctx.font = "9px 'JetBrains Mono', ui-monospace, Consolas, monospace";
      ctx.fillText('P1-P5', 6, hgt - 5);
      for (let gt = startGt; gt <= endGt; gt++) {
        const set = this.phases.get(gt);
        if (!set || !set.size) continue;
        const x0 = LABEL_W + (gt - startGt) * TICK_W + 1;
        let pxOff = 0;
        for (let p = 1; p <= 5; p++) {
          if (!set.has(p)) continue;
          ctx.fillStyle = WAVE_PHASE_COLORS[p];
          ctx.fillRect(x0 + pxOff, py, 2, 5);
          pxOff += 2.4;
        }
      }
    }

    // Timeline Tick Bookmarks (dashed amber vertical lines across waveform)
    if (state.bookmarks && state.bookmarks.length) {
      ctx.save();
      ctx.strokeStyle = '#f59e0b';
      ctx.lineWidth = 1;
      ctx.setLineDash([3, 3]);
      for (let i = 0; i < state.bookmarks.length; i++) {
        const bm = state.bookmarks[i];
        if (bm.gt < startGt || bm.gt > endGt) continue;
        const bx = Math.floor(LABEL_W + (bm.gt - startGt) * TICK_W + TICK_W / 2) + 0.5;
        if (bx < LABEL_W || bx > w) continue;
        ctx.beginPath();
        ctx.moveTo(bx, 0);
        ctx.lineTo(bx, hgt);
        ctx.stroke();
        ctx.fillStyle = '#f59e0b';
        ctx.beginPath();
        ctx.moveTo(bx, 1);
        ctx.lineTo(bx + 3.5, 4.5);
        ctx.lineTo(bx, 8);
        ctx.lineTo(bx - 3.5, 4.5);
        ctx.closePath();
        ctx.fill();
      }
      ctx.setLineDash([]);
      ctx.restore();
    }

    // Synchronized theme-aware playhead
    const playX = Math.floor(LABEL_W + (st.gt - startGt) * TICK_W + TICK_W / 2);
    if (playX >= LABEL_W && playX <= w) {
      ctx.fillStyle = isLight ? '#0b6bcb' : '#7cc4fa';
      ctx.fillRect(playX, 0, 1, hgt);
      ctx.fillRect(playX - 3, 0, 7, 3);
    }
  },

  wire() {
    const canvas = $('waveCanvas');
    if (!canvas) return;
    let dragRaf = 0;
    let pendingX = null;
    const seekAtX = (clientX) => {
      const localX = clientX - this._left - this.LABEL_W;
      if (localX < 0) return;
      const col = Math.floor(localX / ruler.TICK_W);
      const gt = ruler.start + Math.max(0, col);
      if (gt !== state.tlState?.gt) seekTimeline(gt);
    };
    const dragSeek = guard(seekAtX);
    canvas.onpointerdown = guard((e) => {
      if (e.button !== 0) return;
      this._left = canvas.getBoundingClientRect().left;
      if (e.clientX - this._left < this.LABEL_W) return;
      canvas.setPointerCapture(e.pointerId);
      this.dragging = true;
      stopPlayback();
      seekAtX(e.clientX);
    });
    canvas.onpointermove = (e) => {
      if (!this.dragging) return;
      pendingX = e.clientX;
      if (!dragRaf) {
        dragRaf = requestAnimationFrame(() => {
          dragRaf = 0;
          const x = pendingX;
          pendingX = null;
          if (this.dragging && x !== null) dragSeek(x);
        });
      }
    };
    canvas.onpointerup = canvas.onpointercancel = () => {
      this.dragging = false;
      if (dragRaf) { cancelAnimationFrame(dragRaf); dragRaf = 0; }
      pendingX = null;
      this.draw();
    };
    if ($('waveformWrap')) {
      observeResize($('waveformWrap'), (entries) => {
        const cr = entries[0]?.contentRect;
        if (!cr || cr.width <= 0) return;
        this._w = Math.round(canvas.clientWidth || cr.width);
        this._h = Math.round(canvas.clientHeight || Math.max(0, cr.height - 24));
        if (this.open) this.draw();
      });
    }
    if ($('btnWaveform')) $('btnWaveform').onclick = () => toggleWaveformUI();
    if ($('btnWavePhases')) {
      $('btnWavePhases').onclick = () => {
        this.showPhases = !this.showPhases;
        $('btnWavePhases').setAttribute('aria-pressed', String(this.showPhases));
        this.draw();
      };
    }
    if ($('btnWaveCapture')) $('btnWaveCapture').onclick = guard(() => this.capture());
    if ($('btnWaveVcd')) $('btnWaveVcd').onclick = guard(() => exportCurrentCircuit('vcd'));
    if ($('btnWaveLoadVcd')) $('btnWaveLoadVcd').onclick = () => $('vcdFileInput')?.click();
    if ($('vcdFileInput')) {
      $('vcdFileInput').onchange = guard(async (e) => {
        const f = e.target.files?.[0];
        e.target.value = '';
        if (!f) return;
        const txt = await f.text();
        this.loadGoldenVcd(txt, f.name);
      });
    }
    if ($('btnWaveReplayVcd')) $('btnWaveReplayVcd').onclick = guard(() => this.replayGoldenVcdInputs());
    if ($('btnWaveClearVcd')) $('btnWaveClearVcd').onclick = () => this.clearGoldenVcd();
    if ($('btnWaveDiffPrev')) $('btnWaveDiffPrev').onclick = guard(() => this.jumpGoldenMismatch(-1));
    if ($('btnWaveDiffNext')) $('btnWaveDiffNext').onclick = guard(() => this.jumpGoldenMismatch(1));
    if ($('btnWaveClearPins')) $('btnWaveClearPins').onclick = () => this.clearPins();
  },

  matchGoldenChannels(parsed, channels = this.getChannels()) {
    const byNorm = new Map();
    for (let i = 0; i < (parsed?.signals || []).length; i++) {
      const s = parsed.signals[i];
      const nRef = normalizeVcdRef(s.ref);
      if (nRef && !byNorm.has(nRef)) byNorm.set(nRef, s);
      if (s.scope) {
        const full = normalizeVcdRef(`${s.scope}_${s.ref}`);
        if (full && !byNorm.has(full)) byNorm.set(full, s);
      }
    }
    const matched = new Map();
    for (let i = 0; i < channels.length; i++) {
      const ch = channels[i];
      const candidates = [
        ch.name,
        ch.label,
        String(ch.key || '').replace(/^(in|out|pin):/, ''),
        ch.key,
      ];
      for (const c of candidates) {
        const nc = normalizeVcdRef(c);
        if (!nc) continue;
        const hit = byNorm.get(nc) || byNorm.get(`s_${nc}`);
        if (hit) {
          matched.set(ch.key, hit);
          break;
        }
      }
    }
    return matched;
  },

  syncGoldenVcdUi() {
    const pill = $('waveVcdDiffPill');
    const prevBtn = $('btnWaveDiffPrev');
    const nextBtn = $('btnWaveDiffNext');
    const repBtn = $('btnWaveReplayVcd');
    const clrBtn = $('btnWaveClearVcd');
    const g = this.goldenVcd;
    if (!g) {
      if (pill) pill.hidden = true;
      if (prevBtn) prevBtn.hidden = true;
      if (nextBtn) nextBtn.hidden = true;
      if (clrBtn) clrBtn.hidden = true;
      if (repBtn) repBtn.disabled = true;
      return;
    }
    const nMis = g.mismatches.length;
    if (pill) {
      pill.hidden = false;
      pill.classList.toggle('is-diff', nMis > 0);
      pill.textContent = nMis === 0
        ? 'PASS · 0 Mismatches'
        : `DIFF · ${nMis} Mismatch${nMis === 1 ? '' : 'es'}`;
    }
    if (prevBtn) prevBtn.hidden = nMis === 0;
    if (nextBtn) nextBtn.hidden = nMis === 0;
    if (clrBtn) clrBtn.hidden = false;
    if (repBtn) {
      const hasInputSig = Array.from(g.byChannelKey.keys()).some((k) => k.startsWith('in:'));
      repBtn.disabled = !hasInputSig;
    }
  },

  recomputeGoldenDiff(channels = this.getChannels()) {
    const g = this.goldenVcd;
    if (!g) return [];
    g.byChannelKey = this.matchGoldenChannels(g.parsed, channels);
    const misSet = new Set();
    const chMap = new Map(channels.map((c) => [c.key, c]));
    for (const [gt, row] of this.samples.entries()) {
      for (const [key, gSig] of g.byChannelKey.entries()) {
        const liveV = row.get(key);
        if (liveV === undefined || liveV === -1) continue;
        const gV = lookupVcdSignalAt(gSig, gt);
        if (gV === undefined || gV === -1) continue;
        const ch = chMap.get(key);
        const normLive = ch?.analog ? liveV : (liveV > 0 ? 1 : 0);
        const normGold = ch?.analog ? gV : (gV > 0 ? 1 : 0);
        if (normLive !== normGold) {
          misSet.add(gt);
          break;
        }
      }
    }
    g.mismatches = Array.from(misSet).sort((a, b) => a - b);
    if (g.mismatchIdx >= g.mismatches.length) g.mismatchIdx = g.mismatches.length ? 0 : -1;
    this.syncGoldenVcdUi();
    return g.mismatches;
  },

  loadGoldenVcd(text, fileName = 'golden.vcd') {
    const parsed = parseVcdText(text);
    if (!parsed.signals.length) {
      toast('No valid VCD signals found in file.', 3200);
      return null;
    }
    const channels = this.getChannels();
    const byChannelKey = this.matchGoldenChannels(parsed, channels);
    this.goldenVcd = { fileName, parsed, byChannelKey, mismatches: [], mismatchIdx: -1 };
    if (!this.open) this.setOpen(true);
    if (state.tlState && this.samples.size === 0) this.sample(state.tlState);
    const mis = this.recomputeGoldenDiff(channels);
    this.draw();
    toast(`Loaded VCD ${fileName} (${byChannelKey.size}/${parsed.signals.length} signals matched · ${mis.length ? `${mis.length} mismatches` : 'PASS'})`, 3200);
    return this.goldenVcd;
  },

  clearGoldenVcd() {
    if (!this.goldenVcd) return;
    this.goldenVcd = null;
    this.syncGoldenVcdUi();
    if (this.open) this.draw();
    toast('Cleared golden VCD overlay');
  },

  jumpGoldenMismatch(dir = 1) {
    const g = this.goldenVcd;
    if (!g || !g.mismatches.length) return;
    const len = g.mismatches.length;
    if (g.mismatchIdx < 0) g.mismatchIdx = dir >= 0 ? 0 : len - 1;
    else g.mismatchIdx = (g.mismatchIdx + (dir >= 0 ? 1 : -1) + len) % len;
    const gt = g.mismatches[g.mismatchIdx];
    stopPlayback();
    seekTimeline(gt);
    if (this.open) this.draw();
    toast(`VCD mismatch ${g.mismatchIdx + 1}/${len} at GT ${gt}`, 2000);
  },

  replayGoldenVcdInputs() {
    const g = this.goldenVcd;
    if (!g || state.timelineId === null || !state.engine) {
      toast('Load a golden .vcd with matching input signals first.');
      return null;
    }
    stopPlayback();
    const channels = this.getChannels();
    g.byChannelKey = this.matchGoldenChannels(g.parsed, channels);
    const byGt = new Map();
    let maxTargetGt = Math.min(2000, Math.max(g.parsed.maxGt | 0, state.tlState?.max_gt | 0));
    let transCount = 0;
    for (let i = 0; i < channels.length; i++) {
      const ch = channels[i];
      if (ch.kind !== 'in') continue;
      const sig = g.byChannelKey.get(ch.key);
      if (!sig || !sig.transitions.length) continue;
      for (let ti = 0; ti < sig.transitions.length; ti++) {
        const [tGt, rawVal] = sig.transitions[ti];
        if (tGt < 0 || tGt > 2000 || rawVal < 0) continue;
        const val = ch.analog ? Math.max(0, Math.min(15, rawVal | 0)) : (rawVal > 0 ? 1 : 0);
        let list = byGt.get(tGt);
        if (!list) { list = []; byGt.set(tGt, list); }
        list.push({ port: ch.name, val });
        if (tGt > maxTargetGt) maxTargetGt = Math.min(2000, tGt);
        transCount++;
      }
    }
    if (!transCount) {
      toast('No matching input port transitions in loaded VCD.');
      return null;
    }
    // Reset to GT 0 and replay input transitions step by step
    state.tlState = state.engine.call('timeline_seek', { timeline_id: state.timelineId, gt: 0 });
    rebuildBlockIndex(state.tlState?.blocks);
    this.samples.clear();
    this.phases.clear();
    ruler.reset();
    for (let gt = 0; gt <= maxTargetGt; gt++) {
      const edits = byGt.get(gt);
      if (edits) {
        for (let ei = 0; ei < edits.length; ei++) {
          const ed = edits[ei];
          const res = state.engine.call('timeline_edit_at', {
            timeline_id: state.timelineId,
            gt,
            action: { type: 'set_input', port: ed.port, value: ed.val },
          });
          if (res?.state) {
            state.tlState = res.state;
            rebuildBlockIndex(state.tlState?.blocks);
          }
        }
      }
      this.sample(state.tlState);
      try {
        const sub = state.engine.call('timeline_subticks', { timeline_id: state.timelineId, gt });
        const evs = sub?.events || [];
        ruler.record(gt, evs.length);
        this.recordPhases(gt, evs);
      } catch {}
      if (gt < maxTargetGt) {
        state.tlState = state.engine.call('timeline_step', { timeline_id: state.timelineId, ticks: 1 });
        rebuildBlockIndex(state.tlState?.blocks);
      }
    }
    renderTimelineState(false);
    const mis = this.recomputeGoldenDiff(channels);
    if (!this.open) this.setOpen(true);
    else this.draw();
    toast(`Replayed ${plural(transCount, 'input transition')} across ${maxTargetGt + 1} ticks — ${mis.length ? `DIFF (${mis.length} mismatches)` : 'PASS (0 mismatches)'}`, 3800);
    return { transitions: transCount, ticks: maxTargetGt + 1, mismatches: mis.length };
  },
};

function normalizeVcdRef(name) {
  return String(name || '').toLowerCase().replace(/[^a-z0-9]+/g, '_').replace(/^_+|_+$/g, '');
}

function parseVcdText(text) {
  const src = String(text || '');
  const signals = [];
  const byId = new Map();
  const scopeStack = [];
  let timescale = '50ms';
  let inDefs = true;
  let maxGt = 0;
  let curGt = 0;

  // Header directive parsing up to $enddefinitions $end
  const endDefsMatch = /\$enddefinitions\b[\s\S]*?\$end\b/i.exec(src);
  const headerPart = endDefsMatch ? src.slice(0, endDefsMatch.index) : src;
  const bodyPart = endDefsMatch ? src.slice(endDefsMatch.index + endDefsMatch[0].length) : '';

  const cmdRe = /\$(scope|upscope|var|timescale)\b([\s\S]*?)\$end\b/gi;
  let m;
  while ((m = cmdRe.exec(headerPart)) !== null) {
    const kw = m[1].toLowerCase();
    const body = m[2].trim();
    if (kw === 'timescale') {
      timescale = body.replace(/\s+/g, ' ');
    } else if (kw === 'scope') {
      const parts = body.split(/\s+/);
      scopeStack.push(parts[1] || parts[0] || '');
    } else if (kw === 'upscope') {
      scopeStack.pop();
    } else if (kw === 'var') {
      const parts = body.split(/\s+/);
      // $var <type> <size> <id> <ref> [bitrange]
      if (parts.length >= 4) {
        const width = Math.max(1, parseInt(parts[1], 10) || 1);
        const id = parts[2];
        const ref = parts[3];
        if (!byId.has(id)) {
          const sig = { id, ref, scope: scopeStack.join('.'), width, transitions: [] };
          signals.push(sig);
          byId.set(id, sig);
        }
      }
    }
  }
  inDefs = false;
  if (!inDefs && bodyPart) {
    const pushVal = (id, val) => {
      const sig = byId.get(id);
      if (!sig) return;
      const tr = sig.transitions;
      if (tr.length && tr[tr.length - 1][0] === curGt) {
        tr[tr.length - 1][1] = val;
      } else if (!tr.length || tr[tr.length - 1][1] !== val) {
        tr.push([curGt, val]);
      }
    };
    const lines = bodyPart.split(/\r?\n/);
    let inComment = false;
    for (let li = 0; li < lines.length; li++) {
      const line = lines[li].trim();
      if (!line) continue;
      if (inComment) {
        if (/\$end\b/i.test(line)) inComment = false;
        continue;
      }
      if (line.startsWith('$comment')) {
        if (!/\$end\b/i.test(line)) inComment = true;
        continue;
      }
      // Split tokens within line while preserving vector pairs ("b0101 id")
      const tokens = line.split(/\s+/);
      for (let ti = 0; ti < tokens.length; ti++) {
        const tok = tokens[ti];
        if (!tok) continue;
        if (tok.startsWith('$')) continue;
        if (tok[0] === '#') {
          const t = parseInt(tok.slice(1), 10);
          if (Number.isFinite(t) && t >= 0) {
            curGt = t;
            if (curGt > maxGt) maxGt = curGt;
          }
          continue;
        }
        const c0 = tok[0];
        if ((c0 === 'b' || c0 === 'B') && ti + 1 < tokens.length) {
          const bits = tok.slice(1).toLowerCase();
          const id = tokens[++ti];
          const val = /[xz]/.test(bits) ? -1 : parseInt(bits, 2);
          pushVal(id, Number.isFinite(val) ? val : -1);
          continue;
        }
        if ((c0 === 'r' || c0 === 'R') && ti + 1 < tokens.length) {
          const num = parseFloat(tok.slice(1));
          const id = tokens[++ti];
          pushVal(id, Number.isFinite(num) ? Math.round(num) : -1);
          continue;
        }
        if ((c0 === '0' || c0 === '1' || c0 === 'x' || c0 === 'X' || c0 === 'z' || c0 === 'Z') && tok.length >= 2) {
          const id = tok.slice(1);
          const val = c0 === '1' ? 1 : (c0 === '0' ? 0 : -1);
          pushVal(id, val);
        }
      }
    }
  }
  return { signals, maxGt, timescale };
}

function lookupVcdSignalAt(sig, gt) {
  const tr = sig?.transitions;
  if (!tr || !tr.length) return undefined;
  if (gt < tr[0][0]) return undefined;
  let lo = 0;
  let hi = tr.length - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (tr[mid][0] <= gt) lo = mid + 1;
    else hi = mid - 1;
  }
  return hi >= 0 ? tr[hi][1] : undefined;
}

function vcdSignalId(index) {
  let n = index | 0;
  let id = '';
  do {
    id = String.fromCharCode(33 + (n % 94)) + id;
    n = Math.floor(n / 94) - 1;
  } while (n >= 0);
  return id;
}

function buildWaveformVcdText(options = {}) {
  const autoCapture = options.autoCapture !== false;
  if (state.tlState && waveform.samples.size === 0) {
    waveform.sample(state.tlState);
  }
  if (autoCapture && waveform.samples.size <= 1 && state.timelineId !== null && state.tlState) {
    try { waveform.capture(); } catch {}
  }
  const channels = waveform.getChannels();
  const sortedGts = Array.from(waveform.samples.keys()).sort((a, b) => a - b);
  if (!sortedGts.length) sortedGts.push(state.tlState?.gt | 0);

  const moduleName = fileBase(state.circuit?.name || 'rsenginemc_circuit').replace(/^[0-9]/, 'c_$&');
  const usedRefs = new Set();
  const defs = channels.map((ch, idx) => {
    let analog = !!ch.analog;
    if (!analog) {
      for (let i = 0; i < sortedGts.length; i++) {
        const v = waveform.samples.get(sortedGts[i])?.get(ch.key);
        if (v !== undefined && (v > 1 || v < 0)) { analog = true; break; }
      }
    }
    const width = analog ? 4 : 1;
    const rawRef = String(ch.name || ch.label || ch.key || `sig_${idx}`).replace(/[^A-Za-z0-9_]/g, '_').replace(/^_+|_+$/g, '') || `sig_${idx}`;
    let ref = /^[0-9]/.test(rawRef) ? `s_${rawRef}` : rawRef;
    if (usedRefs.has(ref)) {
      let k = 2;
      while (usedRefs.has(`${ref}_${k}`)) k++;
      ref = `${ref}_${k}`;
    }
    usedRefs.add(ref);
    return { key: ch.key, id: vcdSignalId(idx), width, ref };
  });

  const formatVcdVal = (val, width, id) => {
    if (val === undefined || val === null || val < 0) {
      return width === 1 ? `x${id}` : `bx ${id}`;
    }
    const n = val | 0;
    if (width === 1) return `${n > 0 ? '1' : '0'}${id}`;
    const clamped = Math.max(0, Math.min(15, n));
    return `b${clamped.toString(2).padStart(width, '0')} ${id}`;
  };

  const lines = [
    `$date ${new Date().toISOString()} $end`,
    '$version RSEngineMC Studio 1.21.4 $end',
    '$timescale 50ms $end',
    `$scope module ${moduleName} $end`,
  ];
  for (let i = 0; i < defs.length; i++) {
    const d = defs[i];
    lines.push(`$var wire ${d.width} ${d.id} ${d.ref} $end`);
  }
  lines.push('$upscope $end');
  lines.push('$enddefinitions $end');

  const prevVals = new Map();
  for (let gi = 0; gi < sortedGts.length; gi++) {
    const gt = sortedGts[gi];
    const row = waveform.samples.get(gt);
    if (gi === 0) {
      lines.push(`#${gt}`);
      lines.push('$dumpvars');
      for (let i = 0; i < defs.length; i++) {
        const d = defs[i];
        const v = row?.get(d.key);
        const enc = formatVcdVal(v, d.width, d.id);
        prevVals.set(d.key, enc);
        lines.push(enc);
      }
      lines.push('$end');
    } else {
      const changes = [];
      for (let i = 0; i < defs.length; i++) {
        const d = defs[i];
        const v = row?.get(d.key);
        const enc = formatVcdVal(v, d.width, d.id);
        if (prevVals.get(d.key) !== enc) {
          prevVals.set(d.key, enc);
          changes.push(enc);
        }
      }
      if (changes.length) {
        lines.push(`#${gt}`);
        for (let ci = 0; ci < changes.length; ci++) lines.push(changes[ci]);
      }
    }
  }
  return `${lines.join('\n')}\n`;
}

function toggleWaveformUI() {
  waveform.setOpen(!waveform.open);
}

// --- Compact Mobile / Collapsed-Sidebar Selection Pill ---
function hideSelectionPill() {
  const pill = $('selectionPill');
  if (pill) pill.hidden = true;
}

/** Live readouts the engine reports outside the block itself: ringing bells and the last note played. */
function liveBlockRows(blk) {
  const rows = [];
  if (blk?.type === 'bell') {
    const bell = (state.tlState?.active_bells || []).find((b) => samePos(b.pos, blk.pos));
    if (bell?.shake_ticks > 0) rows.push(['ringing', `${50 - bell.shake_ticks}t left`]);
    if (bell?.resonating) rows.push(['resonating', `${bell.resonation_ticks}t`]);
  } else if (blk?.type === 'note_block') {
    const n = state.tlState?.last_note_played;
    if (n && samePos(n.pos, blk.pos)) {
      rows.push(['last played', `GT ${n.gt}, ${String(n.instrument).replace(/_/g, ' ')}${n.is_mob_head ? ' (mob head)' : `, note ${n.note}`}`]);
    }
  }
  return rows;
}

function updateSelectionPill(pos = state.selectedPos) {
  const pill = $('selectionPill');
  if (!pill) return;
  const shouldShow =
    !!pos &&
    !isSidebarVisible() &&
    !(state.region.a || state.tool === 'select') &&
    (state.tool === 'interact' || state.tool === 'causal');
  if (!shouldShow) {
    pill.hidden = true;
    return;
  }
  const blk = state.blockByPos.get(posStr(pos));
  if (!blk) {
    pill.hidden = true;
    return;
  }
  const label = blk.kind ? getBlockLabel(blk.kind) : getBlockLabel(blk.type);
  let extra = '';
  if (blk.type === 'dust') extra = `Pwr ${blk.power | 0}`;
  else if (blk.type === 'comparator') extra = `Out ${blk.output | 0}`;
  else if (blk.type === 'repeater') extra = `${blk.powered ? 'ON' : 'OFF'} ${blk.delay || 1}t`;
  else if (blk.type === 'lever' || blk.type === 'button' || blk.type === 'observer') extra = blk.powered ? 'ON' : 'OFF';
  else if (blk.type === 'lamp' || blk.type === 'torch' || blk.type === 'copper_bulb') extra = blk.lit ? 'LIT' : 'OFF';
  else if (blk.type === 'piston' || blk.type === 'sticky_piston') extra = blk.extended ? 'EXT' : 'RET';
  else if (liveBlockRows(blk).length) extra = liveBlockRows(blk)[0][1];
  else if (blk.open !== undefined || blk.props?.open !== undefined) extra = (blk.open || blk.props?.open === 'true') ? 'Open' : 'Closed';
  else if (typeof blk.signal === 'number') extra = `SS ${blk.signal}`;
  else if (typeof blk.power === 'number') extra = `Pwr ${blk.power}`;
  $('selPillText').textContent = extra ? `${label} (${fmtPos(pos)}) · ${extra}` : `${label} (${fmtPos(pos)})`;
  const t = String(blk.type || '').toLowerCase();
  const canFlip =
    t === 'lever' || t === 'button' || t.endsWith('_button') ||
    t === 'lamp' || t === 'redstone_lamp' || t === 'copper_bulb' || t.endsWith('_copper_bulb') ||
    t === 'daylight_detector' || t === 'trapdoor' || t.endsWith('_trapdoor') ||
    t === 'iron_door' || t === 'oak_door' || t.endsWith('_door') ||
    t === 'oak_fence_gate' || t.endsWith('_fence_gate');
  const canDelay = t === 'repeater';
  const canMode = t === 'comparator';
  const canRot =
    DIRECTIONAL_KINDS.has(t) || isDirectionalBlock(t) ||
    blk.facing !== undefined || blk.props?.facing !== undefined || blk.props?.axis !== undefined;
  if ($('btnSelPillFlip')) $('btnSelPillFlip').hidden = !canFlip;
  if ($('btnSelPillDelay')) {
    $('btnSelPillDelay').hidden = !canDelay;
    if (canDelay) $('btnSelPillDelay').title = `Cycle repeater delay (currently ${blk.delay || 1}t)`;
  }
  if ($('btnSelPillMode')) {
    $('btnSelPillMode').hidden = !canMode;
    if (canMode) $('btnSelPillMode').title = `Toggle comparator mode (currently ${blk.mode === 'subtract' ? 'Subtract' : 'Compare'})`;
  }
  if ($('btnSelPillRot')) $('btnSelPillRot').hidden = !canRot;
  pill.hidden = false;
}

// --- Inspector, Storage-Tech & Causal Backtrace ---
function clearSelection() {
  state.selectedPos = null;
  state._inspectorSig = '';
  state._inspectorDirty = false;
  state.renderer.setSelectedPos(null);
  hideSelectionPill();
  $('selectedBlockInfo').replaceChildren(
    hint('Click any block to inspect or adjust it. In Interact mode, click levers to flip, repeaters to set delay (1–4t), and comparators to toggle subtract mode.')
  );
  $('blockQuickActions').hidden = true;
  $('blockQuickActions').replaceChildren();
  $('inventoryCard').hidden = true;
  waveform.syncPinButton();
}

const WATERLOGGABLE_IDS = new Set([
  'ladder', 'iron_bars', 'glow_lichen', 'sculk_vein', 'resin_clump', 'decorated_pot', 'sea_pickle',
  'big_dripleaf', 'big_dripleaf_stem', 'small_dripleaf', 'hanging_roots', 'mangrove_roots', 'mangrove_propagule',
]);

function renderBlockQuickActions(blk) {
  const box = $('blockQuickActions');
  box.replaceChildren();
  if (!blk) { box.hidden = true; return; }

  const rows = [];
  const setProp = (patch, msg) => {
    const nextBlk = { ...structuredClone(blk), ...patch };
    applyBatchBlockChanges([{ pos: blk.pos, prev: structuredClone(blk), next: nextBlk }], msg || `Edit ${getBlockLabel(blk.type)}`);
    if (msg) toast(msg);
  };
  const setBlockStateProp = (key, val, msg, topPatch = {}) => {
    const nextProps = { ...(blk.props || {}), [key]: String(val) };
    setProp({ ...topPatch, props: nextProps }, msg);
  };
  const makeStepperRow = (label, cur, minVal, maxVal, onChange) => {
    const v = Math.max(minVal, Math.min(maxVal, Number(cur) | 0));
    return h('div', { class: 'action-row' },
      h('span', { class: 'action-label' }, label),
      h('div', { class: 'prop-stepper' },
        h('button', { type: 'button', disabled: v <= minVal, title: `Decrease ${label}`, onclick: guard(() => onChange(v - 1)) }, '-'),
        h('span', { class: 'stepper-val' }, `${v}/${maxVal}`),
        h('button', { type: 'button', disabled: v >= maxVal, title: `Increase ${label}`, onclick: guard(() => onChange(v + 1)) }, '+')));
  };
  const makeBoolRow = (label, isOn, onLabel, offLabel, onToggle) => h('div', { class: 'action-row' },
    h('span', { class: 'action-label' }, label),
    h('div', { class: 'segmented sm' },
      h('button', { type: 'button', 'aria-pressed': String(!isOn), onclick: guard(() => onToggle(false)) }, offLabel),
      h('button', { type: 'button', 'aria-pressed': String(isOn), onclick: guard(() => onToggle(true)) }, onLabel)));

  if (blk.type === 'repeater') {
    const cur = blk.delay || 1;
    rows.push(h('div', { class: 'action-row' },
      h('span', { class: 'action-label' }, 'Delay'),
      h('div', { class: 'segmented sm' }, ...[1, 2, 3, 4].map((d) => h('button', {
        'aria-pressed': String(cur === d),
        onclick: guard(() => setProp({ delay: d }, `Repeater delay: ${d} redstone tick${d > 1 ? 's' : ''}`)),
      }, `${d}t`)))));
  }
  if (blk.type === 'comparator') {
    const sub = blk.mode === 'subtract';
    rows.push(h('div', { class: 'action-row' },
      h('span', { class: 'action-label' }, 'Mode'),
      h('div', { class: 'segmented sm' },
        h('button', { 'aria-pressed': String(!sub), onclick: guard(() => setProp({ mode: 'compare' }, 'Comparator: Compare mode')) }, 'Compare'),
        h('button', { 'aria-pressed': String(sub), onclick: guard(() => setProp({ mode: 'subtract' }, 'Comparator: Subtract mode')) }, 'Subtract'))));
  }
  if (blk.type === 'lever' || blk.type === 'button') {
    rows.push(h('div', { class: 'action-row' },
      h('span', { class: 'action-label' }, 'Power'),
      h('button', { class: 'sm', onclick: guard(() => toggleInteractiveBlock(blk)) }, blk.powered ? 'Turn OFF' : 'Turn ON')));
  }
  if (
    blk.type === 'trapdoor' || blk.type?.endsWith('_trapdoor') ||
    blk.type === 'iron_door' || blk.type === 'oak_door' || blk.type?.endsWith('_door') ||
    blk.type === 'oak_fence_gate' || blk.type?.endsWith('_fence_gate')
  ) {
    const isOpen = !!(blk.open || blk.props?.open === 'true');
    rows.push(h('div', { class: 'action-row' },
      h('span', { class: 'action-label' }, 'State'),
      h('button', {
        class: 'sm',
        onclick: guard(() => toggleOpenableBlock(blk)),
      }, isOpen ? 'Close' : 'Open')));
  }
  if (blk.type === 'note_block') {
    const NOTE_NAMES = [
      'F#3', 'G3', 'G#3', 'A3', 'A#3', 'B3', 'C4', 'C#4', 'D4', 'D#4', 'E4', 'F4',
      'F#4', 'G4', 'G#4', 'A4', 'A#4', 'B4', 'C5', 'C#5', 'D5', 'D#5', 'E5', 'F5', 'F#5',
    ];
    const curNote = Math.max(0, Math.min(24, Number(blk.note ?? blk.props?.note ?? 0) | 0));
    const out = h('output', { class: 'mono' }, `${curNote} (${NOTE_NAMES[curNote]})`);
    const rng = h('input', {
      type: 'range', min: 0, max: 24, value: curNote, 'aria-label': 'Note Block pitch (0 to 24)',
      oninput: (e) => {
        const v = Number(e.target.value) | 0;
        out.textContent = `${v} (${NOTE_NAMES[v]})`;
      },
      onchange: guard((e) => {
        const v = Math.max(0, Math.min(24, Number(e.target.value) | 0));
        out.textContent = `${v} (${NOTE_NAMES[v]})`;
        const nextProps = { ...(blk.props || {}), note: String(v) };
        setProp({ note: v, props: nextProps }, `Note Block pitch: ${v} (${NOTE_NAMES[v]})`);
      }),
    });
    rows.push(h('div', { class: 'slider-row' }, h('label', {}, 'Note'), rng, out));
  }
  if (blk.type === 'daylight_detector') {
    const inv = isDaylightInverted(blk);
    rows.push(h('div', { class: 'action-row' },
      h('span', { class: 'action-label' }, 'Mode'),
      h('div', { class: 'segmented sm' },
        h('button', { 'aria-pressed': String(!inv), onclick: guard(() => setProp(daylightPatch(blk, false), 'Daylight Detector: Day mode')) }, 'Day'),
        h('button', { 'aria-pressed': String(inv), onclick: guard(() => setProp(daylightPatch(blk, true), 'Daylight Detector: Inverted (Night) mode')) }, 'Night'))));
  }
  if (isLecternBlock(blk)) {
    const sig = blk.signal | 0;
    const out = h('output', { class: 'mono' }, `${sig}/15`);
    const rng = h('input', {
      type: 'range', min: 0, max: 15, value: sig, 'aria-label': 'Lectern signal strength',
      onchange: guard((e) => {
        const v = Number(e.target.value);
        out.textContent = `${v}/15`;
        const port = (state.circuit.inputs || []).find((p) => samePos(p.pos, blk.pos));
        if (port) applyTimelineAction({ type: 'set_input', port: port.name, value: v });
        else setProp({ signal: v }, `Lectern signal: ${v}/15`);
      }),
    });
    rows.push(h('div', { class: 'slider-row' }, h('label', {}, 'Signal'), rng, out));
  }
  if (blk.type === 'chiseled_bookshelf') {
    const curF = blk.props?.facing || 'north';
    rows.push(h('div', { class: 'action-row' },
      h('span', { class: 'action-label' }, 'Facing'),
      h('div', { class: 'segmented sm' }, ...CARDINAL_DIRS.map((d) => h('button', {
        'aria-pressed': String(curF === d),
        onclick: guard(() => setProp({ props: { ...(blk.props || {}), facing: d } }, `Bookshelf facing: ${d}`)),
      }, d[0].toUpperCase())))));
    rows.push(h('div', { class: 'action-row' },
      h('span', { class: 'action-label' }, 'Slots'),
      h('div', { class: 'segmented sm' }, ...[0, 1, 2, 3, 4, 5].map((si) => {
        const occ = blk.props?.[`slot_${si}_occupied`] === 'true';
        return h('button', {
          'aria-pressed': String(occ),
          title: `Toggle book slot ${si + 1}`,
          onclick: guard(() => setProp({
            props: { ...(blk.props || {}), [`slot_${si}_occupied`]: occ ? 'false' : 'true' },
          }, `Slot ${si + 1}: ${occ ? 'Empty' : 'Book'}`)),
        }, String(si + 1));
      }))));
  }
  if (DIRECTIONAL_KINDS.has(blk.type)) {
    const dirs = SIX_DIR_KINDS.has(blk.type) ? SIX_DIRS : CARDINAL_DIRS;
    const cur = blk.facing || 'east';
    rows.push(h('div', { class: 'action-row' },
      h('span', { class: 'action-label' }, 'Facing'),
      h('div', { class: 'segmented sm' }, ...dirs.map((d) => h('button', {
        'aria-pressed': String(cur === d),
        title: `Face ${d}`,
        onclick: guard(() => setProp({ facing: d }, `Rotated ${getBlockLabel(blk.type)} to ${d}`)),
      }, d[0].toUpperCase())))));
  }
  const cat = getCatalogEntry(blk.type);
  if (cat?.shape === 'slab') {
    const cur = blk.props?.type || 'bottom';
    rows.push(h('div', { class: 'action-row' },
      h('span', { class: 'action-label' }, 'Slab'),
      h('div', { class: 'segmented sm' }, ...['bottom', 'top', 'double'].map((st) => h('button', {
        'aria-pressed': String(cur === st),
        onclick: guard(() => setProp({ props: { ...(blk.props || {}), type: st } }, `Slab type: ${st}`)),
      }, st)))));
  }
  if (cat?.shape === 'stairs') {
    const curF = blk.props?.facing || 'east';
    const curH = blk.props?.half || 'bottom';
    rows.push(h('div', { class: 'action-row' },
      h('span', { class: 'action-label' }, 'Facing'),
      h('div', { class: 'segmented sm' }, ...CARDINAL_DIRS.map((d) => h('button', {
        'aria-pressed': String(curF === d),
        onclick: guard(() => setProp({ props: { ...(blk.props || {}), facing: d } }, `Stairs facing: ${d}`)),
      }, d[0].toUpperCase())))));
    rows.push(h('div', { class: 'action-row' },
      h('span', { class: 'action-label' }, 'Half'),
      h('div', { class: 'segmented sm' }, ...['bottom', 'top'].map((hf) => h('button', {
        'aria-pressed': String(curH === hf),
        onclick: guard(() => setProp({ props: { ...(blk.props || {}), half: hf } }, `Stairs half: ${hf}`)),
      }, hf)))));
  }
  if (blk.type?.endsWith('_log') || blk.type?.endsWith('_wood') || blk.type?.endsWith('_pillar') || blk.type === 'hay_block') {
    const curA = blk.props?.axis || 'y';
    rows.push(h('div', { class: 'action-row' },
      h('span', { class: 'action-label' }, 'Axis'),
      h('div', { class: 'segmented sm' }, ...['y', 'x', 'z'].map((ax) => h('button', {
        'aria-pressed': String(curA === ax),
        onclick: guard(() => setProp({ props: { ...(blk.props || {}), axis: ax } }, `Axis: ${ax.toUpperCase()}`)),
      }, ax.toUpperCase())))));
  }

  // Wave 16 UX Superpower 1: Universal Inspector Blockstate Quick-Toggles (Undo-tracked via applyBatchBlockChanges!)
  const bMcId = String(blk.props?._mc_id || blk._mc_id || blk.type || '').toLowerCase().replace(/^minecraft:/, '');
  const props = blk.props || {};
  const isWaterloggable =
    props.waterlogged !== undefined || blk.waterlogged !== undefined ||
    cat?.shape === 'slab' || cat?.shape === 'stairs' || cat?.shape === 'fence' || cat?.shape === 'wall' ||
    bMcId === 'chest' || bMcId === 'trapped_chest' || bMcId === 'ender_chest' || bMcId === 'campfire' || bMcId === 'soul_campfire' ||
    bMcId === 'rail' || bMcId.endsWith('_rail') || bMcId.endsWith('_trapdoor') || bMcId === 'trapdoor' ||
    bMcId === 'chain' || bMcId === 'lantern' || bMcId === 'soul_lantern' || bMcId === 'scaffolding' ||
    bMcId === 'conduit' || bMcId === 'heavy_core' || bMcId === 'amethyst_cluster' || bMcId.endsWith('_amethyst_bud') ||
    bMcId === 'lightning_rod' || bMcId.endsWith('_lightning_rod') || bMcId === 'pointed_dripstone' ||
    bMcId === 'sculk_sensor' || bMcId === 'calibrated_sculk_sensor' || bMcId === 'sculk_shrieker' ||
    bMcId.endsWith('_leaves') || bMcId.endsWith('_sign') || bMcId === 'candle' || bMcId.endsWith('_candle') ||
    bMcId.endsWith('glass_pane') || bMcId.endsWith('copper_grate') || WATERLOGGABLE_IDS.has(bMcId);
  if (isWaterloggable) {
    const isWl = blk.waterlogged === true || props.waterlogged === 'true';
    rows.push(makeBoolRow('Waterlogged', isWl, 'Wet', 'Dry', (v) =>
      setBlockStateProp('waterlogged', v ? 'true' : 'false', `Waterlogged: ${v ? 'true' : 'false'}`, { waterlogged: v })));
  }

  const isLitBlock =
    props.lit !== undefined || blk.lit !== undefined ||
    bMcId === 'lamp' || bMcId === 'redstone_lamp' || bMcId === 'copper_bulb' || bMcId.endsWith('_copper_bulb') ||
    bMcId === 'campfire' || bMcId === 'soul_campfire' || bMcId === 'furnace' || bMcId === 'blast_furnace' || bMcId === 'smoker' ||
    bMcId === 'candle' || bMcId.endsWith('_candle') || bMcId === 'redstone_ore' || bMcId === 'deepslate_redstone_ore';
  if (isLitBlock && blk.type !== 'lever' && blk.type !== 'button') {
    const isLit = blk.lit === true || props.lit === 'true';
    rows.push(makeBoolRow('Lit', isLit, 'Lit', 'Off', (v) =>
      setBlockStateProp('lit', v ? 'true' : 'false', `${getBlockLabel(blk.type)} lit: ${v ? 'ON' : 'OFF'}`, { lit: v })));
  } else if (
    blk.type !== 'lever' && blk.type !== 'button' &&
    (props.powered !== undefined || bMcId === 'copper_bulb' || bMcId.endsWith('_copper_bulb') || bMcId === 'tripwire' || bMcId === 'tripwire_hook')
  ) {
    const isPow = blk.powered === true || props.powered === 'true';
    rows.push(makeBoolRow('Powered', isPow, 'ON', 'OFF', (v) =>
      setBlockStateProp('powered', v ? 'true' : 'false', `${getBlockLabel(blk.type)} powered: ${v ? 'ON' : 'OFF'}`, { powered: v })));
  }

  const AGE_MAX_MAP = {
    wheat: 7, carrots: 7, potatoes: 7, melon_stem: 7, pumpkin_stem: 7,
    beetroots: 3, nether_wart: 3, sweet_berry_bush: 3, cocoa: 2,
    chorus_flower: 5, bamboo: 1, cactus: 15, sugar_cane: 15, kelp: 25,
    torchflower_crop: 1, pitcher_crop: 4,
  };
  if (AGE_MAX_MAP[bMcId] !== undefined || props.age !== undefined) {
    const maxAge = AGE_MAX_MAP[bMcId] ?? 7;
    const curAge = Number(props.age ?? blk.age ?? 0) | 0;
    rows.push(makeStepperRow('Age', curAge, 0, maxAge, (nv) =>
      setBlockStateProp('age', nv, `${getBlockLabel(blk.type)} age: ${nv}/${maxAge}`, { age: nv })));
  }
  if (bMcId === 'farmland' || props.moisture !== undefined) {
    const curM = Number(props.moisture ?? 0) | 0;
    rows.push(makeStepperRow('Moisture', curM, 0, 7, (nv) =>
      setBlockStateProp('moisture', nv, `Farmland moisture: ${nv}/7`)));
  }
  if (bMcId === 'turtle_egg' || props.eggs !== undefined) {
    const curEggs = Number(props.eggs ?? 1) | 0;
    const curHatch = Number(props.hatch ?? 0) | 0;
    rows.push(makeStepperRow('Eggs', curEggs, 1, 4, (nv) =>
      setBlockStateProp('eggs', nv, `Turtle eggs: ${nv}/4`)));
    rows.push(makeStepperRow('Hatch', curHatch, 0, 2, (nv) =>
      setBlockStateProp('hatch', nv, `Turtle egg hatch: ${nv}/2`)));
  }
  if (bMcId === 'snow' || props.layers !== undefined) {
    const curL = Number(props.layers ?? 1) | 0;
    rows.push(makeStepperRow('Layers', curL, 1, 8, (nv) =>
      setBlockStateProp('layers', nv, `Snow layers: ${nv}/8`)));
  }
  if (bMcId === 'respawn_anchor' || props.charges !== undefined) {
    const curCh = Number(props.charges ?? 0) | 0;
    rows.push(makeStepperRow('Charges', curCh, 0, 4, (nv) =>
      setBlockStateProp('charges', nv, `Respawn Anchor charges: ${nv}/4`)));
  }
  if (bMcId === 'cake' || props.bites !== undefined) {
    const curB = Number(props.bites ?? 0) | 0;
    rows.push(makeStepperRow('Bites', curB, 0, 6, (nv) =>
      setBlockStateProp('bites', nv, `Cake bites: ${nv}/6`)));
  }
  if (bMcId === 'beehive' || bMcId === 'bee_nest' || props.honey_level !== undefined) {
    const curH = Number(props.honey_level ?? 0) | 0;
    rows.push(makeStepperRow('Honey', curH, 0, 5, (nv) =>
      setBlockStateProp('honey_level', nv, `Honey level: ${nv}/5`)));
  }
  if (bMcId === 'candle' || bMcId.endsWith('_candle') || props.candles !== undefined) {
    const curC = Number(props.candles ?? 1) | 0;
    rows.push(makeStepperRow('Candles', curC, 1, 4, (nv) =>
      setBlockStateProp('candles', nv, `Candles: ${nv}/4`)));
  }
  if (blk.type === 'dust' || bMcId === 'redstone_wire') {
    const isDot = blk.dot === true || props.dot === 'true' ||
      (props.north === 'none' && props.south === 'none' && props.east === 'none' && props.west === 'none');
    rows.push(makeBoolRow('Wire shape', isDot, 'Dot', 'Cross', (v) => {
      const sideVal = v ? 'none' : 'side';
      const nextProps = { ...props, dot: v ? 'true' : 'false', north: sideVal, south: sideVal, east: sideVal, west: sideVal };
      setProp({ dot: v, props: nextProps }, `Redstone wire: ${v ? 'Dot' : 'Cross'}`);
    }));
  }
  if (blk.type === 'hopper' || bMcId === 'hopper') {
    const isLocked = blk.locked === true || props.enabled === 'false';
    rows.push(makeBoolRow('Hopper', isLocked, 'Locked', 'Enabled', (v) =>
      setBlockStateProp('enabled', v ? 'false' : 'true', `Hopper ${v ? 'locked' : 'enabled'}`, { locked: v })));
  }

  // Block-specific Live Engine Action Triggers (Waves 12-16)
  const triggerBtns = [];
  if (bMcId === 'campfire' || bMcId === 'soul_campfire') {
    triggerBtns.push(
      h('button', {
        type: 'button',
        class: 'sm',
        title: 'Place raw food item onto this Campfire to cook (up to 4 slots)',
        onclick: guard(() => {
          const rawItem = String($('insertItemType')?.value || 'beef').replace(/^entity:/, '').replace(/^minecraft:/, '').trim() || 'beef';
          const res = callTimelineTriggerRpc('timeline_campfire_add_item', { pos: blk.pos, item: rawItem }, '');
          if (res?.ok) toast(`Campfire slot ${(res.slot ?? 0) + 1}: cooking ${rawItem} (${res.cooking_slots ?? 1}/4 slots)`);
        }),
      }, 'Add Food'),
      h('button', {
        type: 'button',
        class: 'sm',
        title: 'Extinguish Campfire (drops cooking items)',
        onclick: guard(() => {
          const res = callTimelineTriggerRpc('timeline_extinguish_campfire', { pos: blk.pos }, '');
          if (res?.ok) toast(res.was_lit ? `Extinguished Campfire at (${fmtPos(blk.pos)})` : `Campfire was already extinguished`);
        }),
      }, 'Extinguish'),
    );
  }
  if (bMcId === 'end_portal_frame') {
    triggerBtns.push(h('button', {
      type: 'button',
      class: 'sm',
      title: 'Insert Eye of Ender into this End Portal Frame (activates 3x3 End Portal when all 12 frames have eyes!)',
      onclick: guard(() => {
        const res = callTimelineTriggerRpc('timeline_insert_ender_eye', { pos: blk.pos }, '');
        if (res?.ok) {
          toast(res.portal_activated
            ? `End Portal ACTIVATED! (${res.portal_blocks_created ?? 9} portal blocks, SS ${res.comparator_signal ?? 15})`
            : `Inserted Eye of Ender (SS ${res.comparator_signal ?? 15})`);
        }
      }),
    }, 'Insert Eye'));
  }
  if (bMcId === 'tripwire') {
    triggerBtns.push(
      h('button', {
        type: 'button',
        class: 'sm',
        title: 'Disarm Tripwire silently with Shears (breaks without pulsing attached hooks)',
        onclick: guard(() => {
          const res = callTimelineTriggerRpc('timeline_break_tripwire', { pos: blk.pos, with_shears: true }, '');
          if (res?.ok) toast(`Disarmed Tripwire with Shears (${res.hooks_pulsed ?? 0} hooks pulsed)`);
        }),
      }, 'Shears Disarm'),
      h('button', {
        type: 'button',
        class: 'sm',
        title: 'Break Tripwire without Shears (triggers attached Tripwire Hooks!)',
        onclick: guard(() => {
          const res = callTimelineTriggerRpc('timeline_break_tripwire', { pos: blk.pos, with_shears: false }, '');
          if (res?.ok) toast(`Broke Tripwire (${res.hooks_pulsed ?? 0} hooks pulsed)`);
        }),
      }, 'Break Wire'),
    );
  }
  if (
    bMcId === 'lightning_rod' || bMcId.endsWith('_lightning_rod') ||
    bMcId.includes('copper') || bMcId.startsWith('waxed_') ||
    bMcId.includes('exposed_') || bMcId.includes('weathered_') || bMcId.includes('oxidized_')
  ) {
    triggerBtns.push(h('button', {
      type: 'button',
      class: 'sm',
      title: 'Strike lightning onto this block (redirected to nearby Lightning Rods, de-oxidizes unwaxed copper)',
      onclick: guard(() => callTimelineTriggerRpc('timeline_strike_lightning', { pos: blk.pos }, `Struck lightning at (${fmtPos(blk.pos)})`)),
    }, icon('bolt', 'i i-sm'), 'Strike Lightning'));
    if (bMcId.includes('copper') || bMcId.startsWith('waxed_') || bMcId.includes('exposed_') || bMcId.includes('weathered_') || bMcId.includes('oxidized_')) {
      triggerBtns.push(h('button', {
        type: 'button',
        class: 'sm',
        title: 'Right-click with Axe: strip wax or scrape one oxidation stage (Wave 17 RPC)',
        onclick: guard(() => callTimelineTriggerRpc('timeline_scrape_copper', { pos: blk.pos }, `Scraped copper at (${fmtPos(blk.pos)})`)),
      }, 'Axe Scrape'));
    }
  }
  if (bMcId === 'spawner' || bMcId === 'trial_spawner') {
    const spMobs = ['silverfish', 'zombie', 'skeleton', 'creeper', 'blaze'];
    const curMob = String(blk.spawn_mob || blk.block_entity?.spawn_mob || 'zombie').toLowerCase();
    const nextMob = spMobs[(spMobs.indexOf(curMob) + 1) % spMobs.length];
    triggerBtns.push(h('button', {
      type: 'button',
      class: 'sm',
      title: `Set Spawner mob to ${nextMob} (delay 20 GT)`,
      onclick: guard(() => callTimelineTriggerRpc('timeline_set_spawner_mob', { pos: blk.pos, mob: nextMob, delay: 20 }, `Set spawner at (${fmtPos(blk.pos)}) to ${nextMob}`)),
    }, `Set Mob: ${nextMob}`));
  }
  if (
    bMcId === 'chest' || bMcId === 'trapped_chest' || bMcId === 'barrel' || bMcId === 'ender_chest' ||
    bMcId === 'shulker_box' || bMcId.endsWith('_shulker_box') ||
    bMcId === 'gold_ore' || bMcId === 'deepslate_gold_ore' || bMcId === 'nether_gold_ore' ||
    bMcId === 'gold_block' || bMcId === 'gilded_blackstone' || bMcId === 'raw_gold_block'
  ) {
    const isGoldBlock = bMcId.includes('gold') || bMcId === 'gilded_blackstone';
    const act = isGoldBlock ? 'mine_gold' : 'open_container';
    triggerBtns.push(h('button', {
      type: 'button',
      class: 'sm',
      title: isGoldBlock ? 'Mine gold near Piglins (triggers Piglin aggro even with gold armor!)' : 'Open container near Piglins (triggers Piglin aggro!)',
      onclick: guard(() => callTimelineTriggerRpc('timeline_interact_piglin_trigger', { pos: blk.pos, action: act }, `Piglin trigger (${act}) at (${fmtPos(blk.pos)})`)),
    }, isGoldBlock ? 'Mine Gold (Piglin)' : 'Open (Piglin)'));
  }
  if (bMcId === 'redstone_ore' || bMcId === 'deepslate_redstone_ore') {
    triggerBtns.push(h('button', {
      type: 'button',
      class: 'sm',
      title: 'Interact with Redstone Ore to light it and emit a block update (BUD)',
      onclick: guard(() => callTimelineTriggerRpc('timeline_interact_redstone_ore', { pos: blk.pos }, `Triggered Redstone Ore BUD at (${fmtPos(blk.pos)})`)),
    }, 'Trigger BUD'));
  }
  if (bMcId.endsWith('_bed')) {
    triggerBtns.push(h('button', {
      type: 'button',
      class: 'sm',
      title: 'Interact with Bed (explodes with power 5.0 in Nether / End dimensions!)',
      onclick: guard(() => callTimelineTriggerRpc('timeline_interact_bed', { pos: blk.pos }, `Interacted with Bed at (${fmtPos(blk.pos)})`)),
    }, 'Interact Bed'));
  }
  if (bMcId === 'respawn_anchor') {
    triggerBtns.push(h('button', {
      type: 'button',
      class: 'sm',
      title: 'Trigger Respawn Anchor (explodes outside Nether when charged, or inspects charge state)',
      onclick: guard(() => callTimelineTriggerRpc('timeline_interact_respawn_anchor', { pos: blk.pos }, `Triggered Respawn Anchor at (${fmtPos(blk.pos)})`)),
    }, 'Trigger Anchor'));
  }
  if (bMcId === 'dragon_egg') {
    triggerBtns.push(h('button', {
      type: 'button',
      class: 'sm',
      title: 'Interact with Dragon Egg to teleport it deterministically within 15x7x15',
      onclick: guard(() => callTimelineTriggerRpc('timeline_interact_dragon_egg', { pos: blk.pos }, `Teleported Dragon Egg from (${fmtPos(blk.pos)})`)),
    }, 'Teleport Egg'));
  }
  if (bMcId === 'vault') {
    triggerBtns.push(
      h('button', {
        type: 'button',
        class: 'sm',
        title: 'Interact with Vault using a Trial Key (or Ominous Trial Key if ominous)',
        onclick: guard(() => callTimelineTriggerRpc('timeline_interact_vault', { pos: blk.pos }, `Interacted with Vault at (${fmtPos(blk.pos)})`)),
      }, 'Unlock Vault'),
      h('button', {
        type: 'button',
        class: 'sm',
        title: 'Apply Ominous Bottle effect near this Vault',
        onclick: guard(() => callTimelineTriggerRpc('timeline_apply_ominous_bottle', { pos: blk.pos }, `Applied Ominous Bottle at (${fmtPos(blk.pos)})`)),
      }, 'Ominous Bottle'),
    );
  }
  if (bMcId === 'trial_spawner') {
    triggerBtns.push(h('button', {
      type: 'button',
      class: 'sm',
      title: 'Apply Ominous Bottle (Bad Omen) to trigger an Ominous Trial Spawner',
      onclick: guard(() => callTimelineTriggerRpc('timeline_apply_ominous_bottle', { pos: blk.pos }, `Applied Ominous Bottle to Trial Spawner at (${fmtPos(blk.pos)})`)),
    }, 'Ominous Bottle'));
  }
  if (bMcId === 'bell') {
    triggerBtns.push(h('button', {
      type: 'button',
      class: 'sm',
      title: 'Ring Bell. With a raider within 32 blocks it resonates, then reveals every raider within 48',
      onclick: guard(() => ringBell(blk.pos)),
    }, 'Ring Bell'));
  }
  if (bMcId === 'anvil' || bMcId === 'chipped_anvil' || bMcId === 'damaged_anvil' || bMcId === 'grindstone') {
    const mode = bMcId === 'grindstone' ? 'grindstone' : 'anvil';
    triggerBtns.push(h('button', {
      type: 'button',
      class: 'sm',
      title: `Combine, repair${mode === 'anvil' ? ', rename' : ' or strip enchantments'} with this ${mode}`,
      onclick: () => openWorkshop(mode),
    }, mode === 'anvil' ? 'Use Anvil' : 'Use Grindstone'));
  }
  if (bMcId === 'enchanting_table') {
    triggerBtns.push(h('button', {
      type: 'button',
      class: 'sm',
      title: 'Show what this table offers for an item, with the shelves around it',
      onclick: () => openWorkshop('enchant'),
    }, 'Enchant'));
  }
  if (bMcId === 'cake') {
    triggerBtns.push(h('button', {
      type: 'button',
      class: 'sm',
      title: 'Eat 1 slice of Cake (increments bites 0..6, reducing comparator signal 14 -> 2 -> air)',
      onclick: guard(() => callTimelineTriggerRpc('timeline_eat_cake', { pos: blk.pos }, `Ate Cake slice at (${fmtPos(blk.pos)})`)),
    }, 'Eat Slice'));
  }
  if (bMcId === 'composter') {
    triggerBtns.push(h('button', {
      type: 'button',
      class: 'sm',
      title: 'Insert compostable item into Composter (raises level 0..8 for comparator & bonemeal)',
      onclick: guard(() => callTimelineTriggerRpc('timeline_compost_item', { pos: blk.pos, item: 'wheat' }, `Composted wheat at (${fmtPos(blk.pos)})`)),
    }, 'Compost Item'));
  }
  if (bMcId === 'beehive' || bMcId === 'bee_nest') {
    triggerBtns.push(
      h('button', {
        type: 'button',
        class: 'sm',
        title: 'Shear Beehive / Bee Nest for 3 Honeycomb (requires honey_level=5; calm if campfire below)',
        onclick: guard(() => harvestBeehiveRpc({ pos: blk.pos, tool: 'shears', source: 'player' })),
      }, 'Shear Hive'),
      h('button', {
        type: 'button',
        class: 'sm',
        title: 'Collect Honey Bottle with Glass Bottle (resets honey_level to 0)',
        onclick: guard(() => harvestBeehiveRpc({ pos: blk.pos, tool: 'glass_bottle', source: 'player' })),
      }, 'Bottle Honey'),
    );
  }
  if (bMcId === 'cauldron' || bMcId === 'water_cauldron' || bMcId === 'potion_cauldron' || (blk.type === 'container' && blk.kind === 'cauldron')) {
    triggerBtns.push(
      h('button', {
        type: 'button',
        class: 'sm',
        title: 'Pour Swiftness Potion into Cauldron (Bedrock potion cauldron parity, raises level)',
        onclick: guard(() => interactCauldronRpc({ pos: blk.pos, action: 'pour_potion', potion: 'swiftness' })),
      }, 'Pour Potion'),
      h('button', {
        type: 'button',
        class: 'sm',
        title: 'Dip arrows into Potion Cauldron to craft Tipped Arrows',
        onclick: guard(() => interactCauldronRpc({ pos: blk.pos, action: 'dip_arrows', arrow_count: 16 })),
      }, 'Dip Arrows'),
    );
  }
  if (bMcId === 'chiseled_bookshelf') {
    triggerBtns.push(h('button', {
      type: 'button',
      class: 'sm',
      title: 'Interact with next Chiseled Bookshelf slot via WASM RPC (updates last_interacted_slot comparator SS 1..6)',
      onclick: guard(() => {
        let nextSlot = 0;
        for (let si = 0; si < 6; si++) {
          if (blk.props?.[`slot_${si}_occupied`] !== 'true') { nextSlot = si; break; }
        }
        interactBookshelfRpc({ pos: blk.pos, slot: nextSlot, book: 'book' });
      }),
    }, 'Interact Slot'));
  }
  if (isLecternBlock(blk)) {
    triggerBtns.push(h('button', {
      type: 'button',
      class: 'sm',
      title: 'Turn Lectern book page via WASM RPC (emits 2-GT lectern pulse + updates comparator SS)',
      onclick: guard(() => interactBookshelfRpc({ pos: blk.pos, lectern_action: 'turn_page' })),
    }, 'Turn Page'));
  }
  if (triggerBtns.length) {
    rows.push(h('div', { class: 'action-row' },
      h('span', { class: 'action-label' }, 'Trigger'),
      h('div', { class: 'row compact' }, ...triggerBtns)));
  }

  // Generic World Triggers neatly tucked into a collapsible row so block-specific controls stay uncluttered
  rows.push(h('details', { class: 'world-triggers-details' },
    h('summary', { class: 'world-triggers-summary' }, 'World triggers'),
    h('div', { class: 'world-triggers-body' },
      h('button', {
        type: 'button',
        class: 'sm',
        title: 'Ignite block / light Nether portal, TNT, campfire, or fire/soul fire above',
        onclick: guard(() => callTimelineTriggerRpc('timeline_ignite_block', { pos: blk.pos }, `Ignited at (${fmtPos(blk.pos)})`)),
      }, 'Ignite'),
      h('button', {
        type: 'button',
        class: 'sm',
        title: 'Throw Splash Water Potion at this block (extinguishes fire/campfires & damages Endermen/Blazes)',
        onclick: guard(() => callTimelineTriggerRpc('timeline_throw_potion', { pos: blk.pos, potion: 'water', effect: 'water' }, `Threw Splash Water Potion at (${fmtPos(blk.pos)})`)),
      }, 'Splash Water'),
      h('button', {
        type: 'button',
        class: 'sm',
        title: 'Throw Splash Weakness Potion at this block (prepares Zombie Villagers for Golden Apple cure)',
        onclick: guard(() => callTimelineTriggerRpc('timeline_throw_potion', { pos: blk.pos, potion: 'weakness', effect: 'weakness' }, `Threw Splash Weakness Potion at (${fmtPos(blk.pos)})`)),
      }, 'Splash Weakness'),
      h('button', {
        type: 'button',
        class: 'sm',
        title: 'Throw Lingering Poison Potion here (spawns shrinking area_effect_cloud)',
        onclick: guard(() => launchLingeringRpc({ pos: [blk.pos[0] + 0.5, blk.pos[1] + 1.2, blk.pos[2] + 0.5], kind: 'lingering_potion', potion: 'poison' })),
      }, 'Lingering Potion'),
      h('button', {
        type: 'button',
        class: 'sm',
        title: 'Launch Dragon Fireball here (creates purple Dragon Breath cloud)',
        onclick: guard(() => launchLingeringRpc({ pos: [blk.pos[0] + 0.5, blk.pos[1] + 1.5, blk.pos[2] + 0.5], kind: 'dragon_fireball' })),
      }, 'Dragon Breath'),
      h('button', {
        type: 'button',
        class: 'sm',
        title: 'Provoke nearby Zombified Piglins into pack aggro around this coordinate',
        onclick: guard(() => callTimelineTriggerRpc('timeline_provoke_zombified_piglins', { pos: blk.pos }, `Provoked Zombified Piglins near (${fmtPos(blk.pos)})`)),
      }, 'Provoke Piglins'))));

  // Custom Port Binding UI for port-eligible blocks (Input/Output bind, rename, unbind)
  if (isPortEligibleBlock(blk)) {
    rows.push(buildPortBindingRow(blk));
  }

  box.hidden = rows.length === 0;
  box.replaceChildren(...rows);
}

const PORT_ELIGIBLE_TYPES = new Set([
  'lever', 'button', 'lectern', 'lamp', 'copper_bulb', 'note_block', 'dust',
  'comparator', 'repeater', 'piston', 'sticky_piston', 'container', 'hopper',
  'dropper', 'dispenser', 'rail', 'pressure_plate', 'target',
  'sculk_sensor', 'calibrated_sculk_sensor', 'daylight_detector',
]);

function isPortEligibleBlock(blk) {
  if (!blk || !blk.type) return false;
  const t = blk.type;
  if (PORT_ELIGIBLE_TYPES.has(t) || CONTAINER_DIRECT_TYPES.has(t)) return true;
  if (t.endsWith('_button') || t.endsWith('_pressure_plate') || t.endsWith('_copper_bulb') || t.endsWith('_rail') || t.endsWith('_shulker_box')) {
    return true;
  }
  return false;
}

function mutatePortBindings(mutator, toastMsg) {
  const live = getCurrentLiveCircuit();
  if (!live) return;
  const selPos = state.selectedPos ? [...state.selectedPos] : null;
  live.inputs = (live.inputs || []).map((p) => ({ ...p, pos: [...p.pos] }));
  live.outputs = (live.outputs || []).map((p) => ({ ...p, pos: [...p.pos] }));
  mutator(live);
  openCircuit(live, { resetCamera: false });
  if (selPos) {
    state.selectedPos = selPos;
    state.renderer?.setSelectedPos(selPos);
    updateInspector(selPos, true);
  }
  renderPorts();
  waveform.reset(false);
  if (waveform.open) waveform.draw();
  refreshBreakpointPortSelect();
  generatePresetTrials();
  if (toastMsg) toast(toastMsg);
}

function buildPortBindingRow(blk) {
  const inputs = state.circuit?.inputs || [];
  const outputs = state.circuit?.outputs || [];
  const inIdx = inputs.findIndex((p) => samePos(p.pos, blk.pos));
  const outIdx = outputs.findIndex((p) => samePos(p.pos, blk.pos));
  const existing = inIdx >= 0
    ? { role: 'input', idx: inIdx, port: inputs[inIdx] }
    : (outIdx >= 0 ? { role: 'output', idx: outIdx, port: outputs[outIdx] } : null);

  if (existing) {
    const p = existing.port;
    const isInput = existing.role === 'input';
    const kind = p.kind || (p.analog ? 'analog' : 'digital');
    const renameInput = h('input', {
      type: 'text',
      class: 'mono port-bind-name grow',
      value: p.name,
      spellcheck: 'false',
      autocomplete: 'off',
      'aria-label': 'Port name',
      hidden: true,
    });
    const pill = h('span', { class: `port-bind-pill mono ${isInput ? 'role-in' : 'role-out'}` },
      `${isInput ? 'IN' : 'OUT'}: ${p.name} (${kind})`);
    const btnRename = h('button', { class: 'sm', type: 'button' }, 'Rename');
    const btnSave = h('button', { class: 'sm primary', type: 'button', hidden: true }, 'Save');
    const btnUnbind = h('button', {
      class: 'sm',
      type: 'button',
      onclick: guard(() => {
        mutatePortBindings((live) => {
          if (isInput) live.inputs = live.inputs.filter((x) => !samePos(x.pos, blk.pos));
          else live.outputs = live.outputs.filter((x) => !samePos(x.pos, blk.pos));
        }, `Unbound ${isInput ? 'input' : 'output'} port ${p.name}`);
      }),
    }, 'Unbind');

    const commitRename = guard(() => {
      const nextName = renameInput.value.trim().replace(/\s+/g, '_');
      if (!nextName) { toast('Enter a non-empty port name.'); return; }
      if (nextName === p.name) {
        renameInput.hidden = true;
        btnSave.hidden = true;
        pill.hidden = false;
        btnRename.hidden = false;
        return;
      }
      mutatePortBindings((live) => {
        const arr = isInput ? live.inputs : live.outputs;
        const target = arr.find((x) => samePos(x.pos, blk.pos));
        if (target) target.name = nextName;
      }, `Renamed port ${p.name} -> ${nextName}`);
    });

    btnRename.onclick = () => {
      pill.hidden = true;
      btnRename.hidden = true;
      renameInput.hidden = false;
      btnSave.hidden = false;
      renameInput.focus();
      renameInput.select();
    };
    btnSave.onclick = commitRename;
    renameInput.onkeydown = (e) => {
      if (e.key === 'Enter') { e.preventDefault(); commitRename(); }
      else if (e.key === 'Escape') {
        renameInput.value = p.name;
        renameInput.hidden = true;
        btnSave.hidden = true;
        pill.hidden = false;
        btnRename.hidden = false;
      }
    };

    return h('div', { class: 'port-bind-box' },
      h('div', { class: 'action-row' },
        h('span', { class: 'action-label' }, 'Port'),
        pill,
        renameInput,
        btnRename,
        btnSave,
        btnUnbind));
  }

  // Unbound port-eligible block: inline Bind controls
  const defaultIsInput = blk.type === 'lever' || blk.type === 'button' || blk.type.endsWith('_button') || isLecternBlock(blk);
  const defaultIsAnalog = isLecternBlock(blk) || blk.type === 'comparator' || blk.type === 'container' ||
    CONTAINER_DIRECT_TYPES.has(blk.type) || blk.type === 'hopper' || blk.type === 'target' ||
    blk.type === 'daylight_detector' || blk.type === 'sculk_sensor' || blk.type === 'calibrated_sculk_sensor';
  const usedNames = new Set([...inputs.map((p) => p.name), ...outputs.map((p) => p.name)]);
  const makeDefaultName = (role) => {
    const pfx = role === 'input' ? 'IN' : 'OUT';
    let idx = 1;
    while (usedNames.has(`${pfx}_${idx}`)) idx++;
    return `${pfx}_${idx}`;
  };
  const nameInput = h('input', {
    type: 'text',
    class: 'mono port-bind-name grow',
    value: makeDefaultName(defaultIsInput ? 'input' : 'output'),
    placeholder: 'Port name',
    spellcheck: 'false',
    autocomplete: 'off',
    'aria-label': 'New port name',
  });
  const roleSel = h('select', { 'aria-label': 'Port role' },
    h('option', { value: 'input', selected: defaultIsInput }, 'Input'),
    h('option', { value: 'output', selected: !defaultIsInput }, 'Output'));
  const kindSel = h('select', { 'aria-label': 'Port signal kind' },
    h('option', { value: 'digital', selected: !defaultIsAnalog }, 'digital'),
    h('option', { value: 'analog', selected: defaultIsAnalog }, 'analog'));
  roleSel.onchange = () => {
    if (/^(IN|OUT)_\d+$/.test(nameInput.value.trim())) {
      nameInput.value = makeDefaultName(roleSel.value);
    }
  };
  const btnBind = h('button', {
    class: 'sm primary',
    type: 'button',
    onclick: guard(() => {
      const pname = nameInput.value.trim().replace(/\s+/g, '_');
      if (!pname) { toast('Enter a port name.'); return; }
      const role = roleSel.value;
      const kind = kindSel.value;
      mutatePortBindings((live) => {
        live.inputs = live.inputs.filter((x) => !samePos(x.pos, blk.pos) && x.name !== pname);
        live.outputs = live.outputs.filter((x) => !samePos(x.pos, blk.pos) && x.name !== pname);
        const entry = { name: pname, pos: [...blk.pos], kind };
        if (role === 'input') live.inputs.push(entry);
        else live.outputs.push(entry);
      }, `Bound ${role} port ${pname} (${kind}) at ${fmtPos(blk.pos)}`);
    }),
  }, 'Bind Port');

  return h('div', { class: 'port-bind-box' },
    h('div', { class: 'action-row' },
      h('span', { class: 'action-label' }, 'Port'),
      nameInput,
      roleSel),
    h('div', { class: 'action-row' },
      h('span', { class: 'action-label' }, 'Kind'),
      kindSel,
      btnBind));
}

const DYE_ORDER = ['white', 'orange', 'magenta', 'light_blue', 'yellow', 'lime', 'pink', 'gray', 'light_gray', 'cyan', 'purple', 'blue', 'brown', 'green', 'red', 'black'];
const HORSE_COATS = ['white', 'creamy', 'chestnut', 'brown', 'black', 'gray', 'dark_brown'];
const HORSE_MARKINGS = ['none', 'white', 'white_field', 'white_dots', 'black_dots'];
const FROG_VARIANTS = ['temperate', 'cold', 'warm'];

const COMMON_INV_ITEMS = [
  'diamond', 'iron_ingot', 'gold_ingot', 'redstone', 'coal', 'charcoal', 'raw_iron', 'raw_gold',
  'cobblestone', 'stone', 'smooth_stone', 'white_wool', 'bamboo', 'slime_ball', 'slime_block',
  'honey_bottle', 'glass_bottle', 'honey_block', 'honeycomb', 'sugar_cane', 'gunpowder',
  'bone_meal', 'bone', 'arrow', 'ender_pearl', 'blaze_rod', 'breeze_rod', 'wind_charge',
  'shears', 'water_bucket', 'lava_bucket', 'bucket', 'tnt', 'egg', 'trident',
  'diamond_sword', 'wooden_sword', 'shulker_box', 'hopper_minecart', 'chest_minecart',
  'armor_stand', 'sheep_spawn_egg', 'iron_golem_spawn_egg', 'stick', 'oak_planks', 'glass',
  'axolotl_bucket', 'tadpole_bucket', 'cod_bucket', 'salmon_bucket', 'pufferfish_bucket', 'tropical_fish_bucket',
  'powder_snow_bucket', 'milk_bucket', 'saddle', 'chest', 'leather_horse_armor', 'iron_horse_armor',
  'golden_horse_armor', 'diamond_horse_armor', 'golden_carrot', 'hay_block', 'cactus', 'fishing_rod',
  'enchanted_book', 'diamond_pickaxe', 'netherite_sword', 'name_tag', 'creeper_head', 'dragon_head',
];

function maxStackForItemUi(itemId) {
  const s = String(itemId || '').toLowerCase().replace(/^minecraft:/, '');
  if (s === 'bowl' || s.endsWith('_spawn_egg')) return 64;
  if (/(sword|pickaxe|axe|shovel|hoe|bow|crossbow|trident|helmet|chestplate|leggings|boots|elytra|shield|minecart|boat|shulker_box|potion|totem|saddle|horse_armor|[a-z]_bucket$|shears|fishing_rod|enchanted_book)/.test(s)) return 1;
  if (/(ender_pearl|snowball|egg|bucket|sign|banner|honey_bottle|armor_stand)/.test(s)) return 16;
  return 64;
}

function populateItemDatalist() {
  const dl = $('itemCatalogList');
  if (!dl) return;
  const seen = new Set();
  const opts = [];
  const addItem = (id) => {
    if (!id || seen.has(id)) return;
    seen.add(id);
    opts.push(h('option', { value: id }));
  };
  for (const id of COMMON_INV_ITEMS) addItem(id);
  for (const entry of getBlockCatalog()) addItem(entry.id);
  dl.replaceChildren(...opts);
}

const JUKEBOX_SS_DISCS = [
  null,
  'music_disc_13', 'music_disc_cat', 'music_disc_blocks', 'music_disc_chirp', 'music_disc_far',
  'music_disc_mall', 'music_disc_mellohi', 'music_disc_stal', 'music_disc_strad', 'music_disc_ward',
  'music_disc_11', 'music_disc_wait', 'music_disc_pigstep', 'music_disc_otherside', 'music_disc_5',
];

function containerSlotCount(blk) {
  if (!blk) return 27;
  if (blk.type === 'hopper' || blk.type === 'brewing_stand') return 5;
  if (blk.type === 'chiseled_bookshelf') return 6;
  if (blk.type === 'jukebox' || blk.type === 'decorated_pot') return 1;
  if (blk.type === 'dropper' || blk.type === 'dispenser' || blk.type === 'crafter') return 9;
  if (blk.type === 'furnace' || blk.type === 'blast_furnace' || blk.type === 'smoker' || blk.type === 'shelf') return 3;
  if (blk.type === 'container') {
    if (blk.kind === 'crafter') return 9;
    if (blk.kind === 'brewing_stand') return 5;
    if (blk.kind === 'chiseled_bookshelf') return 6;
    if (blk.kind === 'jukebox' || blk.kind === 'decorated_pot') return 1;
    if (blk.kind === 'furnace' || blk.kind === 'blast_furnace' || blk.kind === 'smoker' || blk.kind === 'shelf') return 3;
  }
  return 27;
}

function mutateSelectedContainerInventory(mutator, toastMsg = '', blockMutator = null, undoLabel = 'inventory edit') {
  if (!state.selectedPos || !state.circuit) return;
  const pos = [...state.selectedPos];
  const blk = state.blockByPos.get(posStr(pos));
  if (!isStorageContainer(blk)) return;
  const keepSlot = state.selectedInvSlot;
  const invSize = containerSlotCount(blk);
  const isShulker =
    blk.type === 'shulker_box' ||
    blk.type?.endsWith('_shulker_box') ||
    (blk.type === 'container' && blk.kind === 'shulker_box');

  const prevInvs = structuredClone(state.tlState?.inventories || state.circuit.inventories || []);
  const liveInvs = structuredClone(prevInvs);
  let entry = liveInvs.find((iv) => samePos(iv.pos, pos));
  if (!entry) {
    entry = { pos, size: invSize, is_shulker: isShulker, locked_slots: 0, slots: [] };
    liveInvs.push(entry);
  }
  if (!Array.isArray(entry.slots)) entry.slots = [];
  if (entry.size === undefined) entry.size = invSize;
  if (entry.locked_slots === undefined) entry.locked_slots = 0;

  mutator(entry, invSize);
  entry.slots = entry.slots
    .filter((s) => s && s.count > 0 && s.slot >= 0 && s.slot < entry.size)
    .sort((a, b) => a.slot - b.slot);

  const blocks = state.tlState ? getBlocksArray().map((b) => structuredClone(b)) : structuredClone(state.circuit.blocks || []);
  const prevBlk = structuredClone(blk);
  let nextBlk = null;
  if (typeof blockMutator === 'function') {
    const idx = blocks.findIndex((b) => b?.pos && samePos(b.pos, pos));
    if (idx >= 0) {
      blockMutator(blocks[idx]);
      nextBlk = structuredClone(blocks[idx]);
    }
  }

  state.undoStack.push({
    invPos: [...pos],
    prevInvs,
    nextInvs: structuredClone(liveInvs),
    prevBlk: nextBlk ? prevBlk : null,
    nextBlk,
    label: undoLabel,
  });
  if (state.undoStack.length > 80) state.undoStack.shift();
  state.redoStack.length = 0;
  syncUndoRedoButtons();

  const nextCircuit = {
    ...state.circuit,
    blocks,
    entities: structuredClone(state.tlState?.entities || state.circuit.entities || []),
    inventories: liveInvs,
  };
  state.loadedTemplateClean = false;
  openCircuit(nextCircuit, { resetCamera: false, preserveLightOverlay: state.lightOverlayActive });
  state.selectedPos = pos;
  state.selectedInvSlot = keepSlot;
  state.renderer?.setSelectedPos(pos);
  updateInspector(pos, true);
  scheduleDraftAutosave();
  if (toastMsg) toast(toastMsg);
}

/** Exact Mojang inverse comparator auto-fill for SS 0..15 across all container types! */
function autoFillSelectedContainerForSS(targetSS, stackSize = 64) {
  if (!state.selectedPos) return toast('Select a container first.');
  const blk = state.blockByPos.get(posStr(state.selectedPos));
  const ss = Math.max(0, Math.min(15, Number(targetSS) | 0));
  const bType = blk?.type === 'container' ? (blk.kind || blk.type) : blk?.type;
  if (bType === 'composter') {
    const lvl = Math.min(8, ss);
    applyTimelineAction({ type: 'set_block', pos: blk.pos, block: { ...blk, signal: lvl, props: { ...(blk.props || {}), level: String(lvl) } } });
    toast(`Composter set to level ${lvl} (SS ${lvl})`);
    return;
  }
  if (isLecternBlock(blk)) {
    const port = (state.circuit.inputs || []).find((p) => samePos(p.pos, blk.pos));
    if (port) applyTimelineAction({ type: 'set_input', port: port.name, value: ss });
    else applyTimelineAction({ type: 'set_block', pos: blk.pos, block: { ...blk, signal: ss, has_book: ss > 0, props: { ...(blk.props || {}), has_book: ss > 0 ? 'true' : 'false' } } });
    toast(`Lectern set to SS ${ss}`);
    return;
  }
  if (!isStorageContainer(blk)) return toast('Selected block does not support inventory auto-fill.');
  const invSize = containerSlotCount(blk);
  const t = bType;

  if (t === 'jukebox') {
    const disc = JUKEBOX_SS_DISCS[ss];
    mutateSelectedContainerInventory(
      (entry) => {
        entry.slots = disc ? [{ slot: 0, item: disc, count: 1, max_stack: 1 }] : [];
      },
      disc ? `Jukebox loaded ${disc} (SS ${ss})` : 'Jukebox emptied (SS 0)',
      (b) => {
        b.has_record = !!disc;
        b.signal = ss;
        b.props = { ...(b.props || {}), has_record: disc ? 'true' : 'false' };
        if (disc) b.props.record = disc.replace(/^music_disc_/, '');
        else delete b.props.record;
      },
      `Auto-fill Jukebox SS ${ss}`,
    );
    return;
  }

  if (t === 'chiseled_bookshelf') {
    const count = Math.min(6, ss);
    mutateSelectedContainerInventory(
      (entry) => {
        entry.slots = [];
        for (let i = 0; i < count; i++) {
          entry.slots.push({ slot: i, item: 'book', count: 1, max_stack: 1 });
        }
      },
      `Chiseled Bookshelf filled ${count}/6 books (SS ${count})`,
      (b) => {
        b.occupied_slots = count > 0 ? ((1 << count) - 1) : 0;
        b.signal = count;
        const p = { ...(b.props || {}) };
        for (let i = 0; i < 6; i++) p[`slot_${i}_occupied`] = i < count ? 'true' : 'false';
        b.props = p;
      },
      `Auto-fill Bookshelf SS ${count}`,
    );
    return;
  }

  if (t === 'crafter') {
    const count = Math.min(9, ss);
    mutateSelectedContainerInventory(
      (entry) => {
        entry.locked_slots = 0;
        entry.slots = [];
        for (let i = 0; i < count; i++) {
          entry.slots.push({ slot: i, item: 'cobblestone', count: 1, max_stack: 64 });
        }
      },
      `Crafter filled ${count}/9 slots (SS ${count})`,
      null,
      `Auto-fill Crafter SS ${count}`,
    );
    return;
  }

  // Exact Mojang comparator inverse formula for S slots of stackSize-stackable items:
  // SS(n) = n === 0 ? 0 : floor(1 + (n / (S * stackSize)) * 14)
  // => min n for SS >= 2 is ceil(((SS - 1) * S * stackSize) / 14), and 1 for SS == 1!
  const ms = (stackSize === 1 || stackSize === 16) ? stackSize : 64;
  const typedItem = String($('insertItemType')?.value || '').trim().toLowerCase().replace(/^minecraft:/, '');
  const defaultByStack = ms === 1 ? 'diamond_sword' : (ms === 16 ? 'ender_pearl' : 'cobblestone');
  const fillItem = (typedItem && maxStackForItemUi(typedItem) === ms) ? typedItem : defaultByStack;
  const needed = ss <= 0 ? 0 : (ss === 1 ? 1 : Math.ceil(((ss - 1) * invSize * ms) / 14));
  mutateSelectedContainerInventory(
    (entry) => {
      entry.slots = [];
      let rem = needed;
      for (let slot = 0; slot < invSize && rem > 0; slot++) {
        const take = Math.min(ms, rem);
        entry.slots.push({ slot, item: fillItem, count: take, max_stack: ms });
        rem -= take;
      }
    },
    needed > 0
      ? `Auto-filled ${needed} × ${fillItem} (stack ${ms}) for exact SS ${ss}`
      : 'Emptied container (SS 0)',
    null,
    `Auto-fill SS ${ss}`,
  );
}

function updateInspector(pos, force = false) {
  const posChanged = !state.selectedPos || !pos || !samePos(state.selectedPos, pos);
  if (posChanged) state.selectedInvSlot = null;
  state.selectedPos = pos;
  waveform.syncPinButton();
  updateSelectionPill(pos);
  if (!isInspectorVisible()) {
    state._inspectorDirty = true;
    return;
  }
  const blk = state.blockByPos.get(posStr(pos));
  const isStorage = isStorageContainer(blk);
  const inv = isStorage ? (state.tlState?.inventories || []).find((iv) => samePos(iv.pos, pos)) : null;
  const liveRows = liveBlockRows(blk);
  const sig = JSON.stringify([pos, blk || null, inv || null, state.selectedInvSlot, liveRows]);
  if (!force && sig === state._inspectorSig) return;
  state._inspectorSig = sig;
  state._inspectorDirty = false;

  const props = blk ? Object.entries(blk).filter(([k]) => k !== 'pos' && k !== 'type') : [];
  const label = blk ? getBlockLabel(blk.props?._mc_id || blk.kind || blk.type) : 'Air';
  $('selectedBlockInfo').replaceChildren(
    h('div', { class: 'block-head' }, h('b', {}, label), h('span', {}, fmtPos(pos))),
    h('dl', { class: 'kv' }, 
      props.map(([k, v]) => kvRow(k, typeof v === 'string' ? v : JSON.stringify(v))),
      liveRows.map(([k, v]) => kvRow(k, v))),
  );
  renderBlockQuickActions(blk);

  // Containers, hoppers, furnaces, crafters and shulkers show interactive slot-level inventory editor
  $('inventoryCard').hidden = !isStorage;
  if (!isStorage) return;

  const invSize = inv?.size || containerSlotCount(blk);
  const isCrafter = blk.type === 'crafter' || (blk.type === 'container' && blk.kind === 'crafter');
  const lockedMask = isCrafter ? (inv?.locked_slots | 0) : 0;
  if (state.selectedInvSlot !== null && state.selectedInvSlot >= invSize) state.selectedInvSlot = null;

  const dense = new Array(invSize).fill(null);
  for (const s of inv?.slots || []) {
    if (s && s.slot >= 0 && s.slot < invSize) dense[s.slot] = s;
  }
  const total = inv?.total_items ?? dense.reduce((acc, s) => acc + (s ? s.count : 0), 0);
  const sigVal = isCrafter
    ? (blk.signal ?? dense.reduce((acc, s, idx) => acc + ((s || (((lockedMask >> idx) & 1) !== 0)) ? 1 : 0), 0))
    : (inv?.signal ?? blk.signal ?? '-');
  $('invMeta').textContent = `${plural(total, 'item')} · SS ${sigVal}`;

  const grid = $('invGrid');
  grid.classList.toggle('slots-1', invSize === 1);
  grid.classList.toggle('slots-5', invSize === 5);
  grid.classList.toggle('slots-6', invSize === 6);
  grid.classList.toggle('slots-3', invSize === 3);
  grid.classList.toggle('slots-9', invSize === 9);
  grid.replaceChildren(...dense.map((s, slotIdx) => {
    const isLocked = isCrafter && (((lockedMask >> slotIdx) & 1) !== 0);
    const isSel = state.selectedInvSlot === slotIdx;
    const cls = `inv-slot${s ? ' filled' : ''}${isLocked ? ' locked' : ''}${isSel ? ' selected' : ''}`;
    const title = isLocked
      ? `Slot ${slotIdx} (locked Crafter slot — click to select or unlock)`
      : s
        ? `Slot ${slotIdx}: ${s.count} x ${String(s.item).replace(/^minecraft:/, '').replace(/_/g, ' ')} (max ${s.max_stack})`
        : `Slot ${slotIdx}: Empty — click to edit`;
    return h('button', {
      type: 'button',
      class: cls,
      title,
      onclick: () => {
        state.selectedInvSlot = (state.selectedInvSlot === slotIdx) ? null : slotIdx;
        if (state.selectedInvSlot !== null && s) {
          if ($('insertItemType')) $('insertItemType').value = String(s.item).replace(/^minecraft:/, '');
          if ($('insertItemCount')) $('insertItemCount').value = String(s.count);
        }
        updateInspector(pos, true);
      },
    },
    isLocked
      ? h('span', { class: 'lock-mark' }, 'X')
      : s
        ? [
            h('img', { src: renderItemIcon(s.item), alt: s.item, draggable: 'false' }),
            s.count > 1 ? h('span', { class: 'cnt' }, s.count) : null,
          ]
        : null);
  }));

  const bar = $('invSlotBar');
  if (bar) {
    const selSlot = state.selectedInvSlot;
    if (selSlot === null) {
      bar.hidden = true;
      bar.replaceChildren();
    } else {
      const curStack = dense[selSlot];
      const isLocked = isCrafter && (((lockedMask >> selSlot) & 1) !== 0);
      const itemInputVal = () => (String($('insertItemType')?.value || 'diamond').trim().toLowerCase().replace(/^minecraft:/, '') || 'diamond');
      const countInputVal = () => Math.max(1, Math.min(64, Number($('insertItemCount')?.value || 1) | 0));
      const btns = [
        h('span', { class: 'slot-tag' }, isLocked ? `Slot ${selSlot} (locked)` : `Slot ${selSlot}`),
        h('button', {
          type: 'button',
          class: 'sm',
          title: 'Decrease stack by 1',
          disabled: !curStack || isLocked,
          onclick: guard(() => mutateSelectedContainerInventory((entry) => {
            const idx = entry.slots.findIndex((x) => x.slot === selSlot);
            if (idx >= 0) {
              entry.slots[idx].count -= 1;
              if (entry.slots[idx].count <= 0) entry.slots.splice(idx, 1);
            }
          })),
        }, '-1'),
        h('button', {
          type: 'button',
          class: 'sm',
          title: 'Increase stack by 1',
          disabled: isLocked,
          onclick: guard(() => mutateSelectedContainerInventory((entry) => {
            const idx = entry.slots.findIndex((x) => x.slot === selSlot);
            if (idx >= 0) {
              const ms = entry.slots[idx].max_stack || maxStackForItemUi(entry.slots[idx].item);
              entry.slots[idx].count = Math.min(ms, entry.slots[idx].count + 1);
            } else {
              const item = itemInputVal();
              entry.slots.push({ slot: selSlot, item, count: 1, max_stack: maxStackForItemUi(item) });
            }
          })),
        }, '+1'),
        h('button', {
          type: 'button',
          class: 'sm',
          title: 'Set selected slot to item & count below',
          disabled: isLocked,
          onclick: guard(() => {
            const item = itemInputVal();
            const ms = maxStackForItemUi(item);
            const cnt = Math.min(ms, countInputVal());
            mutateSelectedContainerInventory((entry) => {
              entry.slots = entry.slots.filter((x) => x.slot !== selSlot);
              entry.slots.push({ slot: selSlot, item, count: cnt, max_stack: ms });
            }, `Set slot ${selSlot} to ${cnt}x ${item}`);
          }),
        }, 'Set'),
        h('button', {
          type: 'button',
          class: 'sm',
          title: 'Clear slot',
          disabled: !curStack,
          onclick: guard(() => mutateSelectedContainerInventory((entry) => {
            entry.slots = entry.slots.filter((x) => x.slot !== selSlot);
          }, `Cleared slot ${selSlot}`)),
        }, 'Clear'),
      ];
      if (isCrafter) {
        btns.push(h('button', {
          type: 'button',
          class: 'sm',
          title: 'Toggle disabled Crafter slot',
          onclick: guard(() => mutateSelectedContainerInventory((entry) => {
            const bit = 1 << selSlot;
            const nowLocked = (entry.locked_slots & bit) === 0;
            entry.locked_slots = nowLocked ? (entry.locked_slots | bit) : (entry.locked_slots & ~bit);
            if (nowLocked) entry.slots = entry.slots.filter((x) => x.slot !== selSlot);
          }, isLocked ? `Unlocked Crafter slot ${selSlot}` : `Locked Crafter slot ${selSlot}`)),
        }, isLocked ? 'Unlock' : 'Lock'));
      }
      bar.hidden = false;
      bar.replaceChildren(...btns);
    }
  }
}

/**
 * Wave 20 and 21 state pills as [text, class, title]. The list signature uses them too, so a pill can
 * never go stale. Long countdowns are shown in minutes to keep the list from redrawing every tick.
 */
function entityStatePills(e, mobName) {
  const out = [];
  const num = (k) => Number(e[k] || 0);
  const add = (cond, text, cls, title) => { if (cond) out.push([text, cls, title || '']); };
  add(num('shield_raised_ticks') >= 5, 'SHIELD UP', 'armor', 'Shield raised, blocking attacks from the front');
  add(num('shield_disabled_ticks') > 0, `SHIELD OFF ${num('shield_disabled_ticks')}`, 'eff-neg', 'Shield disabled by an axe');
  add(e.tamed || e.parrot_tamed, 'TAMED', 'eff-pos');
  add(e.saddled, 'SADDLE', 'armor');
  add(e.horse_armor, 'BARDING', 'armor', String(e.horse_armor || '').replace(/_/g, ' '));
  add(num('temper') > 0 && !e.tamed, `TEMPER ${num('temper')}`, 'eff', 'The higher, the likelier a ride tames it');
  add(isLlama(mobName), `STRENGTH ${num('llama_strength') || 3}`, 'armor', 'Each point is worth 3 chest slots');
  add(e.llama_carpet, 'CARPET', 'armor', String(e.llama_carpet || '').replace(/_/g, ' '));
  add(e.leash_knot, 'TIED UP', 'pose', `Lead tied to the fence at ${e.leash_knot}`);
  add((e.leash_holder ?? null) !== null, `LEAD #${e.leash_holder}`, 'pose', 'Who holds the lead');
  add((e.caravan_head ?? null) !== null, `FOLLOWS #${e.caravan_head}`, 'pose', 'Walks behind this llama in a caravan');
  add((e.spit_target ?? null) !== null, `SPITS AT #${e.spit_target}`, 'anger');
  add(mobName === 'bat', e.bat_flying ? 'FLYING' : 'ROOSTING', 'pose');
  add(e.has_egg, num('lay_egg_ticks') > 0 ? 'DIGGING' : 'HAS EGG', 'love', 'Walks to sand on its home beach to lay');
  add(e.frog_pregnant, 'PREGNANT', 'love', 'Looks for water to lay frogspawn on');
  add(e.has_chest, `CHEST ${e.mob_inventory?.slots?.length || 0}/${isLlama(mobName) ? 3 * (num('llama_strength') || 3) : 15}`, 'armor', 'Chest slots in use');
  add(e.camel_sitting, 'SITTING', 'pose');
  add(e.owner_offline, 'OWNER AWAY', 'pose', 'Sits and does not breed until its owner is back');
  add(e.pet_sitting && !e.owner_offline, 'SITTING', 'pose', 'Told to sit');
  add(num('camel_dash_cooldown') > 0, `DASH ${num('camel_dash_cooldown')}`, 'pose', 'Ticks until the camel can dash again');
  for (const k of ['passenger', 'passenger2']) add(e[k] !== undefined && e[k] !== null, `RIDER #${e[k]}`, 'pose');
  add(mobName === 'tadpole' || e.tadpole_age !== undefined, `GROWN ${Math.floor(num('tadpole_age') / 240)}%`, 'eff', 'Turns into a frog at 100%');
  add(num('drink_timer') > 0, `DRINKING ${String(e.drinking_item || 'potion').replace('_bucket', '').toUpperCase()}`, 'eff');
  add(num('in_love_ticks') > 0, 'IN LOVE', 'love', 'Looks for a partner in love nearby for 30 seconds');
  add(num('breed_cooldown') > 0, `BREEDS IN ${Math.ceil(num('breed_cooldown') / 1200)}m`, 'pose', 'Minutes until this animal can breed again');
  add(Array.isArray(e.trader_offers), `OFFERS ${(e.trader_offers || []).filter((o) => !o.sold_out).length}/${(e.trader_offers || []).length}`, 'eff-pos', 'Offers still open');
  add(num('trader_despawn_ticks') > 0, `LEAVES ${Math.ceil(num('trader_despawn_ticks') / 1200)}m`, 'hp-warn', 'Minutes until the trader despawns');
  add(e.vindicator_johnny, 'JOHNNY', 'anger', 'Attacks every mob except other illagers');
  add(num('door_break_ticks') > 0, `DOOR ${Math.floor(num('door_break_ticks') / 2.4)}%`, 'crack', 'Breaking down a wooden door');
  add(e.allay_dancing || e.parrot_dancing, 'DANCING', 'eff-pos');
  add(num('allay_duplication_cooldown') > 0, `DUPE ${Math.ceil(num('allay_duplication_cooldown') / 1200)}m`, 'pose', 'Minutes until this Allay can duplicate again');
  add(e.parrot_mimic_kind, `MIMIC ${String(e.parrot_mimic_kind || '').toUpperCase()}`, 'eff');
  add(num('play_dead_ticks') > 0, 'PLAYING DEAD', 'eff');
  add(num('axolotl_dry_ticks') > 0, `DRY ${Math.floor(num('axolotl_dry_ticks') / 60)}%`, 'eff-neg', 'Takes damage at 100%');
  add(num('trident_loyalty') > 0, `LOYALTY ${num('trident_loyalty')}`, 'eff');
  add(num('trident_impaling') > 0, `IMPALING ${num('trident_impaling')}`, 'eff');
  add(e.trident_channeling, 'CHANNELING', 'glow');
  add(e.trident_returning, 'RETURNING', 'pose');
  add(e.arrow_is_spectral, 'SPECTRAL', 'glow');
  add(num('arrow_piercing') > 0, `PIERCING ${num('arrow_piercing')}`, 'eff');
  add(num('fishing_lure') > 0, `LURE ${num('fishing_lure')}`, 'eff');
  add(num('fishing_luck') > 0, `LUCK ${num('fishing_luck')}`, 'eff-pos');
  add(e.fishing_open_water, 'OPEN WATER', 'air', 'Treasure is possible here');
  add(num('fishing_bite_ticks') > 0, 'BITE', 'hp-warn', 'Reel in now');
  return out;
}

const HORSE_ARMORS = ['leather_horse_armor', 'iron_horse_armor', 'golden_horse_armor', 'diamond_horse_armor'];
const LLAMA_COATS = ['creamy', 'white', 'brown', 'gray'];
const isLlama = (mob) => mob === 'llama' || mob === 'trader_llama';
const MOUNT_MOBS = new Set(['horse', 'donkey', 'mule', 'camel', 'llama', 'trader_llama']);
const NAME_PRESETS = { vindicator: 'Johnny', sheep: 'jeb_', rabbit: 'Toast' };

/** Degrees as the engine wants them: 0 is south (+Z), -90 is east (+X). */
function getLookYawDeg() {
  return { south: 0, west: 90, north: 180, east: -90 }[state.renderer?.getHorizontalLookFacing() || 'east'];
}

function mobVariantText(e, mobName) {
  const pick = (list, v) => (v === undefined || v === null ? '' : String(list[v] ?? '').replace(/_/g, ' '));
  if (mobName === 'horse' && e.horse_variant !== undefined) {
    const marks = (e.horse_variant >> 8) & 0xff;
    return pick(HORSE_COATS, e.horse_variant & 0xff) + (marks ? `, ${pick(HORSE_MARKINGS, marks)} markings` : '');
  }
  if (isLlama(mobName)) return pick(LLAMA_COATS, e.llama_variant || 0);
  if (mobName === 'frog') return pick(FROG_VARIANTS, e.frog_variant) || String(e.variant || '');
  if (mobName === 'axolotl' && e.axolotl_variant !== undefined) return pick(['lucy', 'wild', 'gold', 'cyan', 'blue'], e.axolotl_variant);
  if (mobName === 'parrot' && e.parrot_variant !== undefined) return pick(['red_blue', 'blue', 'green', 'yellow_blue', 'gray'], e.parrot_variant);
  if (mobName === 'rabbit' && e.rabbit_variant !== undefined) {
    return pick({ 0: 'brown', 1: 'white', 2: 'black', 3: 'white_splotched', 4: 'gold', 5: 'salt', 99: 'evil' }, e.rabbit_variant);
  }
  return e.variant ? String(e.variant) : '';
}

function mountActionRpc(e, action, extra = {}) {
  const label = `${String(e.mob).replace(/_/g, ' ')} #${e.id}`;
  const res = callTimelineTriggerRpc('timeline_mount_action', { entity_id: e.id, action, ...extra }, '');
  if (action === 'try_tame' && res?.ok === false) {
    toast(`${label}: ${res.reason || 'not now'}. Temper ${res.temper || 0}; each try and most foods raise it.`, 3200);
    return res;
  }
  if (!res || res.ok === false) return res;
  const msg = {
    try_tame: () => `${label} let you ride: it is tame now`,
    equip_carpet: () => `${label} wears a ${String(res.llama_carpet || extra.armor).replace(/_/g, ' ')}`,
    tame: () => (res.tamed ? `Tamed ${label}` : `${label} is not tamed yet`),
    saddle: () => `Saddled ${label}`,
    equip_chest: () => `Put a chest on ${label} (${res.chest_slots || 15} slots)`,
    equip_armor: () => `${label} wears ${String(res.horse_armor || extra.armor).replace(/_/g, ' ')}`,
    jump: () => `${label} jumped at ${Number(res.jumped_vy || 0).toFixed(2)} blocks/tick`,
    dash: () => `${label} dashed, ready again in ${res.dash_cooldown || 55} GT`,
    toggle_sit: () => `${label} ${res.camel_sitting ? 'sat down' : 'stood up'}`,
    mount: () => `Riding ${label}: ${[res.passenger, res.passenger2].filter((x) => x !== null && x !== undefined).map((x) => `#${x}`).join(', ')}`,
    dismount: () => `Dismounted ${label}`,
  }[action];
  toast(msg ? msg() : `${label}: ${action}`);
  return res;
}

function buildMountBar(e, entities) {
  const mob = String(e.mob).toLowerCase();
  const ui = state.mountUi;
  const btn = (text, title, onclick, disabled = false) => h('button', { type: 'button', class: 'sm', title, disabled, onclick: guard(onclick) }, text);
  const row = [];
  const llama = isLlama(mob);
  if (mob !== 'camel') {
    row.push(btn('Tame', 'Tame this animal', () => mountActionRpc(e, 'tame'), !!e.tamed));
    row.push(btn('Try Ride', 'Get on once without taming it first: it throws you off until its temper is high enough', () => mountActionRpc(e, 'try_tame'), !!e.tamed));
  }
  if (!llama) row.push(btn('Saddle', 'Put a saddle on', () => mountActionRpc(e, 'saddle'), !!e.saddled));
  if (mob === 'donkey' || mob === 'mule' || llama) row.push(btn('Chest', `Add a ${llama ? 3 * (e.llama_strength || 3) : 15}-slot chest`, () => mountActionRpc(e, 'equip_chest'), !!e.has_chest));
  if (mob === 'horse') {
    const sel = h('select', {
      class: 'sm', 'aria-label': 'Horse armor',
      onchange: (ev) => { ui.armor = ev.target.value; ev.target.blur(); },
    }, ...HORSE_ARMORS.map((a) => h('option', { value: a }, a.replace('_horse_armor', ''))));
    sel.value = ui.armor;
    row.push(h('span', { class: 'mount-group' }, sel, btn('Armor', 'Equip the chosen horse armor', () => mountActionRpc(e, 'equip_armor', { armor: ui.armor }))));
  }
  if (llama) {
    const sel = h('select', {
      class: 'sm', 'aria-label': 'Carpet color',
      onchange: (ev) => { ui.carpet = ev.target.value; ev.target.blur(); },
    }, ...DYE_ORDER.map((c) => h('option', { value: `${c}_carpet` }, c.replace(/_/g, ' '))));
    sel.value = ui.carpet || 'red_carpet';
    row.push(h('span', { class: 'mount-group' }, sel, btn('Carpet', 'Dress the llama in this carpet', () => mountActionRpc(e, 'equip_carpet', { armor: sel.value }))));
  }
  if (mob === 'camel') row.push(btn(e.camel_sitting ? 'Stand' : 'Sit', 'Toggle the sitting pose', () => mountActionRpc(e, 'toggle_sit')));

  const out = h('output', { class: 'mono' }, `${ui.power}%`);
  const move = mob === 'camel' ? 'dash' : 'jump';
  const launch = h('span', { class: 'mount-group' },
    h('input', {
      type: 'range', min: 0, max: 100, step: 5, value: ui.power, 'aria-label': `${move} power`, title: 'Charge of the jump bar',
      oninput: (ev) => { ui.power = Number(ev.target.value); out.textContent = `${ui.power}%`; },
      onchange: (ev) => ev.target.blur(),
    }),
    out,
    btn(move === 'dash' ? 'Dash' : 'Jump', `${move === 'dash' ? 'Dash' : 'Jump'} in the camera direction at this power`,
      () => mountActionRpc(e, move, { power: ui.power / 100, yaw_deg: getLookYawDeg() }),
      move === 'dash' && Number(e.camel_dash_cooldown || 0) > 0));
  if (!llama) row.push(launch);

  const taken = new Set((entities || []).flatMap((x) => [x.passenger, x.passenger2]));
  const dist = (x) => Math.hypot(...[0, 1, 2].map((i) => (x.pos?.[i] || 0) - (e.pos?.[i] || 0)));
  const riders = (entities || [])
    .filter((x) => x.id !== e.id && x.type === 'mob' && !taken.has(x.id) && !MOUNT_MOBS.has(x.mob))
    .sort((a, b) => dist(a) - dist(b)).slice(0, 12);
  const riderSel = h('select', {
    class: 'sm', 'aria-label': 'Rider', title: 'Who gets on',
    onchange: (ev) => { ui.rider = ev.target.value; ev.target.blur(); },
  }, riders.length ? null : h('option', { value: '' }, 'No rider nearby'), ...riders.map((x) => h('option', { value: String(x.id) }, `#${x.id} ${String(x.mob).replace(/_/g, ' ')}`)));
  riderSel.value = riders.some((x) => String(x.id) === ui.rider) ? ui.rider : String(riders[0]?.id ?? '');
  const hasRider = (e.passenger ?? e.passenger2 ?? null) !== null;
  row.push(h('span', { class: 'mount-group' }, riderSel,
    btn('Mount', riders.length ? 'Seat the chosen mob (the nearest one by default)' : 'Spawn another mob first',
      () => mountActionRpc(e, 'mount', { passenger_id: Number(riderSel.value) }), !riders.length),
    btn('Dismount', 'Everyone off', () => mountActionRpc(e, 'dismount'), !hasRider)));
  return h('div', { class: 'entity-quick-bar mount-bar', role: 'group', 'aria-label': `Riding controls for ${mob} #${e.id}` }, ...row);
}

/** Make a tamed wolf, cat or parrot sit or stand, or send its owner away and back. */
function petActionRpc(e, action, label) {
  const res = callTimelineTriggerRpc('timeline_pet_action', { entity_id: e.id, action }, '');
  const done = { sit: 'sits down', stand: 'gets up', owner_leaves: 'sits: its owner left', owner_returns: 'has its owner back' }[action];
  if (res) toast(`${label} #${e.id} ${res.ok ? done : `ignores that: ${res.reason}`}`);
  return res;
}

/** Where the player stands: as the build says, else on the selected block, else in the middle of the build. */
function playerSpot() {
  const set = state.circuit?.environment?.player_pos;
  if (set) return set.map(Number);
  if (state.selectedPos) return [state.selectedPos[0] + 0.5, state.selectedPos[1] + 1, state.selectedPos[2] + 0.5];
  const lo = [Infinity, Infinity, Infinity];
  const hi = [-Infinity, -Infinity, -Infinity];
  for (const { pos } of getBlocksArray()) {
    for (let i = 0; i < 3; i++) {
      lo[i] = Math.min(lo[i], pos[i]);
      hi[i] = Math.max(hi[i], pos[i] + 1);
    }
  }
  return Number.isFinite(lo[0]) ? [(lo[0] + hi[0]) / 2, hi[1], (lo[2] + hi[2]) / 2] : [0.5, 1, 0.5];
}

/** A trader with two llamas arrives near the player. */
function spawnTraderRpc() {
  const res = callTimelineTriggerRpc('timeline_spawn_trader', { pos: playerSpot() }, '');
  if (res) toast(res.ok ? `Trader #${res.trader_id} arrived with ${plural(res.llama_ids.length, 'llama')}` : `No trader came: ${res.reason}`);
  return res;
}

/** Ties a mob to the selected fence, or hands its lead to the nearest mob. Takes the lead off when it has one. */
function leashMobRpc(e, label) {
  const on = (e.leash_holder ?? null) !== null || !!e.leash_knot;
  const params = { entity_id: e.id };
  let to = '';
  if (!on) {
    const sel = state.selectedPos && state.blockByPos.get(posStr(state.selectedPos));
    if (sel && /(^|_)fence$/.test(getEffectiveBlockId(sel))) {
      params.fence_pos = [...sel.pos];
      to = `the fence at ${fmtPos(sel.pos)}`;
    } else {
      const dist = (x) => Math.hypot(...[0, 1, 2].map((i) => (x.pos?.[i] || 0) - (e.pos?.[i] || 0)));
      const holder = (state.tlState?.entities || []).filter((x) => x.id !== e.id && x.type === 'mob').sort((a, b) => dist(a) - dist(b))[0];
      if (!holder) return toast('Select a fence, or spawn another mob to hold the lead.');
      params.holder_id = holder.id;
      to = `${String(holder.mob).replace(/_/g, ' ')} #${holder.id}`;
    }
  }
  const res = callTimelineTriggerRpc('timeline_leash_mob', params, '');
  if (res?.ok === false) toast(`${label} #${e.id}: ${res.reason || 'takes no lead'}`);
  else if (res) toast(on ? `Took the lead off ${label} #${e.id}` : `${label} #${e.id} is on a lead held by ${to}`);
  return res;
}

function nameMobRpc(e, name) {
  const res = callTimelineTriggerRpc('timeline_name_mob', { entity_id: e.id, name }, '');
  if (!res || res.ok === false) return;
  const effect = {
    johnny: 'attacks everything in sight', jeb_: 'rainbow wool', toast: 'Toast skin', dinnerbone: 'upside down',
  }[res.easter_egg];
  toast(`Named #${e.id} ${res.custom_name ?? name}${effect ? `: ${effect}` : ''}`);
}

function buildNameBar(e, mobName) {
  const edit = state.nameEdit;
  const close = () => { state.nameEdit = null; renderEntitiesList(state.tlState?.entities || [], true); };
  const apply = guard(() => {
    const name = state.nameEdit?.text.trim();
    if (!name) return toast('Type a name first.');
    state.nameEdit = null;
    nameMobRpc(e, name);
    renderEntitiesList(state.tlState?.entities || [], true);
  });
  const input = h('input', {
    type: 'text', class: 'grow', maxlength: 50, value: edit.text, placeholder: 'Name', 'aria-label': `Name for ${mobName} #${e.id}`,
    autocomplete: 'off', spellcheck: 'false',
    oninput: (ev) => { edit.text = ev.target.value; },
    onkeydown: (ev) => {
      if (ev.key === 'Enter') { ev.preventDefault(); apply(); }
      else if (ev.key === 'Escape') { ev.preventDefault(); ev.stopPropagation(); close(); }
    },
  });
  const presets = [NAME_PRESETS[mobName], 'Dinnerbone'].filter(Boolean);
  return h('div', { class: 'entity-quick-bar name-bar' }, input,
    ...presets.map((n) => h('button', { type: 'button', class: 'sm', title: `Use the name ${n}`, onclick: () => { edit.text = n; input.value = n; input.focus(); } }, n)),
    h('button', { type: 'button', class: 'sm primary', onclick: apply }, 'Apply'),
    h('button', { type: 'button', class: 'sm', onclick: close }, 'Cancel'));
}

function feedMobRpc(e, item, label) {
  const res = callTimelineTriggerRpc('timeline_feed_mob', { entity_id: e.id, item, food: item }, '');
  if (!res || res.ok === false) return;
  const food = item.replace(/_/g, ' ');
  const msg = {
    noop: `${label} #${e.id} does not want ${food} right now`,
    in_love: `${label} #${e.id} is in love. ${String(e.mob) === 'mule' ? 'Mules never breed.' : `Feed a second one nearby to get ${{ turtle: 'eggs', frog: 'frogspawn', sniffer: 'an egg' }[e.mob] || 'a baby'}.`}`,
    tamed: `${label} #${e.id} ${e.mob === 'ocelot' ? 'trusts you' : 'is tame'} now`,
  }[res.action];
  toast(msg || `Fed ${food} to ${label} #${e.id}`);
}

const itemText = (it) => `${it.count} ${String(it.item).replace(/^minecraft:/, '').replace(/_/g, ' ')}${it.enchant_level ? ` (level ${it.enchant_level} enchant)` : ''}`;

function traderTradeRpc(e, offer) {
  const res = callTimelineTriggerRpc('timeline_trader_trade', { entity_id: e.id, offer, times: 1 }, '');
  if (res?.ok) toast(`Paid ${itemText({ ...res.offer.buy, count: res.paid })} for ${itemText({ ...res.offer.sell, count: res.received })}, ${res.xp_dropped} XP dropped`);
}

/** A wandering trader's offers, one row each. They are rolled the first time someone asks. */
function buildTraderPanel(e) {
  const panel = (...kids) => h('div', { class: 'entity-quick-bar trader-panel', role: 'group', 'aria-label': `Offers of trader #${e.id}` }, ...kids);
  if (!Array.isArray(e.trader_offers)) {
    return panel(h('button', {
      type: 'button', class: 'sm', title: 'Open the trading screen. The offers stay the same from then on.',
      onclick: guard(() => callTimelineTriggerRpc('timeline_trader_offers', { entity_id: e.id }, '')),
    }, 'Show offers'));
  }
  return panel(...e.trader_offers.map((o, i) => h('div', { class: 'trader-offer' },
    h('span', {}, `${itemText(o.buy)} \u2192 ${itemText(o.sell)}`),
    h('span', { class: 'mono', title: 'Trades left. Wandering traders never restock.' }, `${o.max_uses - o.uses} left`),
    h('button', {
      type: 'button', class: 'sm', disabled: !!o.sold_out, 'aria-label': `Trade ${itemText(o.buy)} for ${itemText(o.sell)}`,
      onclick: guard(() => traderTradeRpc(e, i)),
    }, o.sold_out ? 'Sold out' : 'Trade'))));
}

const isBobber = (e) => e?.type === 'fishing_bobber' || e?.projectile === 'fishing_bobber';

function reelBobberRpc(entityId) {
  const res = callTimelineTriggerRpc('timeline_reel_fishing_bobber', { entity_id: entityId }, '');
  if (!res || res.ok === false) return res;
  const itemOf = (it) => String(it?.item || it || '').replace(/^minecraft:/, '').replace(/_/g, ' ');
  const wear = res.durability_cost ? `, rod -${res.durability_cost}` : '';
  let msg;
  if (res.caught_category) msg = `Caught ${itemOf(res.caught_item)} (${res.caught_category}), ${res.xp_awarded || 0} XP${wear}`;
  else if (res.hooked_entity) msg = `Pulled in #${res.hooked_entity}${wear}`;
  else if (res.biting === undefined) msg = `Reeled in bobber #${entityId}. Catches need a newer engine build.`;
  else msg = `Nothing caught${wear}. Reel in while BITE shows.${res.in_open_water ? '' : ' Not open water, so no treasure here.'}`;
  if ($('fishResult')) { $('fishResult').hidden = false; $('fishResult').textContent = msg; }
  toast(msg, 3200);
  return res;
}

function renderEntitiesList(entities, force = false) {
  const card = $('entitiesCard');
  const list = $('entitiesList');
  if (!card || !list) return;
  if (!isInspectorVisible()) {
    state._entitiesDirty = true;
    return;
  }
  const len = entities ? entities.length : 0;
  if (!len) {
    if (!force && state._entitiesSig === 'empty') return;
    state._entitiesSig = 'empty';
    state._entitiesDirty = false;
    card.hidden = true;
    list.replaceChildren();
    return;
  }
  // Do not rebuild a select or field under the user's hands while the timeline runs.
  const held = document.activeElement;
  if (!force && held && list.contains(held) && /^(SELECT|INPUT)$/.test(held.tagName)) {
    state._entitiesDirty = true;
    return;
  }
  const slice = entities.slice(0, 24);
  const sig = `${len}|${slice.map((e) => {
    const p = e.pos || [0, 0, 0];
    const effSig = [
      e.levitation_ticks || 0, e.dolphins_grace_ticks || 0, e.fire_resistance_ticks || 0,
      e.water_breathing_ticks || 0, e.poison_ticks || 0, e.weakness_ticks || 0,
      e.slowness_ticks || 0, e.regeneration_ticks || 0, e.absorption_ticks || 0,
      e.strength_ticks || 0, e.resistance_ticks || 0, e.oozing_ticks || 0,
      e.infested_ticks || 0, e.weaving_ticks || 0, e.wind_charged_ticks || 0,
      e.air_lost || 0, e.shulker_peek ?? '', e.enderman_held_block || '',
      e.zombified_piglin_anger || 0, e.strider_shivering ? 1 : 0, e.sniffer_dig_ticks || 0,
      e.blaze_charge_ticks || 0, e.underwater_tnt ? 1 : 0, e.creeper_swell || 0,
      e.puffer_state ?? '', e.offhand_item || '', e.goat_left_horn === false ? 0 : 1,
      e.goat_right_horn === false ? 0 : 1, e.ravager_stun_ticks || 0, e.ravager_roar_ticks || 0,
      e.chestplate || '', e.leggings || '',
      Array.isArray(e.active_effects) ? e.active_effects.length : 0,
      e.invisibility_ticks ? 1 : 0, e.custom_name || '', e.horse_variant ?? '', e.frog_variant ?? '', e.sheep_color ?? '',
      e.axolotl_variant ?? '', e.parrot_variant ?? '', e.rabbit_variant ?? '', e.baby ? 1 : 0,
      e.horse_armor || '', e.horse_jump_strength ?? '', e.horse_speed ?? '',
      entityStatePills(e, e.mob).map((b) => b[0]).join('|'),
      (e.trader_offers || []).map((o) => o.uses).join('|'),
    ].join(',');
    return `${e.id}:${e.type}:${e.mob || ''}:${e.profession || e.villager_profession || ''}:${e.variant || ''}:${e.oxidation ?? e.copper_oxidation ?? ''}:${e.charged ? 1 : 0}:${e.held_item || e.allay_held_item || ''}:${e.helmet || ''}:${e.boots || ''}:${e.item || ''}:${e.count || 0}:${Math.round(p[0] * 10)},${Math.round(p[1] * 10)},${Math.round(p[2] * 10)}:${Math.round(e.health ?? 0)}/${Math.round(e.max_health ?? 0)}:${e.sheared ? 1 : 0}:${e.on_fire > 0 ? 1 : 0}:${(e.glowing || e.glowing_ticks > 0) ? 1 : 0}:${e.cure_ticks || 0}:${e.warden_anger || 0}:${e.crackiness || ''}:${(e.fire_immune || e.immune) ? 1 : 0}:${e.stuck ? 1 : 0}:${e.inventory?.total_items ?? ''}:${effSig}`;
  }).join(';')}`;
  if (!force && sig === state._entitiesSig) return;
  state._entitiesSig = sig;
  state._entitiesDirty = false;

  const ENTITY_EFFECT_PILLS = [
    ['levitation', 'levitation_ticks', 'LEV', 'eff'],
    ['dolphins_grace', 'dolphins_grace_ticks', 'DGR', 'eff'],
    ['fire_resistance', 'fire_resistance_ticks', 'FRES', 'eff-pos'],
    ['water_breathing', 'water_breathing_ticks', 'WBR', 'eff'],
    ['poison', 'poison_ticks', 'POIS', 'eff-neg'],
    ['weakness', 'weakness_ticks', 'WEAK', 'eff-neg'],
    ['slowness', 'slowness_ticks', 'SLOW', 'eff-neg'],
    ['regeneration', 'regeneration_ticks', 'REGEN', 'eff-pos'],
    ['absorption', 'absorption_ticks', 'ABS', 'eff-pos'],
    ['strength', 'strength_ticks', 'STR', 'eff-pos'],
    ['resistance', 'resistance_ticks', 'RES', 'eff-pos'],
    ['oozing', 'oozing_ticks', 'OOZE', 'eff-neg'],
    ['infested', 'infested_ticks', 'INFEST', 'eff-neg'],
    ['weaving', 'weaving_ticks', 'WEAVE', 'eff-neg'],
    ['wind_charged', 'wind_charged_ticks', 'WIND', 'eff'],
    ['invisibility', 'invisibility_ticks', 'INVIS', 'eff'],
  ];
  const TOTEM_MOBS = new Set([
    'villager', 'evoker', 'vindicator', 'pillager', 'zombie', 'skeleton', 'wither_skeleton',
    'piglin', 'piglin_brute', 'zombified_piglin', 'witch',
  ]);

  const HELMET_MOBS = new Set([
    'zombie', 'skeleton', 'wither_skeleton', 'stray', 'bogged', 'drowned', 'husk',
    'zombie_villager', 'piglin', 'piglin_brute', 'zombified_piglin', 'pillager',
    'vindicator', 'evoker',
  ]);
  const removeEntityById = (entId, entLabel) => {
    if (state.timelineId !== null && state.engine) {
      try {
        const res = state.engine.call('timeline_remove_entity', { timeline_id: state.timelineId, entity_id: entId });
        const nextState = res?.state || (res && Array.isArray(res.blocks) ? res : null);
        if (nextState) {
          state.tlState = nextState;
          rebuildBlockIndex(state.tlState.blocks);
          renderTimelineState(false);
          renderEntitiesList(state.tlState.entities || [], true);
          toast(`Removed ${entLabel} #${entId}`);
          return;
        }
      } catch {}
    }
    const live = getCurrentLiveCircuit();
    if (!live) return;
    const nextEntities = (state.tlState?.entities || live.entities || []).filter((x) => x.id !== entId);
    openCircuit({ ...live, entities: structuredClone(nextEntities) }, { resetCamera: false, preserveLightOverlay: state.lightOverlayActive });
    toast(`Removed ${entLabel} #${entId}`);
  };

  card.hidden = false;
  $('entitiesCount').textContent = String(len);
  list.replaceChildren(...slice.map((e) => {
    const ePos = e.pos || [0, 0, 0];
    const posTxt = ePos.map((v) => v.toFixed(1)).join(', ');
    let label = e.type || 'entity';
    let meta = `(${posTxt})`;
    const entKind = String(e.type || e.kind || '').toLowerCase();
    const mobName = entKind === 'mob' ? String(e.mob || 'mob').toLowerCase() : '';
    const badges = [];
    if (entKind === 'mob') {
      label = mobName.replace(/_/g, ' ');
      if (e.custom_name) label = `${e.custom_name} (${label})`;
      const hpCur = Math.max(0, Math.round(e.health ?? 0));
      const hpMax = Math.max(1, Math.round(e.max_health ?? 20));
      const hpRatio = hpCur / hpMax;
      const hpCls = hpRatio < 0.35 ? 'hp-low' : (hpRatio < 0.7 ? 'hp-warn' : 'hp');
      badges.push(h('span', { class: `ent-badge ${hpCls}` }, `HP ${hpCur}/${hpMax}`));
      if (e.on_fire > 0) badges.push(h('span', { class: 'ent-badge fire' }, 'FIRE'));
      if (e.glowing || e.glowing_ticks > 0) badges.push(h('span', { class: 'ent-badge glow' }, 'GLOW'));
      if (e.cure_ticks > 0) badges.push(h('span', { class: 'ent-badge cure' }, `CURE ${e.cure_ticks}`));
      if (e.warden_anger > 0) badges.push(h('span', { class: 'ent-badge anger' }, `ANGER ${e.warden_anger}`));
      if (e.zombified_piglin_anger > 0) badges.push(h('span', { class: 'ent-badge anger' }, `ANGER ${e.zombified_piglin_anger}`));
      if (e.armadillo_rolled) badges.push(h('span', { class: 'ent-badge crack' }, 'ROLLED'));
      if (Number(e.frost_walker_level || 0) > 0) badges.push(h('span', { class: 'ent-badge cure' }, `FW ${e.frost_walker_level}`));
      if (Number(e.gold_armor_pieces || 0) > 0) badges.push(h('span', { class: 'ent-badge hp-warn' }, `GOLD ${e.gold_armor_pieces}`));
      if (e.helmet) badges.push(h('span', { class: 'ent-badge armor', title: `Helmet: ${e.helmet}` }, 'HELM'));
      if (e.chestplate) badges.push(h('span', { class: 'ent-badge armor', title: `Chestplate: ${e.chestplate}` }, 'CHEST'));
      if (e.leggings) badges.push(h('span', { class: 'ent-badge armor', title: `Leggings: ${e.leggings}` }, 'LEGS'));
      if (e.boots) badges.push(h('span', { class: 'ent-badge armor', title: `Boots: ${e.boots}` }, 'BOOTS'));
      // Active potion effects (flat *_ticks and active_effects list)
      const activeEffMap = new Map();
      if (Array.isArray(e.active_effects)) {
        for (let ei = 0; ei < e.active_effects.length; ei++) {
          const ae = e.active_effects[ei];
          const k = String(ae?.effect || ae?.id || ae?.name || '').toLowerCase().replace(/^minecraft:/, '');
          const dur = Number(ae?.duration ?? ae?.ticks ?? 1);
          if (k && dur > 0) activeEffMap.set(k, dur);
        }
      }
      for (let ei = 0; ei < ENTITY_EFFECT_PILLS.length; ei++) {
        const [effName, tickField, pillLbl, pillCls] = ENTITY_EFFECT_PILLS[ei];
        const ticks = Math.max(Number(e[tickField] || 0), Number(activeEffMap.get(effName) || 0));
        if (ticks > 0) {
          badges.push(h('span', { class: `ent-badge ${pillCls}`, title: `${effName.replace(/_/g, ' ')}: ${ticks}t` }, pillLbl));
        }
      }
      // Wave 18 & 19 Mob State / Pose Pills
      if (Number(e.air_lost || 0) > 0) badges.push(h('span', { class: 'ent-badge air', title: `Air lost: ${e.air_lost}` }, `AIR -${e.air_lost}`));
      if (e.shulker_peek !== undefined && e.shulker_peek !== null && (mobName === 'shulker' || Number(e.shulker_peek) > 0)) {
        badges.push(h('span', { class: 'ent-badge pose' }, `PEEK ${e.shulker_peek | 0}`));
      }
      if (e.enderman_held_block) {
        const holdShort = String(e.enderman_held_block).replace(/^minecraft:/, '').toUpperCase().slice(0, 10);
        badges.push(h('span', { class: 'ent-badge pose', title: `Holding ${e.enderman_held_block}` }, `HOLD ${holdShort}`));
      }
      if (e.strider_shivering) badges.push(h('span', { class: 'ent-badge eff' }, 'SHIVER'));
      if (Number(e.sniffer_dig_ticks || 0) > 0) badges.push(h('span', { class: 'ent-badge pose' }, `DIG ${e.sniffer_dig_ticks}`));
      if (Number(e.blaze_charge_ticks || 0) > 0) badges.push(h('span', { class: 'ent-badge fire' }, 'BLAZE CHG'));
      if (Number(e.creeper_swell || 0) > 0) badges.push(h('span', { class: 'ent-badge fire' }, `SWELL ${e.creeper_swell}`));
      if (mobName === 'pufferfish') {
        const ps = Math.max(0, Math.min(2, Number(e.puffer_state ?? 0) | 0));
        badges.push(h('span', { class: ps > 0 ? 'ent-badge pose' : 'ent-badge eff' }, `PUFF ${ps}`));
      }
      if (String(e.offhand_item || '').toLowerCase().includes('totem')) {
        badges.push(h('span', { class: 'ent-badge eff-pos' }, 'TOTEM'));
      }
      if (mobName === 'goat') {
        const hl = e.goat_left_horn !== false ? 'L' : '-';
        const hr = e.goat_right_horn !== false ? 'R' : '-';
        badges.push(h('span', { class: 'ent-badge pose' }, `HORNS ${hl}/${hr}`));
      }
      if (Number(e.ravager_stun_ticks || 0) > 0) badges.push(h('span', { class: 'ent-badge eff-neg' }, `STUN ${e.ravager_stun_ticks}`));
      if (Number(e.ravager_roar_ticks || 0) > 0) badges.push(h('span', { class: 'ent-badge fire' }, `ROAR ${e.ravager_roar_ticks}`));
      if (mobName === 'iron_golem') {
        const crack = String(e.crackiness || '').toLowerCase()
          || (hpRatio < 0.25 ? 'high' : (hpRatio < 0.5 ? 'medium' : (hpRatio < 0.75 ? 'low' : '')));
        if (crack && crack !== 'none') {
          badges.push(h('span', { class: 'ent-badge crack' }, `CRACK ${crack.toUpperCase()}`));
        }
      }
      const flags = [];
      const prof = e.profession || e.villager_profession;
      if (prof && prof !== 'none') flags.push(String(prof));
      if (e.oxidation !== undefined || e.copper_oxidation !== undefined) flags.push(`ox:${e.oxidation ?? e.copper_oxidation}`);
      if (e.charged || e.powered) flags.push('charged');
      if (e.helmet) flags.push(`helm:${String(e.helmet).replace(/^minecraft:/, '')}`);
      if (e.boots) flags.push(`boots:${String(e.boots).replace(/^minecraft:/, '')}`);
      const coat = mobVariantText(e, mobName);
      if (coat) flags.push(coat);
      if (e.horse_jump_strength) flags.push(`jump ${Number(e.horse_jump_strength).toFixed(2)}`);
      if (e.horse_speed) flags.push(`speed ${Number(e.horse_speed).toFixed(3)}`);
      if (e.held_item || e.allay_held_item) flags.push(`item:${e.held_item || e.allay_held_item}`);
      if (e.fire_immune || e.immune) flags.push('immune');
      if (e.sheared) flags.push('sheared');
      if (e.baby) flags.push('baby');
      meta = flags.length ? `${flags.join(' · ')} · (${posTxt})` : `(${posTxt})`;
    } else if (entKind.includes('minecart')) {
      label = entKind.replace(/_/g, ' ');
      const items = e.inventory?.total_items;
      meta = `${items !== undefined ? `${items} items · ` : ''}(${posTxt})`;
    } else if (entKind === 'item') {
      label = `${e.count || 1}x ${(e.item || 'item').replace(/_/g, ' ')}`;
      meta = `(${posTxt})`;
    } else if (e.projectile || ['wind_charge', 'ender_pearl', 'trident', 'arrow', 'splash_potion', 'lingering_potion', 'experience_bottle', 'firework_rocket', 'wither_skull', 'fishing_bobber', 'large_fireball', 'fireball', 'shulker_bullet'].includes(entKind)) {
      label = (e.projectile || entKind).replace(/_/g, ' ');
      if (e.fireball_reflected || e.reflected) badges.push(h('span', { class: 'ent-badge hp' }, 'REFLECTED'));
      const pTag = e.potion || e.effect ? `${e.potion || e.effect} · ` : '';
      meta = `${pTag}${e.stuck ? 'stuck · ' : ''}(${posTxt})`;
    } else if (entKind === 'primed_tnt' || entKind === 'tnt' || entKind === 'underwater_tnt') {
      label = (e.underwater_tnt || entKind === 'underwater_tnt') ? 'underwater tnt' : 'primed tnt';
      if (e.underwater_tnt || entKind === 'underwater_tnt') {
        badges.push(h('span', { class: 'ent-badge air' }, 'UW-TNT'));
      }
      meta = `${e.fuse !== undefined ? `fuse ${e.fuse}t · ` : ''}(${posTxt})`;
    } else if (entKind === 'area_effect_cloud') {
      label = e.is_dragon_breath ? 'dragon breath cloud' : 'area effect cloud';
      if (e.potion || e.effect) badges.push(h('span', { class: 'ent-badge eff' }, String(e.potion || e.effect).toUpperCase()));
      meta = `r=${Number(e.radius ?? 3).toFixed(1)} · (${posTxt})`;
    } else if (entKind === 'evoker_fangs') {
      label = 'evoker fangs';
      badges.push(h('span', { class: 'ent-badge eff-neg' }, 'SNAP'));
      meta = `(${posTxt})`;
    } else {
      label = label.replace(/_/g, ' ');
      if (e.underwater_tnt) badges.push(h('span', { class: 'ent-badge air' }, 'UW-TNT'));
    }
    for (const [text, cls, title] of entityStatePills(e, mobName)) badges.push(h('span', { class: `ent-badge ${cls}`, title: title || undefined }, text));
    const focusEnt = () => {
      state.renderer?.focusPoint([ePos[0], ePos[1] + 0.5, ePos[2]]);
      toast(`Focused #${e.id} ${label}`);
    };
    const focusBtn = h('button', {
      type: 'button',
      class: 'list-item',
      title: 'Click to focus camera on entity',
      onclick: focusEnt,
    },
    h('span', { class: 'gt' }, `#${e.id}`),
    h('span', { class: 'main' },
      h('span', {}, label, badges.length ? h('span', { class: 'ent-badges' }, ...badges) : null),
      h('span', { class: 'sub' }, meta)));

    const actBtns = [
      h('button', {
        type: 'button',
        class: 'sm',
        title: 'Focus camera on this entity',
        onclick: focusEnt,
      }, 'Focus'),
    ];
    if (mobName === 'creeper') {
      actBtns.push(
        h('button', {
          type: 'button',
          class: 'sm',
          title: 'Ignite Creeper fuse (begins 30-GT creeper_swell expansion)',
          onclick: guard(() => triggerMobCombatRpc(e.id, 'ignite_creeper', {}, `Ignited Creeper #${e.id} fuse`)),
        }, 'Ignite Creeper'),
        h('button', {
          type: 'button',
          class: 'sm',
          title: 'Strike lightning onto this Creeper to charge it',
          onclick: guard(() => callTimelineTriggerRpc('timeline_strike_lightning', { pos: ePos.map((v) => Math.floor(v)) }, `Struck lightning on Creeper #${e.id}`)),
        }, 'Lightning'),
        h('button', {
          type: 'button',
          class: 'sm',
          title: 'Detonate this Creeper immediately',
          onclick: guard(() => callTimelineTriggerRpc('timeline_detonate_creeper', { entity_id: e.id }, `Detonated Creeper #${e.id}`)),
        }, 'Detonate'),
      );
    } else if (mobName === 'goat') {
      actBtns.push(h('button', {
        type: 'button',
        class: 'sm',
        title: 'Trigger Goat ram attack toward selected block or +4X (drops goat horn on hard block impact)',
        onclick: guard(() => triggerMobCombatRpc(
          e.id,
          'trigger_goat_ram',
          { target_pos: state.selectedPos || [Math.floor(ePos[0]) + 4, Math.floor(ePos[1]), Math.floor(ePos[2])] },
          `Triggered Goat #${e.id} ram`,
        )),
      }, 'Trigger Ram'));
    } else if (mobName === 'ravager') {
      actBtns.push(h('button', {
        type: 'button',
        class: 'sm',
        title: 'Shield-block Ravager charge to trigger deterministic 40-GT stun + roar follow-up',
        onclick: guard(() => triggerMobCombatRpc(e.id, 'shield_block_ravager', { deterministic_stun: true }, `Stunned Ravager #${e.id}`)),
      }, 'Stun Ravager'));
    } else if (mobName === 'evoker') {
      actBtns.push(h('button', {
        type: 'button',
        class: 'sm',
        title: 'Cast Evoker Fangs line spell toward selected block or +4X',
        onclick: guard(() => triggerMobCombatRpc(
          e.id,
          'cast_evoker_spell',
          { spell: 'fangs_line', target_pos: state.selectedPos || [Math.floor(ePos[0]) + 4, Math.floor(ePos[1]), Math.floor(ePos[2])] },
          `Evoker #${e.id} cast Fangs Line`,
        )),
      }, 'Cast Fangs'));
    } else if (mobName === 'strider') {
      actBtns.push(h('button', {
        type: 'button',
        class: 'sm',
        title: 'Toggle Strider cold shivering state (out-of-lava purple shiver vs warm red)',
        onclick: guard(() => {
          const nextCold = !e.strider_shivering;
          e.strider_shivering = nextCold;
          const live = getCurrentLiveCircuit();
          if (live && Array.isArray(live.entities)) {
            const match = live.entities.find((x) => x.id === e.id);
            if (match) match.strider_shivering = nextCold;
          }
          state.renderer?.updateState(state.tlState, { immediate: true });
          renderEntitiesList(state.tlState?.entities || [], true);
          toast(`Strider #${e.id}: ${nextCold ? 'Cold (Shivering)' : 'Warm'}`);
        }),
      }, 'Toggle Cold'));
    } else if (mobName === 'allay') {
      actBtns.push(h('button', {
        type: 'button',
        class: 'sm',
        title: 'Give the currently selected item as Allay filter item',
        onclick: guard(() => {
          const rawItem = String($('insertItemType')?.value || $('dropItemType')?.value || 'diamond_sword').replace(/^entity:/, '').replace(/^minecraft:/, '').trim() || 'diamond_sword';
          callTimelineTriggerRpc('timeline_give_allay_item', { entity_id: e.id, item: rawItem }, `Gave Allay #${e.id} filter item: ${rawItem}`);
        }),
      }, 'Filter Item'));
    } else if (mobName === 'villager') {
      actBtns.push(
        h('button', {
          type: 'button',
          class: 'sm',
          title: 'Inspect Villager cured discount, profession workstation, and effective trade price',
          onclick: guard(() => {
            const res = callTimelineTriggerRpc('timeline_villager_trade', {
              entity_id: e.id, base_price: 32, price_multiplier: 0.05, execute: false,
            }, '');
            if (res?.ok) {
              toast(`Villager #${e.id} (${res.profession || 'unemployed'}): price ${res.effective_price} (cured ${res.cured_count}x, uses ${res.trade_uses}/${res.max_trade_uses})`);
            }
          }),
        }, 'Inspect Trade'),
        h('button', {
          type: 'button',
          class: 'sm',
          title: 'Execute a trade with this Villager (increments uses; locks out at max uses until workstation restock)',
          onclick: guard(() => {
            const res = callTimelineTriggerRpc('timeline_villager_trade', {
              entity_id: e.id, base_price: 32, price_multiplier: 0.05, execute: true,
            }, '');
            if (res?.ok) {
              toast(`Traded with Villager #${e.id}: price ${res.effective_price}, uses ${res.trade_uses}/${res.max_trade_uses}${res.locked_out ? ' (LOCKED)' : ''}`);
            }
          }),
        }, 'Trade'),
      );
    } else if (mobName === 'zombie_villager') {
      actBtns.push(h('button', {
        type: 'button',
        class: 'sm',
        title: 'Feed Golden Apple to begin curing this Zombie Villager (requires Weakness effect)',
        onclick: guard(() => callTimelineTriggerRpc('timeline_cure_villager', { entity_id: e.id }, `Started curing Zombie Villager #${e.id}`)),
      }, 'Cure'));
    } else if (mobName === 'iron_golem') {
      actBtns.push(h('button', {
        type: 'button',
        class: 'sm',
        title: 'Repair Iron Golem with Iron Ingot (+25 HP)',
        onclick: guard(() => callTimelineTriggerRpc('timeline_repair_iron_golem', { entity_id: e.id }, `Repaired Iron Golem #${e.id} (+25 HP)`)),
      }, 'Repair +25'));
    } else if (mobName === 'armadillo') {
      actBtns.push(h('button', {
        type: 'button',
        class: 'sm',
        title: 'Brush Armadillo to drop Armadillo Scute (-16 brush durability)',
        onclick: guard(() => callTimelineTriggerRpc('timeline_brush_armadillo', { entity_id: e.id, brush_durability: 64 }, `Brushed Armadillo #${e.id} for Scute`)),
      }, 'Brush Scute'));
    } else if (mobName === 'zombified_piglin') {
      actBtns.push(h('button', {
        type: 'button',
        class: 'sm',
        title: 'Provoke Zombified Piglin and alert nearby pack within 32 blocks',
        onclick: guard(() => callTimelineTriggerRpc('timeline_provoke_zombified_piglins', { entity_id: e.id, pos: e.pos }, `Provoked Zombified Piglin #${e.id}`)),
      }, 'Provoke Pack'));
    } else if (mobName === 'shulker') {
      actBtns.push(h('button', {
        type: 'button',
        class: 'sm mono',
        title: 'Cycle Shulker shell peek (0 -> 30 -> 100 -> 0)',
        onclick: guard(() => {
          const curP = Number(e.shulker_peek ?? 0);
          const nextP = curP < 15 ? 30 : (curP < 65 ? 100 : 0);
          callTimelineTriggerRpc('timeline_set_shulker_peek', { entity_id: e.id, peek: nextP }, `Set Shulker #${e.id} peek to ${nextP}`);
        }),
      }, 'Set Peek'));
      for (const peekVal of [0, 30, 100]) {
        actBtns.push(h('button', {
          type: 'button',
          class: 'sm mono',
          title: `Set Shulker shell peek amount to ${peekVal} (0 = closed armored, 30 = peeking, 100 = full open)`,
          onclick: guard(() => callTimelineTriggerRpc('timeline_set_shulker_peek', { entity_id: e.id, peek: peekVal }, `Set Shulker #${e.id} peek to ${peekVal}`)),
        }, `Peek ${peekVal}`));
      }
    } else if (mobName === 'enderman') {
      actBtns.push(
        h('button', {
          type: 'button',
          class: 'sm',
          title: 'Give / pick up block for Enderman to hold in front of torso',
          onclick: guard(() => callTimelineTriggerRpc('timeline_enderman_block', { entity_id: e.id, action: 'pickup', pos: state.selectedPos || undefined }, `Enderman #${e.id} picked up block`)),
        }, 'Give Block'),
        h('button', {
          type: 'button',
          class: 'sm',
          title: 'Trigger Enderman to place held block at target coordinate',
          onclick: guard(() => callTimelineTriggerRpc('timeline_enderman_block', { entity_id: e.id, action: 'place', pos: state.selectedPos || undefined }, `Enderman #${e.id} placed block`)),
        }, 'Place Block'),
      );
    }
    if (isBobber(e)) {
      actBtns.push(h('button', {
        type: 'button',
        class: 'sm',
        title: 'Reel in this bobber: lands the catch while it bites, or pulls a hooked entity',
        onclick: guard(() => reelBobberRpc(e.id)),
      }, 'Reel'));
    }
    if (entKind === 'large_fireball' || entKind === 'fireball' || e.projectile === 'large_fireball') {
      actBtns.push(h('button', {
        type: 'button',
        class: 'sm',
        title: 'Punch / deflect Large Fireball back along reverse direction (Ghast return-to-sender!)',
        onclick: guard(() => {
          const v = Array.isArray(e.vel) && e.vel.length >= 3 ? e.vel : [1, 0, 0];
          const sp = Math.hypot(v[0], v[1], v[2]);
          const dir = sp > 1e-4 ? [-v[0] / sp, -v[1] / sp, -v[2] / sp] : [0, 0, -1];
          callTimelineTriggerRpc('timeline_reflect_fireball', { entity_id: e.id, dir }, `Reflected Fireball #${e.id}`);
        }),
      }, 'Reflect'));
    }
    if (entKind === 'mob' || mobName) {
      actBtns.push(
        h('button', {
          type: 'button',
          class: 'sm',
          title: 'Splash Swiftness / Poison status effect onto this mob',
          onclick: guard(() => {
            const nextEff = Number(e.swiftness_ticks || 0) > 0 ? 'poison' : 'swiftness';
            callTimelineTriggerRpc('timeline_throw_potion', { pos: ePos, potion: nextEff, effect: nextEff }, `Splashed ${nextEff} onto ${label} #${e.id}`);
          }),
        }, 'Splash Effect'),
        h('button', {
          type: 'button',
          class: 'sm',
          title: 'Deal 4 damage to this mob (triggers Creaking resin, Warden anger, Slime split, or mob drops)',
          onclick: guard(() => callTimelineTriggerRpc('timeline_damage_mob', { entity_id: e.id, amount: 4, damage: 4 }, `Dealt 4 damage to ${label} #${e.id}`)),
        }, 'Damage'),
        h('button', {
          type: 'button',
          class: 'sm',
          title: 'Deal 6 axe damage (disables raised shields for 100 GT via is_axe=true)',
          onclick: guard(() => callTimelineTriggerRpc('timeline_damage_mob', { entity_id: e.id, amount: 6, damage: 6, is_axe: true }, `Axe hit (6 dmg) on ${label} #${e.id}`)),
        }, 'Axe Hit'),
      );
      const FEED_ITEMS = {
        cow: 'wheat', sheep: 'wheat', mooshroom: 'wheat',
        pig: 'carrot', rabbit: 'carrot',
        chicken: 'wheat_seeds', parrot: 'wheat_seeds',
        wolf: ['bone', 'beef'], cat: 'cod', fox: 'sweet_berries',
        axolotl: 'tropical_fish_bucket', turtle: 'seagrass',
        bee: 'poppy', frog: 'slime_ball', armadillo: 'spider_eye',
        strider: 'warped_fungus', sniffer: 'torchflower_seeds',
        dolphin: 'cod', hoglin: 'crimson_fungus',
        horse: ['golden_carrot', 'hay_block'], donkey: ['golden_carrot', 'hay_block'],
        mule: ['golden_carrot', 'hay_block'], camel: 'cactus',
        llama: ['wheat', 'hay_block'], trader_llama: ['wheat', 'hay_block'],
        tadpole: 'slime_ball', goat: 'wheat', ocelot: 'cod',
      };
      for (const foodItem of [FEED_ITEMS[mobName] || []].flat()) {
        actBtns.push(h('button', {
          type: 'button',
          class: 'sm',
          title: `Feed ${foodItem} to ${label} #${e.id} (breeding, taming, or healing via timeline_feed_mob)`,
          onclick: guard(() => feedMobRpc(e, foodItem, label)),
        }, `Feed (${foodItem.replace(/_bucket$/, '').replace(/_/g, ' ')})`));
      }
      if (['axolotl', 'tadpole', 'cod', 'salmon', 'pufferfish', 'tropical_fish'].includes(mobName)) {
        actBtns.push(h('button', {
          type: 'button',
          class: 'sm',
          title: `Scoop ${label} #${e.id} into a water bucket via timeline_bucket_mob`,
          onclick: guard(() => callTimelineTriggerRpc('timeline_bucket_mob', {
            action: 'scoop',
            entity_id: e.id,
          }, `Bucketed ${label} #${e.id}`)),
        }, 'Bucket'));
      }
      if (TOTEM_MOBS.has(mobName) || HELMET_MOBS.has(mobName) || mobName === 'villager') {
        const hasShield = e.offhand_item === 'shield';
        const isRaised = hasShield && Number(e.shield_raised_ticks || 0) >= 5;
        actBtns.push(h('button', {
          type: 'button',
          class: 'sm',
          title: !hasShield
            ? `Equip and raise Shield in ${label} #${e.id} offhand (blocks melee & projectiles until Axe Hit)`
            : (isRaised ? `Lower Shield on ${label} #${e.id}` : `Raise Shield on ${label} #${e.id}`),
          onclick: guard(() => callTimelineTriggerRpc('timeline_equip_mob', {
            entity_id: e.id,
            slot: 'offhand',
            item: 'shield',
            shield_raised: !isRaised,
          }, !hasShield
            ? `Equipped raised Shield on ${label} #${e.id}`
            : (isRaised ? `Lowered Shield on ${label} #${e.id}` : `Raised Shield on ${label} #${e.id}`))),
        }, !hasShield ? 'Equip Shield' : (isRaised ? 'Lower Shield' : 'Raise Shield')));
      }
      if (TOTEM_MOBS.has(mobName)) {
        actBtns.push(h('button', {
          type: 'button',
          class: 'sm',
          title: `Equip Totem of Undying in ${label} #${e.id} offhand (pops on lethal damage)`,
          onclick: guard(() => triggerMobCombatRpc(e.id, 'equip_totem', {}, `Equipped Totem of Undying on ${label} #${e.id}`)),
        }, 'Equip Totem'));
      }
      if (HELMET_MOBS.has(mobName)) {
        const nextHelmet = e.helmet === 'carved_pumpkin' ? 'iron_helmet' : (e.helmet ? '' : 'carved_pumpkin');
        actBtns.push(
          h('button', {
            type: 'button',
            class: 'sm',
            title: nextHelmet ? `Equip ${nextHelmet} on ${label} #${e.id} (prevents undead sunlight burn)` : `Remove helmet from ${label} #${e.id}`,
            onclick: guard(() => callTimelineTriggerRpc('timeline_equip_mob', {
              entity_id: e.id,
              slot: 'head',
              helmet: nextHelmet || null,
              item: nextHelmet || 'none',
            }, nextHelmet ? `Equipped ${nextHelmet} on ${label} #${e.id}` : `Removed helmet on ${label} #${e.id}`)),
          }, e.helmet ? 'Swap Helm' : 'Equip Helmet'),
          h('button', {
            type: 'button',
            class: 'sm',
            title: `Equip golden_helmet on ${label} #${e.id} (pacifies neutral Piglins)`,
            onclick: guard(() => callTimelineTriggerRpc('timeline_equip_mob', {
              entity_id: e.id,
              slot: 'head',
              helmet: 'golden_helmet',
              item: 'golden_helmet',
            }, `Equipped golden_helmet on ${label} #${e.id}`)),
          }, 'Gold Helm'),
        );
      }
      if (HELMET_MOBS.has(mobName) || mobName === 'villager') {
        const hasBoots = !!e.boots;
        actBtns.push(
          h('button', {
            type: 'button',
            class: 'sm',
            title: hasBoots ? `Remove boots from ${label} #${e.id}` : `Equip leather_boots on ${label} #${e.id} (prevents powder snow freeze & sinking)`,
            onclick: guard(() => callTimelineTriggerRpc('timeline_equip_mob', {
              entity_id: e.id,
              slot: 'feet',
              item: hasBoots ? 'none_boots' : 'leather_boots',
            }, hasBoots ? `Removed boots on ${label} #${e.id}` : `Equipped leather_boots on ${label} #${e.id}`)),
          }, hasBoots ? 'Remove Boots' : 'Equip Boots'),
          h('button', {
            type: 'button',
            class: 'sm',
            title: `Equip Frost Walker II diamond_boots on ${label} #${e.id} (freezes nearby water into frosted_ice)`,
            onclick: guard(() => callTimelineTriggerRpc('timeline_equip_mob', {
              entity_id: e.id,
              slot: 'feet',
              item: 'diamond_boots',
              frost_walker_level: 2,
            }, `Equipped Frost Walker II boots on ${label} #${e.id}`)),
          }, 'Frost Walker II'),
        );
      }
      actBtns.push(h('button', {
        type: 'button',
        class: 'sm',
        title: 'Use a name tag on this mob (named mobs never despawn)',
        'aria-expanded': String(state.nameEdit?.id === e.id),
        onclick: () => {
          stopPlayback();
          state.nameEdit = state.nameEdit?.id === e.id ? null : { id: e.id, text: e.custom_name || '' };
          renderEntitiesList(state.tlState?.entities || [], true);
          list.querySelector('.name-bar input')?.focus();
        },
      }, 'Name Tag'));
      const nextImm = !(e.fire_immune || e.immune);
      actBtns.push(h('button', {
        type: 'button',
        class: 'sm',
        title: 'Toggle fire / damage immunity on this mob',
        onclick: guard(() => callTimelineTriggerRpc('timeline_set_mob_immunity', {
          entity_id: e.id,
          immune: nextImm,
          fire_immune: nextImm,
        }, `${nextImm ? 'Enabled' : 'Disabled'} immunity on ${label} #${e.id}`)),
      }, nextImm ? 'Toggle Immune' : 'Unset Immune'));
    }
    if ((e.tamed && (mobName === 'wolf' || mobName === 'cat')) || (e.parrot_tamed && mobName === 'parrot')) {
      const sit = e.pet_sitting ? 'stand' : 'sit';
      const owner = e.owner_offline ? 'owner_returns' : 'owner_leaves';
      actBtns.push(
        h('button', { type: 'button', class: 'sm', disabled: !!e.owner_offline, title: `Tell ${label} #${e.id} to ${sit}`, onclick: guard(() => petActionRpc(e, sit, label)) }, sit === 'sit' ? 'Sit' : 'Stand'),
        h('button', { type: 'button', class: 'sm', title: 'Pets without their owner sit down and do not breed', onclick: guard(() => petActionRpc(e, owner, label)) }, e.owner_offline ? 'Owner back' : 'Owner leaves'),
      );
    }
    if (entKind === 'mob' || mobName) {
      const onLead = (e.leash_holder ?? null) !== null || !!e.leash_knot;
      actBtns.push(h('button', {
        type: 'button',
        class: 'sm',
        title: onLead ? `Take the lead off ${label} #${e.id}` : `Tie ${label} #${e.id} to the selected fence, or let the nearest mob lead it`,
        onclick: guard(() => leashMobRpc(e, label)),
      }, onLead ? 'Unleash' : 'Lead'));
    }
    actBtns.push(h('button', {
      type: 'button',
      class: 'sm',
      title: `Remove ${label} #${e.id}`,
      onclick: guard(() => removeEntityById(e.id, label)),
    }, 'Remove'));
    return h('div', { class: 'entity-item-wrap' }, focusBtn,
      MOUNT_MOBS.has(mobName) ? buildMountBar(e, entities) : null,
      mobName === 'wandering_trader' ? buildTraderPanel(e) : null,
      h('div', { class: 'entity-quick-bar' }, ...actBtns),
      state.nameEdit?.id === e.id ? buildNameBar(e, mobName) : null);
  }));
}

/** Draw causal edges in the viewport and list them. emptyText explains an empty list. */
function showCausalEdges(edges, emptyText = 'Use the Trace tool on a block, or select one and choose Trace cause.') {
  state.renderer.setCausalEdges(edges);
  $('causalCount').textContent = plural(edges.length, 'edge');
  if (!edges.length) {
    $('causalList').replaceChildren(hint(emptyText));
    return;
  }
  $('causalList').replaceChildren(...edges.map((e) => h('button', {
    class: 'list-item',
    title: `Go to the cause at GT ${e.from_gt}`,
    onclick: guard(() => {
      stopPlayback();
      seekTimeline(e.from_gt);
      state.renderer.focusBlock(e.from_pos);
      updateInspector(e.from_pos);
    }),
  },
  h('span', { class: 'gt' }, e.from_gt === e.to_gt ? `GT ${e.from_gt}` : `GT ${e.from_gt}-${e.to_gt}`),
  h('span', { class: 'main' }, `${e.from_pos.join(',')} → ${e.to_pos.join(',')}`,
    h('span', { class: 'sub' }, e.kind || e.detail || '')))));
}

function traceCausalAt(pos) {
  if (state.timelineId === null || !pos) return;
  const trace = state.engine.call('timeline_causal_trace', {
    timeline_id: state.timelineId,
    gt: state.tlState.gt,
    pos,
    window_gt: 32,
    max_depth: 20,
  });
  const edges = trace.edges || [];
  showCausalEdges(edges, `Nothing changed ${fmtPos(pos)} in the last 32 ticks. Toggle an input, step forward, then trace again.`);
  toast(edges.length
    ? `${plural(edges.length, 'causal link')} to ${fmtPos(pos)}`
    : `No causal links to ${fmtPos(pos)} in the last 32 ticks`);
}

// --- 3D Viewport Click & Minecraft Creative Interactions ---
function toggleInteractiveBlock(blk) {
  const port = (state.circuit.inputs || []).find((p) => samePos(p.pos, blk.pos));
  if (port) {
    applyTimelineAction({ type: 'set_input', port: port.name, value: blk.powered ? 0 : 1 });
  } else {
    applyTimelineAction({
      type: 'set_block',
      pos: blk.pos,
      block: { ...blk, powered: !blk.powered },
    });
  }
}

function normalToAttachment(normal) {
  if (!normal) return 'down';
  const [nx, ny, nz] = normal;
  if (ny > 0) return 'down';
  if (ny < 0) return 'up';
  if (nx > 0) return 'west';
  if (nx < 0) return 'east';
  if (nz > 0) return 'north';
  if (nz < 0) return 'south';
  return 'down';
}

function getEffectivePlaceFacing(kind) {
  if (!isDirectionalBlock(kind)) return 'east';
  if (state.manualFacing) {
    if (!SIX_DIR_KINDS.has(kind) && (state.placeFacing === 'up' || state.placeFacing === 'down')) {
      return 'east';
    }
    return state.placeFacing;
  }
  if (kind === 'hopper') return 'down';
  const look = state.renderer?.getHorizontalLookFacing() || 'east';
  return WALL_HUNG_KINDS.has(kind) ? OPPOSITE_FACING[look] : look;
}

function toggleOpenableBlock(blk) {
  const nextOpen = !(blk.open || blk.props?.open === 'true');
  const buildPatch = (b) => {
    const next = { ...b };
    if (b.open !== undefined || b.type === 'trapdoor' || b.type === 'iron_door' || b.type === 'oak_door' || b.type === 'oak_fence_gate') {
      next.open = nextOpen;
    }
    if (b.props || b.type?.endsWith('_trapdoor') || b.type?.endsWith('_door') || b.type?.endsWith('_fence_gate')) {
      next.props = { ...(b.props || {}), open: String(nextOpen) };
    }
    return next;
  };
  applyTimelineAction({ type: 'set_block', pos: blk.pos, block: buildPatch(blk) });
  // Sync companion upper/lower half of 2-block doors if present
  if (blk.type === 'iron_door' || blk.type === 'oak_door' || blk.type?.endsWith('_door')) {
    const half = blk.props?.half || 'lower';
    const dy = half === 'upper' ? -1 : 1;
    const otherPos = [blk.pos[0], blk.pos[1] + dy, blk.pos[2]];
    const other = state.blockByPos.get(posStr(otherPos));
    if (other && other.type === blk.type) {
      applyTimelineAction({ type: 'set_block', pos: otherPos, block: buildPatch(other) });
    }
  }
  toast(`${getBlockLabel(blk.type)}: ${nextOpen ? 'Open' : 'Closed'}`);
}

function updateBuildBanner() {
  const banner = $('buildBanner');
  const regionBarShown = state.tool === 'select' || !!state.region.a;
  if (state.tool !== 'place' && state.tool !== 'erase') {
    const key = `nonplace:${state.tool}:${regionBarShown ? 1 : 0}`;
    if (updateBuildBanner._key === key) return;
    updateBuildBanner._key = key;
    banner.hidden = true;
    state.renderer?.setHoverConfig({ tool: state.tool, showArrow: false });
    return;
  }
  if (state.tool === 'erase') {
    const key = `erase:${regionBarShown ? 1 : 0}`;
    if (updateBuildBanner._key !== key) {
      updateBuildBanner._key = key;
      banner.hidden = regionBarShown;
      $('btnRotateBlock').hidden = true;
      $('buildBannerText').textContent = 'Erasing blocks';
      state.renderer?.setHoverConfig({ tool: 'erase', showArrow: false });
    }
    syncUndoRedoButtons();
    return;
  }
  const kind = state.hotbar[state.slot];
  const directional = isDirectionalBlock(kind);
  const facing = getEffectivePlaceFacing(kind);
  const label = getBlockLabel(kind);
  const key = `place:${kind}:${label}:${directional ? facing : ''}:${regionBarShown ? 1 : 0}`;
  if (updateBuildBanner._key === key) return;
  updateBuildBanner._key = key;
  banner.hidden = regionBarShown;
  $('btnRotateBlock').hidden = !directional;
  $('buildBannerText').textContent = directional
    ? `Placing ${label} · Facing ${facing}`
    : `Placing ${label}`;
  syncUndoRedoButtons();
  state.renderer?.setHoverConfig({ tool: 'place', facing, showArrow: directional });
}

function rotatePlaceFacing() {
  const kind = state.hotbar[state.slot];
  if (!isDirectionalBlock(kind)) return;
  const dirs = SIX_DIR_KINDS.has(kind) ? SIX_DIRS : CARDINAL_DIRS;
  const cur = getEffectivePlaceFacing(kind);
  state.placeFacing = dirs[(dirs.indexOf(cur) + 1) % dirs.length];
  state.manualFacing = true;
  updateBuildBanner();
}

// --- 3D Coordinate Ruler / Measure Tool (M) ---
function clearMeasure(silent = false) {
  const hadAny = !!(state.measure.a || state.measure.b);
  state.measure.a = null;
  state.measure.b = null;
  if ($('measureChip')) $('measureChip').hidden = true;
  state.renderer?.setMeasureOverlay(null, null);
  if (hadAny && !silent) toast('Cleared measurement');
}

function updateMeasureChip() {
  const chip = $('measureChip');
  const txt = $('measureChipText');
  if (!chip || !txt) return;
  const { a, b } = state.measure;
  if (!a) {
    chip.hidden = state.tool !== 'measure';
    txt.textContent = 'Measure: click Point A';
    return;
  }
  chip.hidden = false;
  if (!b) {
    txt.textContent = `A (${a[0]}, ${a[1]}, ${a[2]}) — click Point B`;
    return;
  }
  const dx = Math.abs(b[0] - a[0]);
  const dy = Math.abs(b[1] - a[1]);
  const dz = Math.abs(b[2] - a[2]);
  const w = dx + 1, hSpan = dy + 1, d = dz + 1;
  const vol = w * hSpan * d;
  const euclid = Math.hypot(dx, dy, dz).toFixed(2);
  const manh = dx + dy + dz;
  const repeaters = Math.floor(manh / 15);
  const chunkCrossings = Math.abs((b[0] >> 4) - (a[0] >> 4)) + Math.abs((b[2] >> 4) - (a[2] >> 4));
  txt.textContent = `${w}×${hSpan}×${d} · Vol ${vol} · Dist ${euclid} (M:${manh}) · ${repeaters} rep · ${chunkCrossings} chunk${chunkCrossings === 1 ? '' : 's'}`;
}

function handleMeasureClick(pos) {
  if (!pos) return;
  if (!state.measure.a || state.measure.b) {
    state.measure.a = [...pos];
    state.measure.b = null;
  } else {
    state.measure.b = [...pos];
  }
  state.renderer?.setMeasureOverlay(state.measure.a, state.measure.b);
  updateMeasureChip();
}

// --- Build Mode 3D Region Selection (S): Copy, Paste, Rotate 90, Mirror X/Z, Nudge, Fill, Clear, Crop ---
const ROT_CW_Y_DIR = { north: 'east', east: 'south', south: 'west', west: 'north', up: 'up', down: 'down' };
const MIRROR_X_DIR = { east: 'west', west: 'east', north: 'north', south: 'south', up: 'up', down: 'down' };
const MIRROR_Z_DIR = { north: 'south', south: 'north', east: 'east', west: 'west', up: 'up', down: 'down' };
const RAIL_ROT_CW_Y = {
  north_south: 'east_west', east_west: 'north_south',
  ascending_north: 'ascending_east', ascending_east: 'ascending_south',
  ascending_south: 'ascending_west', ascending_west: 'ascending_north',
  north_east: 'south_east', south_east: 'south_west',
  south_west: 'north_west', north_west: 'north_east',
};
const RAIL_MIRROR_X = {
  north_south: 'north_south', east_west: 'east_west',
  ascending_east: 'ascending_west', ascending_west: 'ascending_east',
  ascending_north: 'ascending_north', ascending_south: 'ascending_south',
  north_east: 'north_west', north_west: 'north_east',
  south_east: 'south_west', south_west: 'south_east',
};
const RAIL_MIRROR_Z = {
  north_south: 'north_south', east_west: 'east_west',
  ascending_east: 'ascending_east', ascending_west: 'ascending_west',
  ascending_north: 'ascending_south', ascending_south: 'ascending_north',
  north_east: 'south_east', south_east: 'north_east',
  north_west: 'south_west', south_west: 'north_west',
};

function transformBlockOrientation(blk, mode) {
  const out = structuredClone(blk);
  const dirMap = mode === 'rotY' ? ROT_CW_Y_DIR : (mode === 'mirrorX' ? MIRROR_X_DIR : MIRROR_Z_DIR);
  const railMap = mode === 'rotY' ? RAIL_ROT_CW_Y : (mode === 'mirrorX' ? RAIL_MIRROR_X : RAIL_MIRROR_Z);

  if (out.facing && dirMap[out.facing]) out.facing = dirMap[out.facing];
  if (out.attached && dirMap[out.attached]) out.attached = dirMap[out.attached];
  if (out.axis) {
    if (railMap[out.axis]) out.axis = railMap[out.axis];
    else if (mode === 'rotY' && (out.axis === 'x' || out.axis === 'z')) out.axis = out.axis === 'x' ? 'z' : 'x';
  }
  if (out.props && typeof out.props === 'object') {
    const p = { ...out.props };
    if (p.facing && dirMap[p.facing]) p.facing = dirMap[p.facing];
    if (p.axis && mode === 'rotY' && (p.axis === 'x' || p.axis === 'z')) p.axis = p.axis === 'x' ? 'z' : 'x';
    if (p.shape) {
      if (railMap[p.shape]) {
        p.shape = railMap[p.shape];
      } else if (mode !== 'rotY') {
        if (p.shape === 'inner_left') p.shape = 'inner_right';
        else if (p.shape === 'inner_right') p.shape = 'inner_left';
        else if (p.shape === 'outer_left') p.shape = 'outer_right';
        else if (p.shape === 'outer_right') p.shape = 'outer_left';
      }
    }
    if (mode !== 'rotY') {
      if (p.hinge === 'left') p.hinge = 'right';
      else if (p.hinge === 'right') p.hinge = 'left';
      if (p.type === 'left') p.type = 'right';
      else if (p.type === 'right') p.type = 'left';
    }
    // Transform cardinal neighbor connection props (walls, fences, panes, vines, dust)
    const hasCard = 'north' in p || 'east' in p || 'south' in p || 'west' in p;
    if (hasCard) {
      const n = p.north, e = p.east, s = p.south, w = p.west;
      delete p.north; delete p.east; delete p.south; delete p.west;
      if (mode === 'rotY') {
        if (n !== undefined) p.east = n;
        if (e !== undefined) p.south = e;
        if (s !== undefined) p.west = s;
        if (w !== undefined) p.north = w;
      } else if (mode === 'mirrorX') {
        if (n !== undefined) p.north = n;
        if (s !== undefined) p.south = s;
        if (e !== undefined) p.west = e;
        if (w !== undefined) p.east = w;
      } else {
        if (e !== undefined) p.east = e;
        if (w !== undefined) p.west = w;
        if (n !== undefined) p.south = n;
        if (s !== undefined) p.north = s;
      }
    }
    if (p.rotation !== undefined && /^\d+$/.test(String(p.rotation))) {
      const r = Number(p.rotation) & 15;
      if (mode === 'rotY') p.rotation = String((r + 4) & 15);
      else if (mode === 'mirrorX') p.rotation = String((16 - r) & 15);
      else p.rotation = String((8 - r + 16) & 15);
    }
    out.props = p;
  }
  return out;
}

function getRegionBounds() {
  const { a, b } = state.region;
  if (!a || !b) return null;
  const minX = Math.min(a[0], b[0]), maxX = Math.max(a[0], b[0]);
  const minY = Math.min(a[1], b[1]), maxY = Math.max(a[1], b[1]);
  const minZ = Math.min(a[2], b[2]), maxZ = Math.max(a[2], b[2]);
  return { minX, maxX, minY, maxY, minZ, maxZ, sx: maxX - minX + 1, sy: maxY - minY + 1, sz: maxZ - minZ + 1 };
}

function clearRegionSelection(silent = false) {
  const had = !!(state.region.a || state.region.b);
  state.region.a = null;
  state.region.b = null;
  state.renderer?.setSelectionBox(null, null);
  updateRegionBar();
  updateSelectionPill();
  if (had && !silent) toast('Cleared region selection');
}

function updateRegionBar() {
  const bar = $('regionBar');
  const chip = $('regionSizeChip');
  const actions = $('regionActions');
  if (!bar || !chip || !actions) return;
  const { a, b, clipboard } = state.region;
  const show = state.tool === 'select' || !!a;
  bar.hidden = !show;
  updateBuildBanner();
  if (!show) return;
  const hasBox = !!(a && b);
  if (!a) {
    chip.textContent = 'Select: click Corner A';
  } else if (!b) {
    chip.textContent = `A (${a[0]},${a[1]},${a[2]}) — click Corner B`;
  } else {
    const bb = getRegionBounds();
    chip.textContent = `${bb.sx}×${bb.sy}×${bb.sz} (${bb.sx * bb.sy * bb.sz})`;
  }
  for (const id of ['btnRegCopy', 'btnRegRotY', 'btnRegMirrorX', 'btnRegMirrorZ', 'btnRegFill', 'btnRegClear', 'btnRegCrop', 'btnRegExport']) {
    if ($(id)) $(id).disabled = !hasBox;
  }
  if ($('regExportFmt')) $('regExportFmt').disabled = !hasBox;
  for (const btn of actions.querySelectorAll('[data-nudge]')) btn.disabled = !hasBox;
  if ($('btnRegPaste')) $('btnRegPaste').disabled = !clipboard || !clipboard.blocks.length;
  updateSelectionPill();
}

function getNormalizedWeOffset() {
  const cur = state.circuit?.we_offset;
  if (Array.isArray(cur) && cur.length >= 3) {
    return [Math.trunc(Number(cur[0]) || 0), Math.trunc(Number(cur[1]) || 0), Math.trunc(Number(cur[2]) || 0)];
  }
  return [0, 0, 0];
}

function syncWeOffsetInputs() {
  const [ox, oy, oz] = getNormalizedWeOffset();
  if ($('weOffsetX')) $('weOffsetX').value = String(ox);
  if ($('weOffsetY')) $('weOffsetY').value = String(oy);
  if ($('weOffsetZ')) $('weOffsetZ').value = String(oz);
}

function applyWeOffsetInputs() {
  if (!state.circuit) return;
  const ox = Math.trunc(Number($('weOffsetX')?.value || 0) || 0);
  const oy = Math.trunc(Number($('weOffsetY')?.value || 0) || 0);
  const oz = Math.trunc(Number($('weOffsetZ')?.value || 0) || 0);
  state.circuit.we_offset = [ox, oy, oz];
  state.loadedTemplateClean = false;
  toast(`WorldEdit origin offset set to [${ox}, ${oy}, ${oz}]`, 1800);
}

function getEffectiveBlockId(b) {
  return String(b?.props?._mc_id || b?._mc_id || b?.type || '').toLowerCase().replace(/^minecraft:/, '');
}

/**
 * UX Superpower 3: Palette Block-Swap (region OR entire circuit), Undo-tracked via applyBatchBlockChanges!
 */
function replaceBlocksInCircuit(fromBlock, toBlock, { regionOnly = false, preserveProps = true } = {}) {
  const fromId = String(fromBlock || '').trim().toLowerCase().replace(/^minecraft:/, '');
  const toId = String(toBlock || '').trim().toLowerCase().replace(/^minecraft:/, '');
  if (!fromId || !toId) {
    toast('Specify both source and target block types.');
    return { replaced: 0, scope: 'none' };
  }
  const bb = regionOnly ? getRegionBounds() : null;
  const scopeLabel = bb ? 'region' : 'circuit';
  const blocks = getBlocksArray();
  const tpl = makePaletteBlock(toId, [0, 1, 0]);
  const changes = [];
  for (let i = 0; i < blocks.length; i++) {
    const b = blocks[i];
    if (!b?.pos || b.type === 'air') continue;
    if (bb) {
      const [x, y, z] = b.pos;
      if (x < bb.minX || x > bb.maxX || y < bb.minY || y > bb.maxY || z < bb.minZ || z > bb.maxZ) continue;
    }
    const curId = getEffectiveBlockId(b);
    if (curId !== fromId && String(b.type || '').toLowerCase() !== fromId) continue;
    let nextBlk;
    if (toId === 'air') {
      nextBlk = { pos: [...b.pos], type: 'air' };
    } else {
      nextBlk = { ...structuredClone(tpl), pos: [...b.pos] };
      if (preserveProps) {
        if (b.facing && !nextBlk.facing) nextBlk.facing = b.facing;
        if (b.facing && DIRECTIONAL_KINDS.has(nextBlk.type)) nextBlk.facing = b.facing;
        if (b.waterlogged !== undefined) nextBlk.waterlogged = b.waterlogged;
        if (b.props && typeof b.props === 'object') {
          const mergedProps = { ...(nextBlk.props || {}) };
          for (const [pk, pv] of Object.entries(b.props)) {
            if (pk === '_mc_id') continue;
            mergedProps[pk] = pv;
          }
          if (Object.keys(mergedProps).length) nextBlk.props = mergedProps;
        }
        if (b.block_entity && toId === fromId) nextBlk.block_entity = structuredClone(b.block_entity);
      }
      if (nextBlk.props?._mc_id && nextBlk.type !== 'solid' && nextBlk.type !== 'copper_bulb') {
        delete nextBlk.props._mc_id;
      }
    }
    changes.push({ pos: [...b.pos], prev: structuredClone(b), next: nextBlk });
  }
  if (!changes.length) {
    toast(`No "${fromId}" blocks found in ${scopeLabel}.`);
    return { replaced: 0, scope: scopeLabel };
  }
  applyBatchBlockChanges(changes, `Replace ${fromId} -> ${toId} (${scopeLabel})`);
  toast(`Replaced ${plural(changes.length, 'block')} (${fromId} -> ${toId}) in ${scopeLabel}`);
  return { replaced: changes.length, scope: scopeLabel, from: fromId, to: toId };
}

function openBlockSwapModal({ regionOnly = null } = {}) {
  const dlg = $('blockSwapModal');
  if (!dlg) return;
  const bb = regionOnly === false ? null : getRegionBounds();
  const useRegion = regionOnly === null ? !!bb : (regionOnly && !!bb);
  dlg.dataset.regionOnly = useRegion ? '1' : '0';
  if ($('blockSwapScope')) {
    $('blockSwapScope').textContent = useRegion
      ? `Region ${bb.sx}×${bb.sy}×${bb.sz}`
      : 'Entire circuit';
  }
  const counts = new Map();
  for (const b of getBlocksArray()) {
    if (!b?.pos || b.type === 'air') continue;
    if (useRegion) {
      const [x, y, z] = b.pos;
      if (x < bb.minX || x > bb.maxX || y < bb.minY || y > bb.maxY || z < bb.minZ || z > bb.maxZ) continue;
    }
    const id = getEffectiveBlockId(b);
    counts.set(id, (counts.get(id) || 0) + 1);
  }
  const sorted = Array.from(counts.entries()).sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
  const sel = $('blockSwapFrom');
  if (sel) {
    sel.replaceChildren(...(sorted.length
      ? sorted.map(([id, cnt]) => h('option', { value: id }, `${id} (${cnt})`))
      : [h('option', { value: '' }, 'No blocks in scope')]));
    if (state.selectedPos) {
      const selBlk = state.blockByPos.get(posStr(state.selectedPos));
      const selId = selBlk ? getEffectiveBlockId(selBlk) : '';
      if (selId && counts.has(selId)) sel.value = selId;
    }
  }
  const dl = $('blockSwapCatalogList');
  if (dl && !dl.children.length) {
    const ids = new Set(['air', ...BLOCK_KINDS, ...getBlockCatalog().map((c) => c.id)]);
    dl.replaceChildren(...Array.from(ids).sort().map((id) => h('option', { value: id })));
  }
  const toInp = $('blockSwapTo');
  if (toInp && !toInp.value) {
    toInp.value = state.hotbar[state.slot] || 'smooth_stone';
  }
  if (!dlg.open) dlg.showModal();
  toInp?.focus();
  toInp?.select();
}

/**
 * UX Superpower 3: Export selected 3D region (or full circuit fallback) to .litematic / .schem v3 / .mcfunction.
 */
async function exportRegionSchematic(fmt = 'litematic', { download = true, useFullIfNoRegion = false } = {}) {
  const bb = getRegionBounds();
  if (!bb && !useFullIfNoRegion) {
    toast('Select a 3D region (Corner A & B) first.');
    return null;
  }
  const live = getCurrentLiveCircuit();
  if (!live) return null;
  let subCircuit;
  if (bb) {
    const blocks = collectRegionBlocks(bb).map((b) => ({
      ...b,
      pos: [b.pos[0] - bb.minX, b.pos[1] - bb.minY, b.pos[2] - bb.minZ],
    }));
    const inventories = (live.inventories || [])
      .filter((inv) => {
        const p = inv?.pos;
        return p && p[0] >= bb.minX && p[0] <= bb.maxX && p[1] >= bb.minY && p[1] <= bb.maxY && p[2] >= bb.minZ && p[2] <= bb.maxZ;
      })
      .map((inv) => ({ ...structuredClone(inv), pos: [inv.pos[0] - bb.minX, inv.pos[1] - bb.minY, inv.pos[2] - bb.minZ] }));
    const entities = (live.entities || [])
      .filter((e) => {
        const p = e?.pos;
        return p && p[0] >= bb.minX && p[0] <= bb.maxX + 1 && p[1] >= bb.minY && p[1] <= bb.maxY + 1 && p[2] >= bb.minZ && p[2] <= bb.maxZ + 1;
      })
      .map((e) => ({ ...structuredClone(e), pos: [e.pos[0] - bb.minX, e.pos[1] - bb.minY, e.pos[2] - bb.minZ] }));
    const [ox, oy, oz] = getNormalizedWeOffset();
    subCircuit = {
      name: `${fileBase(live.name)}_region`,
      blocks,
      inventories,
      entities,
      we_offset: [ox, oy, oz],
    };
  } else {
    subCircuit = { ...live, we_offset: getNormalizedWeOffset() };
  }
  const normFmt = String(fmt || 'litematic').toLowerCase();
  const baseName = fileBase(subCircuit.name);
  let filename;
  let bytes = null;
  let text = null;
  if (normFmt === 'schem3' || normFmt === 'schem_v3' || normFmt === 'schem') {
    filename = `${baseName}${normFmt === 'schem' ? '' : '_v3'}.schem`;
    bytes = normFmt === 'schem' ? await exportSchemBytes(subCircuit) : await exportSchemV3Bytes(subCircuit);
    if (download) downloadBlob(new Blob([bytes], { type: 'application/octet-stream' }), filename);
  } else if (normFmt === 'mcfunction') {
    filename = `${baseName}.mcfunction`;
    text = exportMcfunctionText(subCircuit, { compressFill: true, includeNbt: true });
    if (download) downloadBlob(new Blob([text], { type: 'text/plain;charset=utf-8' }), filename);
  } else {
    filename = `${baseName}.litematic`;
    bytes = await exportLitematicBytes(subCircuit);
    if (download) downloadBlob(new Blob([bytes], { type: 'application/octet-stream' }), filename);
  }
  const size = bytes ? bytes.length : (text ? text.length : 0);
  if (download) toast(`Exported region ${filename} (${plural(subCircuit.blocks.length, 'block')})`);
  return { filename, format: normFmt, blockCount: subCircuit.blocks.length, size, bytes, text };
}

function handleRegionClick(pos) {
  if (!pos) return;
  if (!state.region.a || state.region.b) {
    state.region.a = [...pos];
    state.region.b = null;
  } else {
    state.region.b = [...pos];
  }
  state.renderer?.setSelectionBox(state.region.a, state.region.b);
  updateRegionBar();
}

function collectRegionBlocks(bb) {
  const out = [];
  for (const b of getBlocksArray()) {
    if (!b?.pos || b.type === 'air') continue;
    const [x, y, z] = b.pos;
    if (x >= bb.minX && x <= bb.maxX && y >= bb.minY && y <= bb.maxY && z >= bb.minZ && z <= bb.maxZ) {
      out.push(structuredClone(b));
    }
  }
  return out;
}

function regionCopy() {
  const bb = getRegionBounds();
  if (!bb) return toast('Select Corner A and Corner B first.');
  const blocks = collectRegionBlocks(bb).map((b) => ({
    ...b,
    pos: [b.pos[0] - bb.minX, b.pos[1] - bb.minY, b.pos[2] - bb.minZ],
  }));
  state.region.clipboard = { sx: bb.sx, sy: bb.sy, sz: bb.sz, blocks };
  updateRegionBar();
  toast(`Copied ${plural(blocks.length, 'block')} (${bb.sx}×${bb.sy}×${bb.sz})`);
}

function regionPaste() {
  const clip = state.region.clipboard;
  if (!clip || !clip.blocks.length) return toast('Region clipboard is empty. Copy a region first.');
  const anchor = state.region.a
    ? [...state.region.a]
    : (state.selectedPos ? [state.selectedPos[0], state.selectedPos[1] + 1, state.selectedPos[2]] : [0, 0, 0]);
  const changes = clip.blocks.map((b) => {
    const pos = [anchor[0] + b.pos[0], anchor[1] + b.pos[1], anchor[2] + b.pos[2]];
    return { pos, next: { ...structuredClone(b), pos } };
  });
  applyBatchBlockChanges(changes, 'Paste region');
  state.region.a = [...anchor];
  state.region.b = [anchor[0] + clip.sx - 1, anchor[1] + clip.sy - 1, anchor[2] + clip.sz - 1];
  state.renderer?.setSelectionBox(state.region.a, state.region.b);
  updateRegionBar();
  toast(`Pasted ${plural(changes.length, 'block')} at ${fmtPos(anchor)}`);
}

function regionRotateY() {
  const bb = getRegionBounds();
  if (!bb) return;
  const inside = collectRegionBlocks(bb);
  if (!inside.length) return toast('No blocks in selected region.');
  const nextMap = new Map();
  for (const b of inside) {
    const lx = b.pos[0] - bb.minX, ly = b.pos[1] - bb.minY, lz = b.pos[2] - bb.minZ;
    // 90 deg clockwise around Y: (lx, lz) -> (sz - 1 - lz, lx)
    const nx = bb.minX + (bb.sz - 1 - lz);
    const ny = bb.minY + ly;
    const nz = bb.minZ + lx;
    const tb = transformBlockOrientation(b, 'rotY');
    tb.pos = [nx, ny, nz];
    nextMap.set(posStr(tb.pos), tb);
  }
  const changes = [];
  for (const b of inside) {
    const k = posStr(b.pos);
    if (!nextMap.has(k)) changes.push({ pos: b.pos, prev: b, next: { type: 'air' } });
  }
  for (const tb of nextMap.values()) {
    changes.push({ pos: tb.pos, next: tb });
  }
  applyBatchBlockChanges(changes, 'Rotate region 90°');
  state.region.a = [bb.minX, bb.minY, bb.minZ];
  state.region.b = [bb.minX + bb.sz - 1, bb.maxY, bb.minZ + bb.sx - 1];
  state.renderer?.setSelectionBox(state.region.a, state.region.b);
  updateRegionBar();
  toast(`Rotated ${plural(inside.length, 'block')} 90° CW`);
}

function regionMirror(axis) {
  const bb = getRegionBounds();
  if (!bb) return;
  const inside = collectRegionBlocks(bb);
  if (!inside.length) return toast('No blocks in selected region.');
  const mode = axis === 'x' ? 'mirrorX' : 'mirrorZ';
  const nextMap = new Map();
  for (const b of inside) {
    const nx = axis === 'x' ? (bb.minX + bb.maxX - b.pos[0]) : b.pos[0];
    const ny = b.pos[1];
    const nz = axis === 'z' ? (bb.minZ + bb.maxZ - b.pos[2]) : b.pos[2];
    const tb = transformBlockOrientation(b, mode);
    tb.pos = [nx, ny, nz];
    nextMap.set(posStr(tb.pos), tb);
  }
  const changes = [];
  for (const b of inside) {
    const k = posStr(b.pos);
    if (!nextMap.has(k)) changes.push({ pos: b.pos, prev: b, next: { type: 'air' } });
  }
  for (const tb of nextMap.values()) {
    changes.push({ pos: tb.pos, next: tb });
  }
  applyBatchBlockChanges(changes, `Mirror region ${axis.toUpperCase()}`);
  toast(`Mirrored ${plural(inside.length, 'block')} across ${axis.toUpperCase()}`);
}

function regionNudge(dx, dy, dz) {
  const bb = getRegionBounds();
  if (!bb) return;
  const inside = collectRegionBlocks(bb);
  if (!inside.length) return toast('No blocks in selected region.');
  const nextMap = new Map();
  for (const b of inside) {
    const np = [b.pos[0] + dx, b.pos[1] + dy, b.pos[2] + dz];
    const nb = { ...structuredClone(b), pos: np };
    nextMap.set(posStr(np), nb);
  }
  const changes = [];
  for (const b of inside) {
    const k = posStr(b.pos);
    if (!nextMap.has(k)) changes.push({ pos: b.pos, prev: b, next: { type: 'air' } });
  }
  for (const nb of nextMap.values()) {
    changes.push({ pos: nb.pos, next: nb });
  }
  applyBatchBlockChanges(changes, `Nudge region (${dx},${dy},${dz})`);
  state.region.a = [state.region.a[0] + dx, state.region.a[1] + dy, state.region.a[2] + dz];
  state.region.b = [state.region.b[0] + dx, state.region.b[1] + dy, state.region.b[2] + dz];
  state.renderer?.setSelectionBox(state.region.a, state.region.b);
  updateRegionBar();
}

function regionFill() {
  const bb = getRegionBounds();
  if (!bb) return;
  const vol = bb.sx * bb.sy * bb.sz;
  if (vol > 8000) return toast(`Region too large to fill (${vol.toLocaleString()} > 8,000 max).`);
  const kind = state.hotbar[state.slot];
  const tpl = makePaletteBlock(kind, [0, 1, 0]);
  const changes = [];
  for (let x = bb.minX; x <= bb.maxX; x++) {
    for (let y = bb.minY; y <= bb.maxY; y++) {
      for (let z = bb.minZ; z <= bb.maxZ; z++) {
        changes.push({ pos: [x, y, z], next: { ...structuredClone(tpl), pos: [x, y, z] } });
      }
    }
  }
  applyBatchBlockChanges(changes, `Fill ${getBlockLabel(kind)}`);
  toast(`Filled ${plural(changes.length, 'block')} with ${getBlockLabel(kind)}`);
}

function regionClear() {
  const bb = getRegionBounds();
  if (!bb) return;
  const inside = collectRegionBlocks(bb);
  if (!inside.length) return toast('Selected region is already empty.');
  const changes = inside.map((b) => ({ pos: b.pos, prev: b, next: { type: 'air' } }));
  applyBatchBlockChanges(changes, 'Clear region');
  toast(`Cleared ${plural(changes.length, 'block')}`);
}

function regionCrop() {
  const bb = getRegionBounds();
  if (!bb) return;
  const changes = [];
  for (const b of getBlocksArray()) {
    if (!b?.pos || b.type === 'air') continue;
    const [x, y, z] = b.pos;
    if (x < bb.minX || x > bb.maxX || y < bb.minY || y > bb.maxY || z < bb.minZ || z > bb.maxZ) {
      changes.push({ pos: b.pos, prev: b, next: { type: 'air' } });
    }
  }
  if (!changes.length) return toast('All blocks are already inside the selected region.');
  applyBatchBlockChanges(changes, 'Crop to region');
  toast(`Cropped build (removed ${plural(changes.length, 'outer block')})`);
}

// --- Wave 17 UX Superpowers: 3D Redstone Net Tracer, Live Tick-Delta 3D Ghost Diff & Chunk Footprint Nudge ---
const NET_RELAY_TYPES = new Set(['repeater', 'comparator', 'torch', 'redstone_torch', 'observer']);
const NET_SINK_TYPES = new Set([
  'lamp', 'redstone_lamp', 'copper_bulb', 'exposed_copper_bulb', 'weathered_copper_bulb', 'oxidized_copper_bulb',
  'waxed_copper_bulb', 'waxed_exposed_copper_bulb', 'waxed_weathered_copper_bulb', 'waxed_oxidized_copper_bulb',
  'piston', 'sticky_piston', 'dispenser', 'dropper', 'hopper', 'note_block', 'tnt', 'command_block',
  'iron_door', 'oak_door', 'oak_fence_gate', 'trapdoor', 'powered_rail', 'activator_rail', 'crafter', 'bell',
]);

function isNetSinkBlock(b) {
  if (!b) return false;
  const t = String(b.type || '').toLowerCase();
  return NET_SINK_TYPES.has(t) || t.endsWith('_door') || t.endsWith('_trapdoor') || t.endsWith('_fence_gate');
}

function clearRedstoneNet(silent = false) {
  state.redstoneNetActive = false;
  state.renderer?.setRedstoneNetOverlay([]);
  const box = $('redstoneNetSummary');
  if (box) {
    box.hidden = true;
    box.replaceChildren();
  }
  if (!silent) toast('Cleared redstone net trace');
}

function traceRedstoneNet(originPos = null) {
  let startPos = originPos || state.selectedPos;
  if (!startPos || !state.blockByPos.has(posStr(startPos))) {
    // Fallback: prefer first redstone dust block, then any source/relay block
    let fallbackSrc = null;
    for (const blk of state.blockByPos.values()) {
      if (!blk) continue;
      if (blk.type === 'dust' || blk.type === 'redstone_wire') {
        startPos = blk.pos;
        break;
      }
      if (!fallbackSrc && (blk.type === 'lever' || blk.type === 'repeater' || blk.type === 'comparator' || blk.type === 'torch')) {
        fallbackSrc = blk.pos;
      }
    }
    if (!startPos && fallbackSrc) startPos = fallbackSrc;
  }
  if (!startPos) {
    toast('Select a redstone block to trace its signal net.');
    return null;
  }
  const startKey = posStr(startPos);
  const startBlk = state.blockByPos.get(startKey);
  if (!startBlk) return null;

  const isDust = (b) => b && (b.type === 'dust' || b.type === 'redstone_wire');
  const isSolidOpaqueForWire = (b) => b && b.type !== 'air' && b.type !== 'dust' && b.type !== 'glass' && !b.type.includes('slab') && !b.type.includes('glass');

  const visitedDist = new Map();
  const queue = [];
  const cells = [];
  const sinks = [];
  const sinkSet = new Set();
  const relays = [];
  const relaySet = new Set();
  let deadWireCount = 0;
  let wireCount = 0;
  let minPower = 15;

  const seedDust = (pos, dist) => {
    const k = posStr(pos);
    if (visitedDist.has(k) && visitedDist.get(k) <= dist) return;
    visitedDist.set(k, dist);
    queue.push({ pos, dist });
  };

  cells.push({ pos: [...startPos], role: 'origin', power: 15 });
  if (isDust(startBlk)) {
    seedDust(startPos, 0);
  } else {
    // Seed adjacent dust blocks (and 1-hop through strongly-powered solid blocks!) from source/relay
    for (const [dx, dy, dz] of [[1,0,0],[-1,0,0],[0,0,1],[0,0,-1],[0,1,0],[0,-1,0]]) {
      const np = [startPos[0] + dx, startPos[1] + dy, startPos[2] + dz];
      const nb = state.blockByPos.get(posStr(np));
      if (isDust(nb)) {
        seedDust(np, 0);
      } else if (isNetSinkBlock(nb) && !sinkSet.has(posStr(np))) {
        sinkSet.add(posStr(np));
        sinks.push({ pos: np, type: nb.type });
        cells.push({ pos: np, role: 'sink' });
      } else if (isSolidOpaqueForWire(nb)) {
        for (const [dx2, dy2, dz2] of [[1,0,0],[-1,0,0],[0,0,1],[0,0,-1],[0,1,0],[0,-1,0]]) {
          const np2 = [np[0] + dx2, np[1] + dy2, np[2] + dz2];
          if (samePos(np2, startPos)) continue;
          const nb2 = state.blockByPos.get(posStr(np2));
          if (isDust(nb2)) seedDust(np2, 0);
          else if (nb2 && NET_RELAY_TYPES.has(nb2.type) && !relaySet.has(posStr(np2))) {
            relaySet.add(posStr(np2));
            relays.push({ pos: np2, type: nb2.type, dist: 1 });
            cells.push({ pos: np2, role: 'relay' });
          } else if (isNetSinkBlock(nb2) && !sinkSet.has(posStr(np2))) {
            sinkSet.add(posStr(np2));
            sinks.push({ pos: np2, type: nb2.type });
            cells.push({ pos: np2, role: 'sink' });
          }
        }
      }
    }
  }

  const dirs4 = [[1, 0], [-1, 0], [0, 1], [0, -1]];
  let head = 0;
  while (head < queue.length && visitedDist.size < 512) {
    const { pos, dist } = queue[head++];
    const [x, y, z] = pos;
    const pwr = Math.max(0, 15 - dist);
    if (dist > 0 || !samePos(pos, startPos)) {
      wireCount++;
      if (dist > 15) {
        deadWireCount++;
        cells.push({ pos: [x, y, z], role: 'dead', power: 0 });
      } else {
        if (pwr < minPower) minPower = pwr;
        cells.push({ pos: [x, y, z], role: 'wire', power: pwr });
      }
    } else {
      wireCount++;
    }

    const aboveBlk = state.blockByPos.get(posStr([x, y + 1, z]));
    const blockedUp = isSolidOpaqueForWire(aboveBlk);

    for (const [dx, dz] of dirs4) {
      const nx = x + dx, nz = z + dz;
      const flatKey = `${nx},${y},${nz}`;
      const flatBlk = state.blockByPos.get(flatKey);
      if (isDust(flatBlk)) {
        seedDust([nx, y, nz], dist + 1);
      } else if (flatBlk && NET_RELAY_TYPES.has(flatBlk.type)) {
        if (!relaySet.has(flatKey)) {
          relaySet.add(flatKey);
          relays.push({ pos: [nx, y, nz], type: flatBlk.type, dist: dist + 1 });
          cells.push({ pos: [nx, y, nz], role: 'relay' });
        }
      } else if (isNetSinkBlock(flatBlk)) {
        if (!sinkSet.has(flatKey)) {
          sinkSet.add(flatKey);
          sinks.push({ pos: [nx, y, nz], type: flatBlk.type, dist: dist + 1 });
          cells.push({ pos: [nx, y, nz], role: 'sink' });
        }
      }
      // Step up 1 block (unless ceiling above current dust blocks it)
      if (!blockedUp) {
        const upKey = `${nx},${y + 1},${nz}`;
        if (isDust(state.blockByPos.get(upKey))) seedDust([nx, y + 1, nz], dist + 1);
      }
      // Step down 1 block (unless opaque block at neighbor level blocks connection)
      if (!isSolidOpaqueForWire(flatBlk)) {
        const dnKey = `${nx},${y - 1},${nz}`;
        if (isDust(state.blockByPos.get(dnKey))) seedDust([nx, y - 1, nz], dist + 1);
      }
    }
    // Check block directly beneath wire for downstream sinks
    const belowKey = `${x},${y - 1},${z}`;
    const belowBlk = state.blockByPos.get(belowKey);
    if (isNetSinkBlock(belowBlk) && !sinkSet.has(belowKey)) {
      sinkSet.add(belowKey);
      sinks.push({ pos: [x, y - 1, z], type: belowBlk.type, dist });
      cells.push({ pos: [x, y - 1, z], role: 'sink' });
    }
  }

  state.redstoneNetActive = true;
  state.renderer?.setRedstoneNetOverlay(cells);

  const result = {
    origin: [...startPos],
    originType: startBlk.type,
    wireCount,
    minPower: wireCount > 0 ? minPower : 0,
    deadWireCount,
    relays,
    sinks,
    cellCount: cells.length,
  };

  const box = $('redstoneNetSummary');
  if (box) {
    box.hidden = false;
    box.replaceChildren(
      h('div', { class: 'net-trace-head' },
        h('span', { class: 'mono' }, `Signal Net @ (${fmtPos(startPos)})`),
        h('button', { type: 'button', class: 'sm', onclick: () => clearRedstoneNet() }, 'Clear')),
      h('div', { class: 'net-trace-stats mono' },
        h('span', {}, `${wireCount} wire`),
        h('span', {}, `SS 15→${result.minPower}`),
        h('span', {}, `${relays.length} relay${relays.length === 1 ? '' : 's'}`),
        h('span', {}, `${sinks.length} sink${sinks.length === 1 ? '' : 's'}`)),
      deadWireCount > 0
        ? h('div', { class: 'net-trace-warn mono' }, `Dead wire warning: ${deadWireCount} segment${deadWireCount === 1 ? '' : 's'} beyond 15-block reach!`)
        : null,
      sinks.length
        ? h('div', { class: 'hint mono' }, `Sinks: ${sinks.slice(0, 6).map((s) => `${getBlockLabel(s.type)} (${fmtPos(s.pos)})`).join(', ')}${sinks.length > 6 ? ' ...' : ''}`)
        : null,
    );
  }
  toast(`Traced net: ${wireCount} wire, ${sinks.length} sink${sinks.length === 1 ? '' : 's'}${deadWireCount ? ` (${deadWireCount} dead >15!)` : ''}`);
  return result;
}

function blockDiffFingerprint(b) {
  if (!b) return '';
  const p = b.props ? Object.entries(b.props).sort((a, c) => a[0].localeCompare(c[0])).map(([k, v]) => `${k}=${v}`).join(',') : '';
  return `${b.type}|${b.kind || ''}|${b.power ?? ''}|${b.powered ? 1 : 0}|${b.signal ?? ''}|${b.open ? 1 : 0}|${b.extended ? 1 : 0}|${b.lit ? 1 : 0}|${b.facing || ''}|${b.age ?? ''}|${b.hatch ?? ''}|${b.eye ? 1 : 0}|${b.delay ?? ''}|${b.mode || ''}|${b.output ?? ''}|${p}`;
}

function refreshTickDiffOverlay() {
  const pin = state.tickDiffPin;
  if (!pin || !state.renderer) return null;
  const added = [];
  const removed = [];
  const modified = [];
  const cur = state.blockByPos;
  const base = pin.blocks;

  for (const [k, blk] of cur.entries()) {
    if (!blk || blk.type === 'air') continue;
    const prev = base.get(k);
    if (!prev || prev.type === 'air') {
      added.push({ pos: [...blk.pos], after: blk, block: blk });
    } else if (blockDiffFingerprint(prev) !== blockDiffFingerprint(blk)) {
      modified.push({ pos: [...blk.pos], before: prev, after: blk, next: blk });
    }
  }
  for (const [k, prev] of base.entries()) {
    if (!prev || prev.type === 'air') continue;
    const blk = cur.get(k);
    if (!blk || blk.type === 'air') {
      removed.push({ pos: [...prev.pos], before: prev, block: prev });
    }
  }

  state.renderer.setSchematicDiffOverlay({ added, removed, modified });
  const btn = $('btnPinTickDiff');
  if (btn) {
    const lbl = btn.querySelector('.lbl');
    const total = added.length + removed.length + modified.length;
    if (lbl) lbl.textContent = total ? `vs GT ${pin.gt} (${total})` : `Diff vs GT ${pin.gt}`;
    btn.title = `Tick-Delta Diff vs GT ${pin.gt}: +${added.length} added, -${removed.length} removed, ~${modified.length} changed (click to unpin)`;
  }
  return { pinnedGt: pin.gt, currentGt: state.tlState?.gt ?? 0, added: added.length, removed: removed.length, modified: modified.length };
}

function pinTickDiff() {
  const gt = state.tlState?.gt ?? 0;
  const snap = new Map();
  for (const [k, b] of state.blockByPos.entries()) {
    if (b && b.type !== 'air') snap.set(k, structuredClone(b));
  }
  state.tickDiffPin = { gt, blocks: snap };
  const btn = $('btnPinTickDiff');
  if (btn) {
    btn.setAttribute('aria-pressed', 'true');
    const lbl = btn.querySelector('.lbl');
    if (lbl) lbl.textContent = `Diff vs GT ${gt}`;
  }
  const summary = refreshTickDiffOverlay();
  toast(`Pinned GT ${gt} for live 3D tick-delta ghost diff`);
  return summary;
}

function clearTickDiff(silent = false) {
  const wasActive = !!state.tickDiffPin;
  state.tickDiffPin = null;
  const btn = $('btnPinTickDiff');
  if (btn) {
    btn.setAttribute('aria-pressed', 'false');
    const lbl = btn.querySelector('.lbl');
    if (lbl) lbl.textContent = 'Pin GT';
    btn.title = 'Pin current GT and highlight blocks added, removed, or changed at any other tick in 3D';
  }
  if (wasActive) {
    if (state.schematicDiff && state.abCompare?.overlayVisible) {
      state.renderer?.setSchematicDiffOverlay({ ...state.schematicDiff, filter: state.diffFilter });
    } else {
      state.renderer?.setSchematicDiffOverlay({});
    }
    if (!silent) toast('Cleared GT tick-delta diff');
  }
}

function getChunkFootprint() {
  const blocks = getBlocksArray();
  let minX = Infinity, maxX = -Infinity, minZ = Infinity, maxZ = -Infinity;
  for (let i = 0; i < blocks.length; i++) {
    const b = blocks[i];
    if (!b || b.type === 'air' || !b.pos) continue;
    const [x, , z] = b.pos;
    if (x < minX) minX = x; if (x > maxX) maxX = x;
    if (z < minZ) minZ = z; if (z > maxZ) maxZ = z;
  }
  if (!Number.isFinite(minX)) {
    return { minX: 0, maxX: 0, minZ: 0, maxZ: 0, minCx: 0, maxCx: 0, minCz: 0, maxCz: 0, spanX: 0, spanZ: 0, spanLabel: '0x0', xCrossings: 0, zCrossings: 0, totalCrossings: 0, offsetToOrigin: [0, 0] };
  }
  const minCx = Math.floor(minX / 16), maxCx = Math.floor(maxX / 16);
  const minCz = Math.floor(minZ / 16), maxCz = Math.floor(maxZ / 16);
  const spanX = maxCx - minCx + 1;
  const spanZ = maxCz - minCz + 1;
  let xCrossings = 0;
  let zCrossings = 0;
  for (const [k, b] of state.blockByPos.entries()) {
    if (!b || b.type === 'air') continue;
    const [x, y, z] = b.pos;
    if (((x % 16) + 16) % 16 === 15 && state.blockByPos.has(`${x + 1},${y},${z}`)) xCrossings++;
    if (((z % 16) + 16) % 16 === 15 && state.blockByPos.has(`${x},${y},${z + 1}`)) zCrossings++;
  }
  return {
    minX, maxX, minZ, maxZ,
    minCx, maxCx, minCz, maxCz,
    spanX, spanZ,
    spanLabel: `${spanX}x${spanZ}`,
    xCrossings, zCrossings,
    totalCrossings: xCrossings + zCrossings,
    offsetToOrigin: [-minX, -minZ],
  };
}

function updateChunkFootprintUi() {
  const el = $('chunkFootprintSummary');
  if (!el) return;
  const fp = getChunkFootprint();
  el.textContent = `Span ${fp.spanX}×${fp.spanZ} · ${fp.totalCrossings} crossing${fp.totalCrossings === 1 ? '' : 's'} (X:${fp.xCrossings} Z:${fp.zCrossings})`;
  el.title = `Chunks X[${fp.minCx}..${fp.maxCx}] Z[${fp.minCz}..${fp.maxCz}] · Bounds X[${fp.minX}..${fp.maxX}] Z[${fp.minZ}..${fp.maxZ}]`;
}

function nudgeBuildFootprint(dx, dz, label = null) {
  dx = Math.trunc(Number(dx) || 0);
  dz = Math.trunc(Number(dz) || 0);
  if (!dx && !dz) return getChunkFootprint();
  const live = getCurrentLiveCircuit();
  if (!live) return null;
  const shiftPos = (p) => [p[0] + dx, p[1], p[2] + dz];
  const shiftEnt = (e) => {
    const out = { ...e, ...mapEntityPositions(e, shiftPos, shiftPos), pos: shiftPos(e.pos) };
    if (Array.isArray(e.passengers) && e.passengers.length) {
      out.passengers = e.passengers.map(shiftEnt);
    }
    return out;
  };
  const nextCirc = {
    ...structuredClone(live),
    blocks: (live.blocks || []).map((b) => ({ ...structuredClone(b), pos: [b.pos[0] + dx, b.pos[1], b.pos[2] + dz] })),
    inputs: (live.inputs || []).map((p) => ({ ...structuredClone(p), pos: [p.pos[0] + dx, p.pos[1], p.pos[2] + dz] })),
    outputs: (live.outputs || []).map((p) => ({ ...structuredClone(p), pos: [p.pos[0] + dx, p.pos[1], p.pos[2] + dz] })),
  };
  if (Array.isArray(live.inventories)) {
    nextCirc.inventories = live.inventories.map((iv) => ({ ...structuredClone(iv), pos: [iv.pos[0] + dx, iv.pos[1], iv.pos[2] + dz] }));
  }
  if (Array.isArray(live.entities)) {
    nextCirc.entities = live.entities.map(shiftEnt);
  }
  if (Array.isArray(live.pending_block_ticks)) {
    nextCirc.pending_block_ticks = live.pending_block_ticks.map((t) => ({ ...structuredClone(t), pos: [t.pos[0] + dx, t.pos[1], t.pos[2] + dz] }));
  }
  if (Array.isArray(live.pending_fluid_ticks)) {
    nextCirc.pending_fluid_ticks = live.pending_fluid_ticks.map((t) => ({ ...structuredClone(t), pos: [t.pos[0] + dx, t.pos[1], t.pos[2] + dz] }));
  }
  if (Array.isArray(live.waterlogged)) {
    nextCirc.waterlogged = live.waterlogged.map((p) => (Array.isArray(p) ? [p[0] + dx, p[1], p[2] + dz] : structuredClone(p)));
  }
  openCircuit(nextCirc, { resetCamera: false, preserveLightOverlay: state.lightOverlayActive });
  const fp = getChunkFootprint();
  updateChunkFootprintUi();
  updateSlimeChunkOracleUI();
  toast(label || `Shifted build by (${dx >= 0 ? '+' : ''}${dx}, ${dz >= 0 ? '+' : ''}${dz}) -> ${fp.spanLabel}, ${fp.totalCrossings} crossings`);
  return fp;
}

function snapToChunkOrigin() {
  const fp = getChunkFootprint();
  const [dx, dz] = fp.offsetToOrigin;
  if (dx === 0 && dz === 0) {
    toast(`Already snapped to chunk (0,0) · ${fp.spanLabel} (${fp.totalCrossings} crossings)`);
    return fp;
  }
  return nudgeBuildFootprint(dx, dz, `Snapped build to Chunk (0,0) (${dx >= 0 ? '+' : ''}${dx}, ${dz >= 0 ? '+' : ''}${dz})`);
}

function cropCircuitToNonAirBounds() {
  const live = getCurrentLiveCircuit();
  if (!live) return null;
  const nonAir = (live.blocks || []).filter((b) => b?.pos && b.type && b.type !== 'air');
  if (!nonAir.length) {
    toast('Circuit has no non-air blocks to crop.');
    return null;
  }
  let minX = Infinity, minY = Infinity, minZ = Infinity;
  let maxX = -Infinity, maxY = -Infinity, maxZ = -Infinity;
  for (let i = 0; i < nonAir.length; i++) {
    const [x, y, z] = nonAir[i].pos;
    if (x < minX) minX = x; if (x > maxX) maxX = x;
    if (y < minY) minY = y; if (y > maxY) maxY = y;
    if (z < minZ) minZ = z; if (z > maxZ) maxZ = z;
  }
  const dx = -minX, dy = -minY, dz = -minZ;
  const shiftPos = (p) => [p[0] + dx, p[1] + dy, p[2] + dz];
  const shiftEnt = (e) => {
    const out = { ...structuredClone(e), ...mapEntityPositions(e, shiftPos, shiftPos), pos: shiftPos(e.pos) };
    if (Array.isArray(e.passengers) && e.passengers.length) out.passengers = e.passengers.map(shiftEnt);
    return out;
  };
  const nextCirc = {
    ...structuredClone(live),
    blocks: nonAir.map((b) => ({ ...structuredClone(b), pos: shiftPos(b.pos) })),
    inputs: (live.inputs || []).map((p) => ({ ...structuredClone(p), pos: shiftPos(p.pos) })),
    outputs: (live.outputs || []).map((p) => ({ ...structuredClone(p), pos: shiftPos(p.pos) })),
  };
  if (Array.isArray(live.inventories)) {
    nextCirc.inventories = live.inventories.map((iv) => ({ ...structuredClone(iv), pos: shiftPos(iv.pos) }));
  }
  if (Array.isArray(live.entities)) {
    nextCirc.entities = live.entities.map(shiftEnt);
  }
  if (Array.isArray(live.pending_block_ticks)) {
    nextCirc.pending_block_ticks = live.pending_block_ticks.map((t) => ({ ...structuredClone(t), pos: shiftPos(t.pos) }));
  }
  if (Array.isArray(live.pending_fluid_ticks)) {
    nextCirc.pending_fluid_ticks = live.pending_fluid_ticks.map((t) => ({ ...structuredClone(t), pos: shiftPos(t.pos) }));
  }
  if (Array.isArray(live.waterlogged)) {
    nextCirc.waterlogged = live.waterlogged.map((p) => (Array.isArray(p) ? shiftPos(p) : structuredClone(p)));
  }
  openCircuit(nextCirc, { resetCamera: true, preserveLightOverlay: state.lightOverlayActive });
  const dims = `${maxX - minX + 1}x${maxY - minY + 1}x${maxZ - minZ + 1}`;
  toast(`Cropped to non-air bounds (${dims}, ${plural(nextCirc.blocks.length, 'block')})`);
  return nextCirc;
}

function rotateCircuit90CW() {
  const live = getCurrentLiveCircuit();
  if (!live) return null;
  const nonAir = (live.blocks || []).filter((b) => b?.pos && b.type && b.type !== 'air');
  if (!nonAir.length) return toast('No blocks to rotate.');
  let minX = Infinity, maxX = -Infinity, minZ = Infinity, maxZ = -Infinity;
  for (let i = 0; i < nonAir.length; i++) {
    const [x, , z] = nonAir[i].pos;
    if (x < minX) minX = x; if (x > maxX) maxX = x;
    if (z < minZ) minZ = z; if (z > maxZ) maxZ = z;
  }
  const sz = maxZ - minZ + 1;
  const rotIntPos = (p) => [minX + (sz - 1 - (p[2] - minZ)), p[1], minZ + (p[0] - minX)];
  const rotFloatPos = (p) => [minX + (sz - (p[2] - minZ)), p[1], minZ + (p[0] - minX)];
  const rotEnt = (e) => {
    const out = { ...transformBlockOrientation(e, 'rotY'), ...mapEntityPositions(e, rotIntPos, rotFloatPos), pos: rotFloatPos(e.pos) };
    if (typeof out.yaw === 'number') out.yaw = ((out.yaw + 90) % 360 + 360) % 360;
    if (Array.isArray(e.vel) && e.vel.length >= 3) out.vel = [-e.vel[2], e.vel[1], e.vel[0]];
    if (Array.isArray(e.passengers) && e.passengers.length) out.passengers = e.passengers.map(rotEnt);
    return out;
  };
  const nextCirc = {
    ...structuredClone(live),
    blocks: nonAir.map((b) => {
      const tb = transformBlockOrientation(b, 'rotY');
      tb.pos = rotIntPos(b.pos);
      return tb;
    }),
    inputs: (live.inputs || []).map((p) => ({ ...structuredClone(p), pos: rotIntPos(p.pos) })),
    outputs: (live.outputs || []).map((p) => ({ ...structuredClone(p), pos: rotIntPos(p.pos) })),
  };
  if (Array.isArray(live.inventories)) {
    nextCirc.inventories = live.inventories.map((iv) => ({ ...structuredClone(iv), pos: rotIntPos(iv.pos) }));
  }
  if (Array.isArray(live.entities)) {
    nextCirc.entities = live.entities.map(rotEnt);
  }
  if (Array.isArray(live.pending_block_ticks)) {
    nextCirc.pending_block_ticks = live.pending_block_ticks.map((t) => ({ ...structuredClone(t), pos: rotIntPos(t.pos) }));
  }
  if (Array.isArray(live.pending_fluid_ticks)) {
    nextCirc.pending_fluid_ticks = live.pending_fluid_ticks.map((t) => ({ ...structuredClone(t), pos: rotIntPos(t.pos) }));
  }
  if (Array.isArray(live.waterlogged)) {
    nextCirc.waterlogged = live.waterlogged.map((p) => (Array.isArray(p) ? rotIntPos(p) : structuredClone(p)));
  }
  openCircuit(nextCirc, { resetCamera: false, preserveLightOverlay: state.lightOverlayActive });
  toast(`Rotated entire circuit 90 deg CW (${plural(nextCirc.blocks.length, 'block')})`);
  return nextCirc;
}

function mirrorCircuitAxis(axis = 'x') {
  const ax = axis === 'z' ? 'z' : 'x';
  const live = getCurrentLiveCircuit();
  if (!live) return null;
  const nonAir = (live.blocks || []).filter((b) => b?.pos && b.type && b.type !== 'air');
  if (!nonAir.length) return toast('No blocks to mirror.');
  let minX = Infinity, maxX = -Infinity, minZ = Infinity, maxZ = -Infinity;
  for (let i = 0; i < nonAir.length; i++) {
    const [x, , z] = nonAir[i].pos;
    if (x < minX) minX = x; if (x > maxX) maxX = x;
    if (z < minZ) minZ = z; if (z > maxZ) maxZ = z;
  }
  const mode = ax === 'x' ? 'mirrorX' : 'mirrorZ';
  const mirIntPos = (p) => [
    ax === 'x' ? (minX + maxX - p[0]) : p[0],
    p[1],
    ax === 'z' ? (minZ + maxZ - p[2]) : p[2],
  ];
  const mirFloatPos = (p) => [
    ax === 'x' ? (minX + maxX + 1 - p[0]) : p[0],
    p[1],
    ax === 'z' ? (minZ + maxZ + 1 - p[2]) : p[2],
  ];
  const mirEnt = (e) => {
    const out = { ...transformBlockOrientation(e, mode), ...mapEntityPositions(e, mirIntPos, mirFloatPos), pos: mirFloatPos(e.pos) };
    if (typeof out.yaw === 'number') {
      out.yaw = ax === 'x' ? (((-out.yaw) % 360) + 360) % 360 : (((180 - out.yaw) % 360) + 360) % 360;
    }
    if (Array.isArray(e.vel) && e.vel.length >= 3) {
      out.vel = [ax === 'x' ? -e.vel[0] : e.vel[0], e.vel[1], ax === 'z' ? -e.vel[2] : e.vel[2]];
    }
    if (Array.isArray(e.passengers) && e.passengers.length) out.passengers = e.passengers.map(mirEnt);
    return out;
  };
  const nextCirc = {
    ...structuredClone(live),
    blocks: nonAir.map((b) => {
      const tb = transformBlockOrientation(b, mode);
      tb.pos = mirIntPos(b.pos);
      return tb;
    }),
    inputs: (live.inputs || []).map((p) => ({ ...structuredClone(p), pos: mirIntPos(p.pos) })),
    outputs: (live.outputs || []).map((p) => ({ ...structuredClone(p), pos: mirIntPos(p.pos) })),
  };
  if (Array.isArray(live.inventories)) {
    nextCirc.inventories = live.inventories.map((iv) => ({ ...structuredClone(iv), pos: mirIntPos(iv.pos) }));
  }
  if (Array.isArray(live.entities)) {
    nextCirc.entities = live.entities.map(mirEnt);
  }
  if (Array.isArray(live.pending_block_ticks)) {
    nextCirc.pending_block_ticks = live.pending_block_ticks.map((t) => ({ ...structuredClone(t), pos: mirIntPos(t.pos) }));
  }
  if (Array.isArray(live.pending_fluid_ticks)) {
    nextCirc.pending_fluid_ticks = live.pending_fluid_ticks.map((t) => ({ ...structuredClone(t), pos: mirIntPos(t.pos) }));
  }
  if (Array.isArray(live.waterlogged)) {
    nextCirc.waterlogged = live.waterlogged.map((p) => (Array.isArray(p) ? mirIntPos(p) : structuredClone(p)));
  }
  openCircuit(nextCirc, { resetCamera: false, preserveLightOverlay: state.lightOverlayActive });
  toast(`Mirrored entire circuit across ${ax.toUpperCase()} (${plural(nextCirc.blocks.length, 'block')})`);
  return nextCirc;
}

// --- Layer-by-Layer Survival Build Guide & Material List (BOM) ---
function bomStackSizeForBlock(key) {
  const s = String(key || '').toLowerCase().replace(/^minecraft:/, '');
  if (!s) return 64;
  if (
    s === 'shulker_box' || s.endsWith('_shulker_box') || s.endsWith('_bed') || s === 'cake' ||
    s === 'saddle' || s.includes('minecart') || s.endsWith('_boat') || s.includes('potion')
  ) return 1;
  if (
    s.endsWith('_sign') || s.endsWith('_wall_sign') || s.endsWith('_hanging_sign') ||
    s.endsWith('_banner') || s.endsWith('_wall_banner') || s === 'armor_stand' ||
    s === 'ender_pearl' || s === 'snowball' || s === 'egg' || s === 'honey_bottle' || s.endsWith('_bucket')
  ) return 16;
  return 64;
}

function formatMinecraftStacks(count, stackSize = 64) {
  const n = Math.max(0, Math.floor(Number(count) || 0));
  const ms = (stackSize === 1 || stackSize === 16) ? stackSize : 64;
  if (ms === 1) return `${n} (×1)`;
  if (n < ms) return ms === 16 ? `${n} (/16)` : String(n);
  const stacks = Math.floor(n / ms);
  const rem = n % ms;
  return rem > 0 ? `${stacks}×${ms} + ${rem}` : `${stacks}×${ms}`;
}

function syncLayerGuideUi() {
  const lg = state.layerGuide;
  const toggleBtn = $('btnLayerGuideToggle');
  const valEl = $('layerGuideVal');
  const pill = $('layerGuidePill');
  const pillTxt = $('layerGuidePillText');
  if (toggleBtn) {
    toggleBtn.setAttribute('aria-pressed', String(lg.active));
    toggleBtn.textContent = lg.active ? 'Exit' : 'Enable';
  }
  if (valEl) {
    valEl.textContent = lg.active ? `Y = ${lg.y} / ${lg.maxY}` : 'All layers';
  }
  if (pill) pill.hidden = !lg.active;
  if (pillTxt && lg.active) {
    pillTxt.textContent = `Y = ${lg.y} / ${lg.maxY}`;
  }
}

function setLayerGuideActive(active, targetY = null) {
  const lg = state.layerGuide;
  lg.active = !!active;
  if (lg.active) {
    const blocks = getBlocksArray();
    if (blocks.length) {
      let minY = Infinity, maxY = -Infinity;
      for (let i = 0; i < blocks.length; i++) {
        const y = blocks[i].pos[1];
        if (y < minY) minY = y;
        if (y > maxY) maxY = y;
      }
      lg.minY = minY;
      lg.maxY = maxY;
    }
    const y = targetY !== null && targetY !== undefined
      ? Math.max(lg.minY, Math.min(lg.maxY, targetY))
      : Math.max(lg.minY, Math.min(lg.maxY, lg.y));
    lg.y = y;
    const ghostY = (lg.ghostPrev && y > lg.minY) ? y - 1 : null;
    if ($('cutMinY')) { $('cutMinY').value = String(ghostY !== null ? ghostY : y); $('cutMinYVal').textContent = String(ghostY !== null ? ghostY : y); }
    if ($('cutMaxY')) { $('cutMaxY').value = String(y); $('cutMaxYVal').textContent = String(y); }
    state.renderer?.setXray({
      minY: ghostY !== null ? ghostY : y,
      maxY: y,
      ghostY,
      ghostOpacity: 0.25,
    });
    // Auto-switch BOM scope to current layer when stepping layers
    state.bomScope = 'layer';
    if ($('bomScopeGroup')) {
      setPressed($('bomScopeGroup').querySelectorAll('button'), (b) => b.dataset.scope === 'layer');
    }
  } else {
    state.bomHighlightKey = null;
    state.renderer?.setBomHighlights([]);
    if ($('cutMinY')) { $('cutMinY').value = $('cutMinY').min; $('cutMinYVal').textContent = $('cutMinY').min; }
    if ($('cutMaxY')) { $('cutMaxY').value = $('cutMaxY').max; $('cutMaxYVal').textContent = 'All'; }
    state.renderer?.setXray({
      minY: -Infinity,
      maxY: Infinity,
      ghostY: null,
    });
  }
  syncLayerGuideUi();
  renderMaterialListBom();
}

function stepLayerGuide(delta) {
  const lg = state.layerGuide;
  if (!lg.active) {
    setLayerGuideActive(true, delta < 0 ? lg.maxY : lg.minY);
    toast(`Layer guide: Y = ${lg.y} / ${lg.maxY}`);
    return;
  }
  const nextY = Math.max(lg.minY, Math.min(lg.maxY, lg.y + delta));
  setLayerGuideActive(true, nextY);
  toast(`Layer Y = ${lg.y} / ${lg.maxY}`, 1500);
}

function getBomBlockKey(b) {
  const mcId = b?.props?._mc_id || b?._mc_id;
  if (mcId) return mcId;
  if (b.type === 'container' && b.kind) return b.kind;
  if (b.type === 'solid') return 'smooth_stone';
  return b.type || 'air';
}

function computeBomEntries() {
  const blocks = getBlocksArray();
  const explicitY = state.bomLayerY !== 'all' && Number.isFinite(Number(state.bomLayerY)) ? Number(state.bomLayerY) : null;
  const filterLayer = explicitY !== null || (state.bomScope === 'layer' && state.layerGuide.active);
  const targetY = explicitY !== null ? explicitY : state.layerGuide.y;
  const counts = new Map();
  const uniqueYs = new Set();
  let totalBlocks = 0;
  for (let i = 0; i < blocks.length; i++) {
    const b = blocks[i];
    if (!b || b.type === 'air' || b.type === 'piston_head' || b.type === 'moving_piston') continue;
    uniqueYs.add(b.pos[1]);
    if (filterLayer && b.pos[1] !== targetY) continue;
    const key = getBomBlockKey(b);
    let rec = counts.get(key);
    if (!rec) {
      rec = { key, label: getBlockLabel(key), stackSize: bomStackSizeForBlock(key), count: 0, positions: [] };
      counts.set(key, rec);
    }
    rec.count++;
    rec.positions.push(b.pos);
    totalBlocks++;
  }
  const list = Array.from(counts.values()).sort((a, b) => b.count - a.count || a.label.localeCompare(b.label));
  let totalStacks = 0;
  for (const item of list) totalStacks += Math.ceil(item.count / item.stackSize);
  const shulkers = Math.ceil(totalStacks / 27);
  const yLayers = Array.from(uniqueYs).sort((a, b) => a - b);
  return { list, totalBlocks, totalStacks, shulkers, filterLayer, targetY, yLayers };
}

function renderMaterialListBom() {
  const listEl = $('bomList');
  const sumEl = $('bomSummary');
  if (!listEl || !sumEl) return;
  const { list, totalBlocks, totalStacks, shulkers, filterLayer, targetY, yLayers } = computeBomEntries();
  const ySel = $('bomLayerFilter');
  if (ySel) {
    const sig = yLayers.join(',');
    if (ySel.dataset.ysig !== sig) {
      ySel.dataset.ysig = sig;
      ySel.replaceChildren(
        h('option', { value: 'all' }, 'All Y'),
        ...yLayers.map((y) => h('option', { value: String(y) }, `Y=${y}`)),
      );
      if (state.bomLayerY !== 'all' && !yLayers.includes(Number(state.bomLayerY))) {
        state.bomLayerY = 'all';
      }
      ySel.value = String(state.bomLayerY);
    }
  }
  const scopeTxt = filterLayer ? `Layer Y=${targetY}` : 'Total';
  sumEl.textContent = `${scopeTxt}: ${totalBlocks.toLocaleString()} blocks · ${totalStacks} stack${totalStacks === 1 ? '' : 's'} · ${shulkers} shulker${shulkers === 1 ? '' : 's'}`;
  if (!list.length) {
    listEl.replaceChildren(hint('No blocks in this slice.'));
    return;
  }
  // Keep highlight in sync if active
  if (state.bomHighlightKey) {
    const found = list.find((r) => r.key === state.bomHighlightKey);
    state.renderer?.setBomHighlights(found ? found.positions : []);
    if (!found) state.bomHighlightKey = null;
  }
  listEl.replaceChildren(...list.map((item) => {
    const active = state.bomHighlightKey === item.key;
    return h('button', {
      class: 'bom-row',
      'aria-pressed': String(active),
      title: `Click to highlight all ${item.count} ${item.label} blocks in 3D (stack size ${item.stackSize})`,
      onclick: () => {
        if (state.bomHighlightKey === item.key) {
          state.bomHighlightKey = null;
          state.renderer?.setBomHighlights([]);
        } else {
          state.bomHighlightKey = item.key;
          state.renderer?.setBomHighlights(item.positions);
          toast(`Highlighted ${item.count} × ${item.label}`, 1800);
        }
        renderMaterialListBom();
      },
    },
      h('span', { class: 'bom-name' }, item.label),
      h('span', { class: 'bom-qty mono' }, formatMinecraftStacks(item.count, item.stackSize)));
  }));
}

async function copyBomMarkdown() {
  const { list, totalBlocks, totalStacks, shulkers, filterLayer, targetY } = computeBomEntries();
  if (!list.length) return toast('No blocks to copy.');
  const title = `${formatTemplateName(state.circuit?.name)} — ${filterLayer ? `Layer Y=${targetY}` : 'Full Build'} BOM`;
  const md = [
    `### ${title}`,
    `Total: **${totalBlocks.toLocaleString()} blocks** (${totalStacks} stacks, ${shulkers} shulker box${shulkers === 1 ? '' : 'es'})`,
    '',
    '| Material | Count | Stack Size | Stacks |',
    '|---|---:|---:|---:|',
    ...list.map((r) => `| ${r.label} | ${r.count} | ${r.stackSize} | ${formatMinecraftStacks(r.count, r.stackSize)} |`),
  ].join('\n');
  try {
    await navigator.clipboard.writeText(md);
    toast(`Copied Markdown BOM (${list.length} materials)`);
  } catch {
    toast('Clipboard unavailable in this browser context');
  }
}

function onBlockClick3D(blk, adjPos, normal) {
  if (state.tool === 'measure') {
    handleMeasureClick(blk.pos);
    return;
  }
  if (state.tool === 'select') {
    handleRegionClick(blk.pos);
    return;
  }
  updateInspector(blk.pos);

  if (state.tool === 'causal') {
    traceCausalAt(blk.pos);
    return;
  }
  if (state.tool === 'erase') {
    const prevBlk = state.blockByPos.get(posStr(blk.pos)) || blk;
    recordBuildUndo(blk.pos, prevBlk, { type: 'air' });
    pruneCircuitPortsAt(blk.pos);
    applyTimelineAction({ type: 'set_block', pos: blk.pos, block: { type: 'air' } });
    return;
  }
  if (state.tool === 'place') {
    const kind = state.hotbar[state.slot];
    const nextBlk = makePaletteBlock(kind, normal, adjPos);
    const prevBlk = state.blockByPos.get(posStr(adjPos)) || null;
    recordBuildUndo(adjPos, prevBlk, nextBlk);
    applyTimelineAction({ type: 'set_block', pos: adjPos, block: nextBlk });
    return;
  }

  // Interact mode — authentic Minecraft block interactions!
  if (blk.type === 'lever' || blk.type === 'button') {
    toggleInteractiveBlock(blk);
  } else if (blk.type === 'repeater') {
    const nextDelay = ((blk.delay || 1) % 4) + 1;
    applyTimelineAction({ type: 'set_block', pos: blk.pos, block: { ...blk, delay: nextDelay } });
    toast(`Repeater delay: ${nextDelay} redstone tick${nextDelay > 1 ? 's' : ''}`);
  } else if (blk.type === 'comparator') {
    const nextMode = blk.mode === 'subtract' ? 'compare' : 'subtract';
    applyTimelineAction({ type: 'set_block', pos: blk.pos, block: { ...blk, mode: nextMode } });
    toast(`Comparator mode: ${nextMode === 'subtract' ? 'Subtract' : 'Compare'}`);
  } else if (blk.type === 'daylight_detector') {
    const nextInv = !isDaylightInverted(blk);
    applyTimelineAction({ type: 'set_block', pos: blk.pos, block: { ...blk, ...daylightPatch(blk, nextInv) } });
    toast(`Daylight Detector: ${nextInv ? 'Inverted (Night)' : 'Day'} mode`);
  } else if (
    blk.type === 'trapdoor' || blk.type?.endsWith('_trapdoor') ||
    blk.type === 'iron_door' || blk.type === 'oak_door' || blk.type?.endsWith('_door') ||
    blk.type === 'oak_fence_gate' || blk.type?.endsWith('_fence_gate')
  ) {
    toggleOpenableBlock(blk);
  } else if (blk.type === 'bell') {
    ringBell(blk.pos);
  } else if (isShulkerBox(blk)) {
    toggleShulkerLid(blk);
  } else if (isLecternBlock(blk)) {
    const nextSig = ((blk.signal | 0) % 15) + 1;
    const port = (state.circuit.inputs || []).find((p) => samePos(p.pos, blk.pos));
    if (port) applyTimelineAction({ type: 'set_input', port: port.name, value: nextSig });
    else {
      const nextProps = blk.props ? { ...blk.props, page: String(nextSig) } : undefined;
      applyTimelineAction({ type: 'set_block', pos: blk.pos, block: nextProps ? { ...blk, signal: nextSig, props: nextProps } : { ...blk, signal: nextSig } });
    }
    toast(`Lectern page ${nextSig}/15`);
  }
}

function onFloorPlace3D(adjPos, normal) {
  if (state.tool === 'measure') {
    handleMeasureClick(adjPos);
    return;
  }
  if (state.tool === 'select') {
    handleRegionClick(adjPos);
    return;
  }
  if (state.tool !== 'place') return;
  const kind = state.hotbar[state.slot];
  const nextBlk = makePaletteBlock(kind, normal, adjPos);
  const prevBlk = state.blockByPos.get(posStr(adjPos)) || null;
  recordBuildUndo(adjPos, prevBlk, nextBlk);
  applyTimelineAction({ type: 'set_block', pos: adjPos, block: nextBlk });
}

function pickKindOf(blk) {
  if (blk.type === 'solid') return 'smooth_stone';
  if (state.cosmetics.get(posStr(blk.pos))?.mcId) return state.cosmetics.get(posStr(blk.pos)).mcId;
  return blk.type === 'container' && blk.kind ? blk.kind : blk.type;
}

function onPickBlock3D(blk) {
  if (!blk) return;
  const kind = pickKindOf(blk);
  if (kind && kind !== 'air') {
    pickBlock(kind);
    toast(`Picked ${getBlockLabel(kind)}`);
  }
}

function onLongPressBlock3D(blk) {
  if (!blk) return;
  updateInspector(blk.pos, true);
  const kind = pickKindOf(blk);
  if (kind && kind !== 'air') {
    pickBlock(kind);
    toast(`Picked & inspecting ${getBlockLabel(kind)}`);
  }
}

const DIR_OFFSETS = { north: [0, 0, -1], south: [0, 0, 1], west: [-1, 0, 0], east: [1, 0, 0] };
const OPPOSITE_FACING = { north: 'south', south: 'north', east: 'west', west: 'east' };
const WALL_LIKE_SHAPES = new Set([undefined, 'cube', 'full', 'solid']);

/** Ladders and tripwire hooks face away from the wall behind them. */
function wallHungFacing(normal, pos) {
  if (state.manualFacing && OPPOSITE_FACING[state.placeFacing]) return state.placeFacing;
  const side = Object.keys(DIR_OFFSETS).find((d) => DIR_OFFSETS[d].every((v, i) => v === Math.sign(Math.round(normal?.[i] || 0))));
  if (side) return side;
  const look = state.renderer?.getHorizontalLookFacing() || 'east';
  const isWall = (dir) => {
    const o = DIR_OFFSETS[dir];
    const b = pos && state.blockByPos.get(posStr([pos[0] + o[0], pos[1], pos[2] + o[2]]));
    return !!b && (b.type === 'solid' || (getCatalogEntry(b.type) && WALL_LIKE_SHAPES.has(getCatalogEntry(b.type).shape)));
  };
  return OPPOSITE_FACING[[look, ...CARDINAL_DIRS].find(isWall) || look];
}

function makePaletteBlock(kind, normal = [0, 1, 0], pos = null) {
  if (WALL_HUNG_KINDS.has(kind)) return { type: kind, props: { facing: wallHungFacing(normal, pos) } };
  const facing = getEffectivePlaceFacing(kind);
  const attached = ATTACHABLE_KINDS.has(kind) || kind.endsWith('_button') || kind === 'redstone_torch' ? normalToAttachment(normal) : 'down';
  if (kind === 'dust' || kind === 'redstone_wire') return { type: 'dust', power: 0 };
  if (kind === 'torch' || kind === 'redstone_torch') return { type: 'torch', attached: attached === 'up' ? 'down' : attached, lit: true };
  if (kind === 'repeater') return { type: 'repeater', facing, delay: 1, powered: false, locked: false };
  if (kind === 'comparator') return { type: 'comparator', facing, mode: 'compare', output: 0 };
  if (kind === 'lever') return { type: 'lever', attached, powered: false };
  if (kind === 'button' || kind.endsWith('_button')) return { type: 'button', attached, powered: false, wood: kind !== 'button' && !kind.includes('stone') };
  if (kind === 'lamp' || kind === 'redstone_lamp') return { type: 'lamp', lit: false };
  if (kind === 'copper_bulb') return { type: 'copper_bulb', lit: false, powered: false };
  if (kind.endsWith('_copper_bulb')) return { type: 'copper_bulb', lit: false, powered: false, props: { _mc_id: kind } };
  if (kind === 'piston' || kind === 'sticky_piston') return { type: kind, facing, extended: false };
  if (kind === 'observer') return { type: 'observer', facing, powered: false };
  if (kind === 'hopper') return { type: 'hopper', facing, items: 0, cooldown: 0, locked: false };
  if (kind === 'dropper' || kind === 'dispenser') return { type: kind, facing, triggered: false, items: 0 };
  if (kind === 'slime_block') return { type: 'slime' };
  if (kind === 'honey_block') return { type: 'honey' };
  if (['barrel', 'chest', 'copper_chest', 'furnace', 'lectern', 'composter', 'cauldron', 'crafter', 'shulker_box', 'shelf'].includes(kind)) {
    return { type: 'container', kind, signal: kind === 'lectern' ? 1 : 0 };
  }
  if (kind.endsWith('_shulker_box')) return { type: kind, props: { facing: 'up' } };
  if (kind === 'iron_door' || kind === 'oak_door') return { type: kind, open: false };
  if (kind.endsWith('_door')) return { type: kind, props: { facing, half: 'lower', open: 'false' } };
  if (kind === 'iron_trapdoor') return { type: 'iron_trapdoor', props: { facing, half: 'bottom', open: 'false' } };
  if (kind.endsWith('_trapdoor')) return { type: kind, props: { facing, half: 'bottom', open: 'false' } };
  if (kind === 'oak_fence_gate') return { type: 'oak_fence_gate', open: false };
  if (kind.endsWith('_fence_gate')) return { type: kind, props: { facing, open: 'false' } };
  if (kind.endsWith('_rail') || kind === 'rail') {
    const rk = { powered_rail: 'powered', activator_rail: 'activator', detector_rail: 'detector' }[kind] || 'normal';
    return { type: 'rail', kind: rk, axis: facing === 'north' || facing === 'south' ? 'north_south' : 'east_west', powered: false };
  }
  // Universal Minecraft 1.21.4 block placement with automatic orientation/axis/half!
  const cat = getCatalogEntry(kind);
  if (cat?.shape === 'stairs') {
    const half = normal && normal[1] < 0 ? 'top' : 'bottom';
    return { type: kind, props: { facing, half } };
  }
  if (cat?.shape === 'slab') {
    const slabType = normal && normal[1] < 0 ? 'top' : 'bottom';
    return { type: kind, props: { type: slabType } };
  }
  if (kind.endsWith('_log') || kind.endsWith('_wood') || kind.endsWith('_stem') || kind.endsWith('_pillar') || kind === 'hay_block') {
    const axis = normal && Math.abs(normal[0]) > 0 ? 'x' : (normal && Math.abs(normal[2]) > 0 ? 'z' : 'y');
    return { type: kind, props: { axis } };
  }
  if (isDirectionalBlock(kind)) {
    return { type: kind, props: { facing } };
  }
  return { type: kind };
}

// --- Tools & Hotbar ---
function setTool(tool) {
  state.tool = tool;
  setPressed(document.querySelectorAll('.tool-btn'), (btn) => btn.dataset.tool === tool);
  $('viewportWrap').dataset.tool = tool;
  updateBuildBanner();
  updateRegionBar();
  updateSelectionPill();
  updateMeasureChip();
}

function selectSlot(index) {
  state.slot = index;
  state.manualFacing = false;
  setPressed($('hotbarSlots').children, (btn) => Number(btn.dataset.slot) === index);
  setTool('place');
}

const blockIcon = (kind) => h('img', { src: renderHotbarIcon(kind), 'data-bid': kind, alt: '', draggable: 'false' });

function refreshVisibleIcons() {
  for (const img of document.querySelectorAll('img[data-bid]')) {
    img.src = renderHotbarIcon(img.dataset.bid);
  }
  const st = getAssetStatus();
  const texLbl = $('texSourceLabel');
  if (texLbl) texLbl.textContent = `Textures: ${st.source}`;
}

function renderHotbar() {
  $('hotbarSlots').replaceChildren(...state.hotbar.map((kind, i) => {
    const lbl = getBlockLabel(kind);
    return h('button', {
      class: 'slot',
      'data-slot': i,
      'data-name': lbl,
      'aria-label': `Slot ${i + 1}: ${lbl}`,
      'aria-pressed': String(i === state.slot),
      onclick: () => selectSlot(i),
    }, h('span', { class: 'key' }, i + 1), blockIcon(kind));
  }));
}

// --- Full 1,087-Block Searchable Creative Inventory Browser ---
const BROWSER_PAGE = 84;

function getBrowserEntries() {
  const catList = getBlockCatalog();
  if (catList.length) return catList;
  return BLOCK_KINDS.map((id) => ({ id, name: getBlockLabel(id), cat: 'redstone' }));
}

function makeBrowserTile(entry) {
  return h('button', {
    class: 'bb-tile',
    title: `${entry.name} (minecraft:${entry.id})`,
    'aria-label': entry.name,
    onclick: () => {
      $('blockMenu').hidePopover();
      pickBlock(entry.id);
      toast(`Equipped ${entry.name}`);
    },
  },
  h('img', { src: renderHotbarIcon(entry.id), 'data-bid': entry.id, alt: '', loading: 'lazy', draggable: 'false' }),
  h('span', {}, entry.name));
}

function appendBrowserPage() {
  const grid = $('blockBrowserGrid');
  if (!grid) return;
  const start = state.browserRenderedCount;
  if (start >= state.browserFiltered.length) return;
  const slice = state.browserFiltered.slice(start, start + BROWSER_PAGE);
  const frag = document.createDocumentFragment();
  for (const entry of slice) frag.appendChild(makeBrowserTile(entry));
  grid.appendChild(frag);
  state.browserRenderedCount = start + slice.length;
}

function renderBlockBrowser(resetScroll = true) {
  const grid = $('blockBrowserGrid');
  if (!grid) return;
  const all = getBrowserEntries();
  const q = state.browserQuery.trim().toLowerCase();
  const cat = state.browserCat;

  const filtered = all.filter((b) => {
    if (cat !== 'all' && b.cat !== cat) return false;
    if (!q) return true;
    return b.name.toLowerCase().includes(q) || b.id.includes(q);
  });

  state.browserFiltered = filtered;
  state.browserRenderedCount = 0;
  $('blockBrowserCount').textContent = `${filtered.length.toLocaleString()} / ${all.length.toLocaleString()}`;
  const st = getAssetStatus();
  const texLbl = $('texSourceLabel');
  if (texLbl) texLbl.textContent = `Textures: ${st.source}`;

  grid.replaceChildren();
  if (!filtered.length) {
    grid.appendChild(h('div', { class: 'bb-empty' }, `No blocks match "${state.browserQuery}".`));
    return;
  }
  appendBrowserPage();
  if (resetScroll) grid.scrollTop = 0;
}

/** Pick any block: jump to its slot if it is on the hotbar, otherwise swap it into the current slot. */
function pickBlock(kind) {
  const existing = state.hotbar.indexOf(kind);
  if (existing === -1) {
    state.hotbar[state.slot] = kind;
    renderHotbar();
  }
  selectSlot(existing === -1 ? state.slot : existing);
}

// --- Orientation Compass ---
const COMPASS_AXES = [
  { view: 'east', opposite: 'west', letter: 'E', name: '+X', axis: 'x', col: 0, sign: 1 },
  { view: 'west', opposite: 'east', letter: 'W', name: '-X', axis: 'x', col: 0, sign: -1 },
  { view: 'top', opposite: 'bottom', letter: 'U', name: '+Y', axis: 'y', col: 1, sign: 1 },
  { view: 'bottom', opposite: 'top', letter: 'D', name: '-Y', axis: 'y', col: 1, sign: -1 },
  { view: 'south', opposite: 'north', letter: 'S', name: '+Z', axis: 'z', col: 2, sign: 1 },
  { view: 'north', opposite: 'south', letter: 'N', name: '-Z', axis: 'z', col: 2, sign: -1 },
];
const COMPASS_CENTER = 52;
const COMPASS_ARM = 30;

function buildCompass() {
  for (const a of COMPASS_AXES) {
    const cls = `axis-${a.axis}${a.sign < 0 ? ' neg' : ''}`;
    a.line = svg('line', { class: cls, x1: COMPASS_CENTER, y1: COMPASS_CENTER });
    $('compassLines').append(a.line);
    if (a.sign > 0) {
      a.text = svg('text', { class: cls }, a.name);
      $('compassLines').append(a.text);
    }
    a.btn = h('button', {
      class: `axis-btn ${cls}`,
      title: `${a.name} (${a.letter})`,
      'aria-label': `View from ${a.view}, ${a.name}`,
      // Already looking down this axis: flip to the far side, as in other CAD viewports
      onclick: () => state.renderer?.snapView(a.depth > 0.99 ? a.opposite : a.view),
    }, a.letter);
    $('compass').append(a.btn);
  }
  $('btnViewIso').onclick = () => state.renderer?.snapView('iso');
  if ($('btnViewFrame')) $('btnViewFrame').onclick = () => state.renderer?.frameCircuit(getBlocksArray());
  updateCompass({ x: -0.2597, y: 0.2893, z: 0.0819, w: 0.9177 }); // the renderer's starting camera
}

/** Project the world axes into camera space. q is the camera's world rotation. */
function updateCompass({ x, y, z, w }) {
  const right = [1 - 2 * (y * y + z * z), 2 * (x * y + w * z), 2 * (x * z - w * y)];
  const up = [2 * (x * y - w * z), 1 - 2 * (x * x + z * z), 2 * (y * z + w * x)];
  const back = [2 * (x * z + w * y), 2 * (y * z - w * x), 1 - 2 * (x * x + y * y)];
  for (const a of COMPASS_AXES) {
    const dx = right[a.col] * a.sign;
    const dy = -up[a.col] * a.sign;
    a.depth = back[a.col] * a.sign;
    const px = COMPASS_CENTER + dx * COMPASS_ARM;
    const py = COMPASS_CENTER + dy * COMPASS_ARM;
    a.line.setAttribute('x2', px.toFixed(1));
    a.line.setAttribute('y2', py.toFixed(1));
    a.btn.style.transform = `translate(${(px - 9).toFixed(1)}px, ${(py - 9).toFixed(1)}px)`;
    a.btn.style.zIndex = String(10 + Math.round(a.depth * 9));
    a.btn.style.opacity = (0.8 + 0.2 * a.depth).toFixed(2);
    if (a.text) {
      const len = Math.hypot(dx, dy) || 1;
      a.text.setAttribute('x', (px + (dx / len) * 14).toFixed(1));
      a.text.setAttribute('y', (py + (dy / len) * 14).toFixed(1));
      a.text.style.opacity = Math.max(0, Math.min(1, (len - 0.4) / 0.25)).toFixed(2);
    }
  }
}

// --- Live Build-to-Code Decompiler ---
const CODE_EXTENSIONS = {
  pseudocode: 'txt',
  python: 'py',
  javascript: 'js',
  verilog: 'v',
  dsl: 'build.py',
};

const CODE_KEYWORDS = {
  pseudocode: new Set(['PORTS', 'BEHAVIOR', 'MECHANICS', 'NOTES', 'SIGNAL', 'FLOW', 'INPUT', 'OUTPUT', 'SET', 'STATE', 'IF', 'ELSE', 'OTHERWISE', 'ON', 'RISING', 'PULSE', 'HOLD', 'LOOP', 'EVERY', 'AND', 'OR', 'XOR', 'NOT', 'TOGGLE', 'OFF', 'ON']),
  python: new Set(['def', 'class', 'return', 'if', 'elif', 'else', 'for', 'in', 'from', 'import', 'and', 'or', 'not', 'int', 'bool', 'dict', 'list', 'str', 'None', 'True', 'False', 'self', 'max', 'min']),
  javascript: new Set(['export', 'function', 'class', 'const', 'let', 'return', 'if', 'else', 'constructor', 'this', 'Boolean', 'Math', 'true', 'false']),
  verilog: new Set(['module', 'endmodule', 'input', 'output', 'wire', 'reg', 'assign', 'initial', 'always', 'posedge', 'begin', 'end', 'if', 'else']),
  dsl: new Set(['from', 'import', 'True', 'False']),
};

function highlightCodeLine(line, lang, inBlockComment = false) {
  const frag = document.createDocumentFragment();
  if (inBlockComment || /^\s*(\/\*\*|\*|\*\/|""")/.test(line)) {
    frag.append(h('span', { class: 'tok-cm' }, line));
    return frag;
  }
  const kws = CODE_KEYWORDS[lang] || CODE_KEYWORDS.python;
  const cmIdx = lang === 'python' || lang === 'dsl' || lang === 'pseudocode'
    ? line.indexOf('#')
    : line.indexOf('//');
  const altCmIdx = lang === 'pseudocode' ? line.indexOf('//') : -1;
  let splitAt = cmIdx;
  if (altCmIdx !== -1 && (splitAt === -1 || altCmIdx < splitAt)) splitAt = altCmIdx;

  const codePart = splitAt >= 0 ? line.slice(0, splitAt) : line;
  const cmPart = splitAt >= 0 ? line.slice(splitAt) : '';

  const tokenRe = /("(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|\b\d+(?:'[bdh][0-9a-fA-F]+|\.\d+)?\b|\b[A-Za-z_][A-Za-z0-9_]*\b)/g;
  let last = 0;
  let m;
  while ((m = tokenRe.exec(codePart)) !== null) {
    if (m.index > last) frag.append(codePart.slice(last, m.index));
    const tok = m[0];
    if (tok[0] === '"' || tok[0] === "'") frag.append(h('span', { class: 'tok-str' }, tok));
    else if (/^\d/.test(tok)) frag.append(h('span', { class: 'tok-num' }, tok));
    else if (kws.has(tok)) frag.append(h('span', { class: 'tok-kw' }, tok));
    else if (/^[A-Z][A-Z0-9_]*$/.test(tok) && tok.length <= 16) frag.append(h('span', { class: 'tok-id' }, tok));
    else frag.append(tok);
    last = m.index + tok.length;
  }
  if (last < codePart.length) frag.append(codePart.slice(last));
  if (cmPart) frag.append(h('span', { class: 'tok-cm' }, cmPart));
  return frag;
}

function renderCodeView() {
  const rep = state.decompileReport;
  if (!rep) return;
  $('codeKindLabel').textContent = rep.kind_label || rep.kind || 'Build';
  $('codeHeadline').textContent = rep.headline || '';

  const eqBox = $('codeEquations');
  const eqs = rep.equations || [];
  eqBox.hidden = eqs.length === 0;
  eqBox.replaceChildren(...eqs.map((e) => h('div', { class: 'eq-pill' },
    h('span', {}, `${e.output} = ${e.plain}`),
    h('span', { class: 'eq-lat' }, `${e.latency_gt} GT`))));

  const src = rep.code?.[state.codeLang] || '';
  const codeEl = h('code', {});
  const lines = src.split('\n');
  let inDoc = false;
  lines.forEach((ln, idx) => {
    const trimmed = ln.trim();
    const startsDoc = (state.codeLang === 'python' && trimmed.startsWith('"""')) || (state.codeLang === 'javascript' && trimmed.startsWith('/**'));
    const singleLineDoc = state.codeLang === 'python' && trimmed.startsWith('"""') && trimmed.endsWith('"""') && trimmed.length >= 6;
    const isCommentLine = inDoc || startsDoc;
    codeEl.append(highlightCodeLine(ln, state.codeLang, isCommentLine));
    if (startsDoc && !singleLineDoc) inDoc = true;
    else if (inDoc && (trimmed.endsWith('"""') || trimmed.endsWith('*/'))) inDoc = false;
    if (idx < lines.length - 1) codeEl.append('\n');
  });
  $('codeViewer').replaceChildren(codeEl);

  const steps = rep.signal_steps || [];
  $('codeFlowCount').textContent = plural(steps.length, 'step');
  $('codeFlowList').replaceChildren(...(steps.length
    ? steps.map((st, i) => h('button', {
        class: 'list-item',
        title: `Focus ${st.label} at (${st.pos.join(', ')})`,
        onclick: () => {
          state.renderer?.focusBlock(st.pos);
          updateInspector(st.pos);
        },
      },
      h('span', { class: 'gt' }, String(i + 1)),
      h('span', { class: 'main' }, st.label,
        h('span', { class: 'sub' }, [fmtPos(st.pos), st.detail].filter(Boolean).join(' · ')))))
    : [hint('Place redstone components (levers, dust, repeaters, pistons, lamps) to trace live signal flow.')]));
}

function refreshDecompileNow() {
  if (!state.engine || !state.circuit) return;
  state.decompileDirty = false;
  try {
    const liveCircuit = getCurrentLiveCircuit();
    state.decompileReport = state.engine.call('decompile_circuit', {
      circuit: liveCircuit,
      version: state.version,
    });
    renderCodeView();
  } catch (err) {
    console.error(err);
    $('codeHeadline').textContent = `Decompile error: ${err.message}`;
  }
}

function scheduleDecompile(immediate = false) {
  clearTimeout(state.decompileTimer);
  if (!isCodeTabVisible()) {
    state.decompileDirty = true;
    return;
  }
  if (immediate) {
    refreshDecompileNow();
  } else {
    state.decompileTimer = setTimeout(refreshDecompileNow, 120);
  }
}

// --- Compiled Redstone JIT ---
const JIT_STEP_BUTTONS = { btnJitStep1k: 1_000, btnJitStep50k: 50_000, btnJitStep250k: 250_000 };

function closeJit() {
  if (state.jitId !== null) {
    try { state.engine.call('jit_close', { jit_id: state.jitId }); } catch {}
    state.jitId = null;
  }
  for (const id of Object.keys(JIT_STEP_BUTTONS)) $(id).disabled = true;
}

function resetJit() {
  closeJit();
  setStatus('jitBadge', 'Idle');
  for (const id of ['jitVoxelTps', 'jitFastTps', 'jitSpeedup', 'jitCollapsed']) $(id).textContent = '--';
  $('jitDetail').textContent = '';
  $('jitLog').textContent = JIT_LOG_IDLE;
}

async function compileAndBenchJit() {
  if (!state.circuit) return;
  try {
    resetJit();
    const comp = state.engine.call('jit_compile', { circuit: state.circuit, version: state.version });
    if (!comp.compiled) {
      setStatus('jitBadge', 'Not compiled', 'warn');
      $('jitDetail').textContent = comp.reason || 'Circuit has moving parts or fluids, so it runs on the voxel engine.';
      $('jitLog').textContent = `Not eligible for JIT: ${comp.reason}\nTry a static logic circuit such as cpu_pipeline_32, xor_gate, ripple_adder_4bit or full_adder.`;
      return;
    }
    state.jitId = comp.jit_id;
    for (const id of Object.keys(JIT_STEP_BUTTONS)) $(id).disabled = false;

    // Honest active-toggling benchmark (input flipped every 2 GT, zero quiescent skipping)
    const vTicks = 2_000;
    const vStart = performance.now();
    await state.engine.callAsync('voxel_bench_active', { circuit: state.circuit, version: state.version, ticks: vTicks });
    const vMs = Math.max(0.05, performance.now() - vStart);
    const voxelTps = vTicks / (vMs / 1000);

    const jTicks = 500_000;
    const jStart = performance.now();
    const jAct = state.engine.call('jit_bench_active', { jit_id: state.jitId, ticks: jTicks });
    const jMs = Math.max(0.05, performance.now() - jStart);
    const jitTps = jTicks / (jMs / 1000);
    const speedup = jitTps / Math.max(1, voxelTps);

    // Run the engine's bit-exact verification check off the main thread via Web Worker pool
    const bench = await state.engine.callAsync('jit_benchmark', { circuit: state.circuit, version: state.version, ticks: 2000 });

    $('jitVoxelTps').textContent = formatTps(voxelTps);
    $('jitFastTps').textContent = formatTps(jitTps);
    $('jitSpeedup').textContent = `${speedup.toFixed(0)}x`;
    $('jitCollapsed').textContent = String(comp.collapsed_dust);
    setStatus('jitBadge', bench.bit_exact ? 'Bit-exact' : 'Mismatch', bench.bit_exact ? 'pass' : 'fail');
    $('jitDetail').textContent = `${comp.node_count} nodes, ${comp.edge_count} edges, ${bench.checks_passed}/${bench.checks_total} checks passed`;
    $('jitLog').textContent =
      `Compiled ${state.circuit.name} (active switching, zero idle skip)\n` +
      `Voxel      ${formatTps(voxelTps)} (${vTicks.toLocaleString()} GT in ${vMs.toFixed(1)} ms)\n` +
      `JIT        ${formatTps(jitTps)} (${jTicks.toLocaleString()} GT in ${jMs.toFixed(1)} ms)\n` +
      `Speedup    ${speedup.toFixed(1)}x vs Voxel | ${(jitTps / 20).toLocaleString(undefined, { maximumFractionDigits: 0 })}x vs Vanilla 20 TPS\n` +
      `Bit-exact  ${bench.bit_exact} (${bench.checks_passed}/${bench.checks_total})\n` +
      `JIT GT     ${jAct.gt.toLocaleString()}\n` +
      `Outputs    ${JSON.stringify(jAct.outputs)}`;
  } catch (err) {
    $('jitLog').textContent = `JIT error: ${err.message}`;
  }
}

function jitBurstStep(ticks) {
  if (state.jitId === null) return;
  const t0 = performance.now();
  const res = state.engine.call('jit_step', { jit_id: state.jitId, ticks });
  const ms = Math.max(0.05, performance.now() - t0);
  const tps = ticks / (ms / 1000);
  $('jitLog').textContent =
    `Stepped ${ticks.toLocaleString()} GT in ${ms.toFixed(2)} ms (${formatTps(tps)})\n` +
    `JIT GT     ${res.gt.toLocaleString()}\n` +
    `Outputs    ${JSON.stringify(res.outputs)}`;
}

// --- Visual-Block + Code Parallel Trial Runner ---
/** Living-world labs: run long enough to see the effect, press each input once, and expect a stable build. */
const LAB_TRIAL_TICKS = {
  witch_shulker_spider_combat_lab: 80,
  nether_gold_blaze_strider_farm: 80,
  milestone_100_aquatic_sniffer_tnt_park: 80,
  lingering_creeper_evoker_arena: 80,
  bee_goat_ravager_village_ranch: 80,
  bedrock_cauldron_bookshelf_pufferfish_lab: 80,
  jukebox_allay_parrot_duplicator: 80,
  axolotl_guardian_trident_arena: 80,
  swamp_husk_snowgolem_biome_lab: 80,
  equid_camel_tadpole_trader_lab: 120,
  open_water_fishing_conduit_bell_rig: 120,
  anvil_grindstone_composter_cauldron_workshop: 120,
};

function generatePresetTrials() {
  const cname = state.circuit?.name || '';
  const inputs = state.circuit?.inputs || [];
  const outputs = state.circuit?.outputs || [];
  const blocks = state.circuit?.blocks || [];
  const hasStorage = blocks.some((b) => b.type === 'hopper' || b.type === 'dropper' || b.type === 'dispenser' || b.type === 'container' || CONTAINER_DIRECT_TYPES.has(b.type));
  let trials = [];
  if (cname === 'minecraft_piston_door') {
    trials = [
      {
        name: 'door_closes_and_locks',
        total_ticks: 20,
        actions: [{ gt: 0, type: 'set_input', port: 'DOOR', value: 1 }],
        assertions: [
          { at_gt: 16, type: 'output_equals', port: 'LOCKED_L', expected: 1 },
          { at_gt: 16, type: 'output_equals', port: 'LOCKED_R', expected: 1 },
          { type: 'no_burnout' },
        ],
      },
      {
        name: 'door_retracts_open',
        total_ticks: 36,
        actions: [
          { gt: 0, type: 'set_input', port: 'DOOR', value: 1 },
          { gt: 14, type: 'set_input', port: 'DOOR', value: 0 },
        ],
        assertions: [
          { at_gt: 32, type: 'output_equals', port: 'LOCKED_L', expected: 0 },
          { at_gt: 32, type: 'output_equals', port: 'LOCKED_R', expected: 0 },
          { type: 'no_burnout' },
        ],
      },
    ];
  } else if (cname === 'impulsesv_item_sorter') {
    trials = [
      {
        name: 'diamonds_sorted_to_barrel',
        total_ticks: 80,
        actions: [{ gt: 2, type: 'spawn_item', pos: [1.5, 4.2, 0.5], item: 'diamond', count: 4 }],
        assertions: [
          { at_gt: 80, type: 'container_has_item', pos: [0, 2, 0], item: 'diamond', min_count: 3 },
          { at_gt: 80, type: 'container_total', pos: [1, 3, 0], min_count: 45, max_count: 45 },
          { type: 'no_item_loss' },
        ],
      },
      {
        name: 'cobblestone_rejected',
        total_ticks: 40,
        actions: [{ gt: 2, type: 'spawn_item', pos: [1.5, 4.2, 0.5], item: 'cobblestone', count: 5 }],
        assertions: [
          { at_gt: 40, type: 'container_total', pos: [0, 2, 0], min_count: 0, max_count: 0 },
        ],
      },
    ];
  } else if (cname === 'shulker_loader_slice') {
    trials = [
      {
        name: 'final_item_breaks_and_catches_shulker',
        total_ticks: 40,
        actions: [{ gt: 2, type: 'insert_item', pos: [2, 2, 0], item: 'diamond', count: 1 }],
        assertions: [
          { at_gt: 40, type: 'container_has_item', pos: [2, 0, 0], item: 'shulker_box', min_count: 1 },
          { type: 'no_item_loss' },
        ],
      },
    ];
  } else if (cname === 'auto_wool_farm') {
    trials = [
      {
        name: 'sheep_sheared_and_wool_collected',
        total_ticks: 95,
        actions: [],
        assertions: [
          { at_gt: 95, type: 'container_has_item', pos: [0, 1, 1], item: 'white_wool', min_count: 2 },
          { at_gt: 95, type: 'entity_count', kind: 'sheep', min_count: 1, max_count: 1 },
          { type: 'no_item_loss' },
        ],
      },
    ];
  } else if (cname === 'minecart_unloader_station') {
    trials = [
      {
        name: 'cart_unloads_all_iron_and_relaunches',
        total_ticks: 120,
        actions: [],
        assertions: [
          { at_gt: 120, type: 'container_has_item', pos: [0, 1, 1], item: 'iron_ingot', min_count: 6 },
          { at_gt: 120, type: 'entity_count', kind: 'chest_minecart', min_count: 1, max_count: 1 },
          { type: 'no_item_loss' },
        ],
      },
    ];
  } else if (cname === 'iron_golem_farm_killchamber') {
    trials = [
      {
        name: 'lava_blade_kills_golem_saves_loot',
        total_ticks: 380,
        actions: [],
        assertions: [
          { at_gt: 380, type: 'container_has_item', pos: [0, 1, 1], item: 'iron_ingot', min_count: 4 },
          { at_gt: 380, type: 'container_has_item', pos: [0, 1, 1], item: 'poppy', min_count: 1 },
          { at_gt: 380, type: 'entity_count', kind: 'iron_golem', min_count: 0, max_count: 0 },
          { type: 'no_item_loss' },
        ],
      },
    ];
  } else if (cname === 'bonemeal_bamboo_farm') {
    trials = [
      {
        name: 'bonemeal_grows_harvests_and_collects',
        total_ticks: 95,
        actions: [
          { gt: 1, type: 'set_input', port: 'BONEMEAL', value: 1 },
          { gt: 12, type: 'set_input', port: 'BONEMEAL', value: 0 },
        ],
        assertions: [
          { at_gt: 95, type: 'container_has_item', pos: [0, 1, 1], item: 'bamboo', min_count: 2 },
          { type: 'no_item_loss' },
        ],
      },
    ];
  } else if (cname === 'dropper_item_elevator') {
    trials = [
      {
        name: 'bubble_elevator_delivers_all_8_diamonds',
        total_ticks: 220,
        actions: [],
        assertions: [
          { at_gt: 220, type: 'container_has_item', pos: [6, 4, 1], item: 'diamond', min_count: 8 },
          { type: 'no_item_loss' },
          { type: 'no_water_flood' },
        ],
      },
    ];
  } else if (cname === 'auto_crafter_iron_blocks') {
    trials = [
      {
        name: 'crafter_compacts_27_ingots_to_3_blocks',
        total_ticks: 280,
        actions: [],
        assertions: [
          { at_gt: 280, type: 'container_has_item', pos: [2, 1, 0], item: 'iron_block', min_count: 3 },
          { type: 'no_item_loss' },
        ],
      },
    ];
  } else if (cname === 'creeper_trapdoor_farm') {
    trials = [
      {
        name: 'creeper_flushes_to_magma_and_drops_gunpowder',
        total_ticks: 300,
        actions: [],
        assertions: [
          { at_gt: 300, type: 'container_has_item', pos: [8, 0, 5], item: 'gunpowder', min_count: 1 },
          { type: 'no_item_loss' },
        ],
      },
    ];
  } else if (cname === 'cobblestone_generator') {
    trials = [
      {
        name: 'generates_and_stacks_cobblestone_pillar',
        total_ticks: 100,
        actions: [],
        assertions: [
          { at_gt: 100, type: 'block_kind_at', pos: [2, 3, 3], expected_kind: 'cobblestone' },
          { at_gt: 100, type: 'block_kind_at', pos: [2, 4, 3], expected_kind: 'cobblestone' },
          { type: 'no_water_flood' },
        ],
      },
    ];
  } else if (cname === 'daylight_sensor_lamp') {
    trials = [
      {
        name: 'noon_clear_lamp_off',
        total_ticks: 10,
        actions: [{ gt: 0, type: 'set_environment', environment: { time_of_day: 6000, weather: 'clear', dimension: 'overworld' } }],
        assertions: [
          { at_gt: 8, type: 'output_equals', port: 'SENSOR_SS', expected: 0 },
          { at_gt: 8, type: 'output_equals', port: 'LAMP', expected: 0 },
        ],
      },
      {
        name: 'thunderstorm_triggers_streetlamp',
        total_ticks: 10,
        actions: [{ gt: 0, type: 'set_environment', environment: { time_of_day: 6000, weather: 'thunder', dimension: 'overworld' } }],
        assertions: [
          { at_gt: 8, type: 'output_equals', port: 'SENSOR_SS', expected: 5 },
          { at_gt: 8, type: 'output_equals', port: 'LAMP', expected: 1 },
        ],
      },
      {
        name: 'midnight_clear_lamp_on',
        total_ticks: 10,
        actions: [{ gt: 0, type: 'set_environment', environment: { time_of_day: 18000, weather: 'clear', dimension: 'overworld' } }],
        assertions: [
          { at_gt: 8, type: 'output_equals', port: 'SENSOR_SS', expected: 11 },
          { at_gt: 8, type: 'output_equals', port: 'LAMP', expected: 1 },
        ],
      },
      {
        name: 'nether_no_skylight_lamp_off',
        total_ticks: 10,
        actions: [{ gt: 0, type: 'set_environment', environment: { time_of_day: 18000, weather: 'clear', dimension: 'nether' } }],
        assertions: [
          { at_gt: 8, type: 'output_equals', port: 'SENSOR_SS', expected: 0 },
          { at_gt: 8, type: 'output_equals', port: 'LAMP', expected: 0 },
        ],
      },
    ];
  } else if (cname === 'cactus_auto_farm') {
    trials = [
      {
        name: 'passive_cactus_grows_breaks_and_collects',
        total_ticks: 110,
        actions: [],
        assertions: [
          { at_gt: 110, type: 'container_has_item', pos: [7, 1, 3], item: 'cactus', min_count: 4 },
          { type: 'no_item_loss' },
        ],
      },
    ];
  } else if (cname === 'ender_pearl_stasis_chamber') {
    trials = [
      {
        name: 'pearl_loads_3x3_chunks_then_teleports_on_trigger',
        total_ticks: 50,
        actions: [{ gt: 31, type: 'set_input', port: 'TRIGGER', value: 1 }],
        assertions: [
          { at_gt: 30, type: 'loaded_chunks_min', min_chunks: 9 },
          { at_gt: 48, type: 'pearl_teleported', min_count: 1 },
        ],
      },
    ];
  } else if (cname === 'copper_age_wind_shelf_sorter') {
    trials = [
      {
        name: 'wind_charge_flips_bulb_and_copper_golem_updates_shelf',
        total_ticks: 42,
        actions: [{ gt: 5, type: 'set_input', port: 'WIND_FIRE', value: 1 }],
        assertions: [
          { at_gt: 4, type: 'output_equals', port: 'BULB', expected: 0 },
          { at_gt: 4, type: 'output_equals', port: 'SHELF_BIN', expected: 2 },
          { at_gt: 40, type: 'output_equals', port: 'BULB', expected: 1 },
          { at_gt: 40, type: 'output_equals', port: 'SHELF_BIN', expected: 3 },
        ],
      },
    ];
  } else if (cname === 'mace_wind_cramming_trap') {
    trials = [
      {
        name: 'wind_charge_and_24_cart_cramming_vs_vine_bypass',
        total_ticks: 70,
        actions: [
          { gt: 5, type: 'set_input', port: 'WIND_FIRE', value: 1 },
          { gt: 45, type: 'set_input', port: 'BREAK_VINE', value: 1 },
        ],
        assertions: [
          { at_gt: 25, type: 'output_equals', port: 'WIND_BULB', expected: 1 },
          { at_gt: 25, type: 'output_equals', port: 'WOOD_TRAPDOOR', expected: 1 },
          { at_gt: 25, type: 'output_equals', port: 'IRON_CTRL', expected: 0 },
          { type: 'no_item_loss' },
        ],
      },
    ];
  } else if (cname === 'instant_wallstone_leafstone') {
    trials = [
      {
        name: 'wallstone_0gt_and_leafstone_1gt_wires',
        total_ticks: 40,
        actions: [
          { gt: 2, type: 'set_input', port: 'WALL_TRIG', value: 1 },
          { gt: 6, type: 'set_input', port: 'LEAF_TRIG', value: 1 },
        ],
        assertions: [
          { at_gt: 35, type: 'output_equals', port: 'WALL_OUT', expected: 1 },
          { at_gt: 35, type: 'output_equals', port: 'LEAF_OUT', expected: 1 },
        ],
      },
    ];
  } else if (cname === 'dripstone_lava_basalt_farm') {
    trials = [
      {
        name: 'dripstone_fills_lava_cauldron_clay_and_basalt',
        total_ticks: 45,
        actions: [],
        assertions: [
          { at_gt: 40, type: 'output_equals', port: 'LAVA_CAULDRON_SS', expected: 3 },
          { at_gt: 40, type: 'block_kind_at', pos: [4, 4, 1], expected_kind: 'clay' },
          { at_gt: 40, type: 'block_kind_at', pos: [7, 1, 2], expected_kind: 'basalt' },
        ],
      },
    ];
  } else if (cname === 'beehive_froglight_smelter') {
    trials = [
      {
        name: 'beehive_honeycomb_froglight_and_blast_furnace',
        total_ticks: 130,
        actions: [{ gt: 4, type: 'set_input', port: 'HARVEST_HIVE', value: 1 }],
        assertions: [
          { at_gt: 50, type: 'container_has_item', pos: [3, 1, 1], item: 'honeycomb', min_count: 3 },
          { at_gt: 50, type: 'container_has_item', pos: [7, 1, 2], item: 'ochre_froglight', min_count: 1 },
          { at_gt: 125, type: 'container_has_item', pos: [2, 1, 4], item: 'iron_ingot', min_count: 1 },
          { type: 'no_item_loss' },
        ],
      },
    ];
  } else if (cname === 'zero_tick_update_order') {
    trials = [
      {
        name: 'left_input_wave_0ticks_all_3_pistons',
        total_ticks: 24,
        actions: [{ gt: 0, type: 'set_input', port: 'LEFT_A', value: 1 }],
        assertions: [
          { at_gt: 20, type: 'output_equals', port: 'Y1', expected: 1 },
          { at_gt: 20, type: 'output_equals', port: 'Y2', expected: 1 },
          { at_gt: 20, type: 'output_equals', port: 'Y3', expected: 1 },
          { type: 'no_burnout' },
        ],
      },
      {
        name: 'right_input_wave_blocked_pulls_back',
        total_ticks: 24,
        actions: [{ gt: 0, type: 'set_input', port: 'RIGHT_B', value: 1 }],
        assertions: [
          { at_gt: 20, type: 'output_equals', port: 'Y1', expected: 0 },
          { at_gt: 20, type: 'output_equals', port: 'Y2', expected: 0 },
          { at_gt: 20, type: 'output_equals', port: 'Y3', expected: 0 },
          { type: 'no_burnout' },
        ],
      },
    ];
  } else if (cname === 'sticky_piston_tff') {
    trials = [
      {
        name: 'single_lever_click_spits_redstone_block',
        total_ticks: 16,
        actions: [{ gt: 0, type: 'set_input', port: 'PULSE', value: 1 }],
        assertions: [
          { at_gt: 14, type: 'output_equals', port: 'Q', expected: 1 },
          { type: 'no_burnout' },
        ],
      },
      {
        name: 'second_cycle_retracts_redstone_block',
        total_ticks: 36,
        actions: [
          { gt: 0, type: 'set_input', port: 'PULSE', value: 1 },
          { gt: 12, type: 'set_input', port: 'PULSE', value: 0 },
          { gt: 20, type: 'set_input', port: 'PULSE', value: 1 },
        ],
        assertions: [
          { at_gt: 12, type: 'output_equals', port: 'Q', expected: 1 },
          { at_gt: 34, type: 'output_equals', port: 'Q', expected: 0 },
          { type: 'no_burnout' },
        ],
      },
    ];
  } else if (cname === 'flying_machine_2way') {
    trials = [
      {
        name: 'flies_east_bounces_and_returns_west',
        total_ticks: 96,
        actions: [{ gt: 0, type: 'set_input', port: 'LAUNCH', value: 1 }],
        assertions: [
          { at_gt: 32, type: 'output_equals', port: 'EAST_DOCK', expected: 1 },
          { at_gt: 90, type: 'output_equals', port: 'WEST_DOCK', expected: 1 },
          { type: 'no_burnout' },
        ],
      },
    ];
  } else if (cname === 'slimestone_mbe_flying_machine') {
    trials = [
      {
        name: 'carpet_mbe_moves_chest_furnace_and_qc_fires_dispenser',
        total_ticks: 48,
        actions: [{ gt: 0, type: 'set_input', port: 'LAUNCH', value: 1 }],
        assertions: [
          { at_gt: 44, type: 'container_has_item', pos: [8, 4, 1], item: 'diamond', min_count: 64 },
          { at_gt: 44, type: 'output_equals', port: 'FURNACE_ARRIVED', expected: 1 },
          { type: 'no_item_loss' },
        ],
      },
    ];
  } else if (cname === 'qc_tree_farm_utf') {
    trials = [
      {
        name: 'qc_bonemeal_grows_tree_and_4high_qc_wall_harvests',
        total_ticks: 36,
        actions: [
          { gt: 0, type: 'set_input', port: 'BONEMEAL', value: 1 },
          { gt: 6, type: 'set_input', port: 'BONEMEAL', value: 0 },
          { gt: 12, type: 'set_input', port: 'BONEMEAL', value: 1 },
        ],
        assertions: [
          { at_gt: 32, type: 'output_equals', port: 'LOG_BASE_HARVESTED', expected: 1 },
          { at_gt: 32, type: 'output_equals', port: 'LOG_TOP_HARVESTED', expected: 1 },
        ],
      },
    ];
  } else if (cname === 'slimestone_interleaved_quarry') {
    trials = [
      {
        name: 'zero_gap_slime_and_honey_lanes_stay_independent',
        total_ticks: 80,
        actions: [{ gt: 0, type: 'set_input', port: 'LAUNCH_SLIME', value: 1 }],
        assertions: [
          { at_gt: 75, type: 'output_equals', port: 'SLIME_EAST', expected: 1 },
          { at_gt: 75, type: 'output_equals', port: 'HONEY_STAYED_UNGLUED', expected: 1 },
          { at_gt: 75, type: 'output_equals', port: 'GLAZED_STAYED', expected: 1 },
        ],
      },
    ];
  } else if (cname === 'double_piston_extender') {
    trials = [
      {
        name: 'extend_2_blocks_and_retract_home',
        total_ticks: 48,
        actions: [
          { gt: 0, type: 'set_input', port: 'EXTEND', value: 1 },
          { gt: 16, type: 'set_input', port: 'EXTEND', value: 0 },
        ],
        assertions: [
          { at_gt: 15, type: 'output_equals', port: 'EXTENDED', expected: 1 },
          { at_gt: 46, type: 'output_equals', port: 'HOME', expected: 1 },
          { at_gt: 46, type: 'output_equals', port: 'EXTENDED', expected: 0 },
        ],
      },
    ];
  } else if (cname === 'instant_repeater_wire') {
    trials = [
      {
        name: 'single_tick_3stage_bed_chain',
        total_ticks: 4,
        actions: [{ gt: 0, type: 'set_input', port: 'TRIG', value: 0 }],
        assertions: [
          { at_gt: 1, type: 'output_equals', port: 'INSTANT_OUT', expected: 0 },
        ],
      },
    ];
  } else if (cname === 'piston_feed_tape') {
    trials = [
      {
        name: 'rotate_clockwise_one_slot',
        total_ticks: 34,
        actions: [{ gt: 0, type: 'set_input', port: 'STEP', value: 1 }],
        assertions: [
          { at_gt: 32, type: 'output_equals', port: 'POS_N', expected: 1 },
        ],
      },
    ];
  } else if (cname === 'pale_garden_warden_chorus_lab') {
    trials = [
      {
        name: 'creaking_resin_and_wool_baffle_dda',
        total_ticks: 80,
        actions: [
          { gt: 2, type: 'set_input', port: 'POKE_CREAKING', value: 1 },
          { gt: 12, type: 'set_input', port: 'WOOL_TEST', value: 1 },
          { gt: 24, type: 'set_input', port: 'HARVEST_CHORUS', value: 1 },
        ],
        assertions: [
          { at_gt: 60, type: 'output_equals', port: 'WOOL_LEAK', expected: 0 },
          { type: 'no_burnout' },
          { type: 'no_water_flood' },
        ],
      },
      {
        name: 'warden_sonic_boom_provocation',
        total_ticks: 100,
        actions: [
          { gt: 2, type: 'set_input', port: 'PROVOKE_WARDEN', value: 1 },
        ],
        assertions: [
          { type: 'no_burnout' },
          { type: 'no_water_flood' },
        ],
      },
    ];
  } else if (cname === 'wither_tnt_blast_chamber_lab') {
    trials = [
      {
        name: 'tnt_100pct_drop_wax_firework_xp',
        total_ticks: 110,
        actions: [
          { gt: 2, type: 'set_input', port: 'WAX_COPPER', value: 1 },
          { gt: 6, type: 'set_input', port: 'FIRE_TNT', value: 1 },
          { gt: 14, type: 'set_input', port: 'LAUNCH_FIREWORK', value: 1 },
          { gt: 20, type: 'set_input', port: 'THROW_XP', value: 1 },
        ],
        assertions: [
          { type: 'no_burnout' },
          { type: 'no_water_flood' },
        ],
      },
      {
        name: 'summon_wither_blue_skull',
        total_ticks: 120,
        actions: [
          { gt: 2, type: 'set_input', port: 'SUMMON_WITHER', value: 1 },
        ],
        assertions: [
          { type: 'no_burnout' },
          { type: 'no_water_flood' },
        ],
      },
    ];
  } else if (cname === 'villager_trading_raid_trial_lab') {
    trials = [
      {
        name: 'villager_weakness_and_raid_bell',
        total_ticks: 90,
        actions: [
          { gt: 2, type: 'set_input', port: 'SPLASH_WEAKNESS', value: 1 },
          { gt: 16, type: 'set_input', port: 'RING_BELL', value: 1 },
        ],
        assertions: [
          { type: 'no_burnout' },
          { type: 'no_water_flood' },
        ],
      },
    ];
  } else if (cname === 'nether_portal_fire_anvil_lab') {
    trials = [
      {
        name: 'portal_ignite_anvil_scaffolding',
        total_ticks: 100,
        actions: [
          { gt: 2, type: 'set_input', port: 'IGNITE_PORTAL', value: 1 },
          { gt: 14, type: 'set_input', port: 'DROP_ANVIL', value: 1 },
          { gt: 24, type: 'set_input', port: 'DROP_DAMAGED', value: 1 },
          { gt: 36, type: 'set_input', port: 'COLLAPSE_SCAF', value: 1 },
          { gt: 60, type: 'set_input', port: 'EXTINGUISH_PORTAL', value: 1 },
        ],
        assertions: [
          { type: 'no_burnout' },
          { type: 'no_water_flood' },
        ],
      },
    ];
  } else if (cname === 'enchanting_turtle_enderman_lab') {
    trials = [
      {
        name: 'enchanting_dial_arrow_dodge_water',
        total_ticks: 100,
        actions: [
          { gt: 2, type: 'set_input', port: 'DIAL_LOWER', value: 1 },
          { gt: 18, type: 'set_input', port: 'FIRE_ARROW', value: 1 },
          { gt: 36, type: 'set_input', port: 'SPLASH_WATER', value: 1 },
        ],
        assertions: [
          { type: 'no_burnout' },
          { type: 'no_water_flood' },
        ],
      },
    ];
  } else if (cname === 'slime_fox_guardian_crystal_lab') {
    trials = [
      {
        name: 'end_crystal_fox_berry_guardian',
        total_ticks: 100,
        actions: [
          { gt: 4, type: 'set_input', port: 'FIRE_CRYSTAL', value: 1 },
        ],
        assertions: [
          { type: 'no_burnout' },
          { type: 'no_water_flood' },
        ],
      },
    ];
  } else if (cname === 'auto_melon_moss_campfire_farm') {
    trials = [
      {
        name: 'melon_moss_campfire_cycle',
        total_ticks: 80,
        actions: inputs.length ? [{ gt: 2, type: 'set_input', port: inputs[0].name, value: 1 }] : [],
        assertions: [{ type: 'no_burnout' }, { type: 'no_water_flood' }],
      },
    ];
  } else if (cname === 'end_portal_stronghold_trading_hall') {
    trials = [
      {
        name: 'stronghold_portal_and_trading_hall',
        total_ticks: 60,
        actions: inputs.length ? [{ gt: 2, type: 'set_input', port: inputs[0].name, value: 1 }] : [],
        assertions: [{ type: 'no_burnout' }, { type: 'no_water_flood' }],
      },
    ];
  } else if (cname === 'frost_honey_flaming_tripwire_lab') {
    trials = [
      {
        name: 'frost_honey_flaming_tripwire_cycle',
        total_ticks: 80,
        actions: inputs.length ? [{ gt: 2, type: 'set_input', port: inputs[0].name, value: 1 }] : [],
        assertions: [{ type: 'no_burnout' }, { type: 'no_water_flood' }],
      },
    ];
  } else if (cname === 'spawner_disc_silverfish_arena') {
    trials = [
      {
        name: 'spawner_disc_silverfish_cycle',
        total_ticks: 80,
        actions: inputs.length ? [{ gt: 2, type: 'set_input', port: inputs[0].name, value: 1 }] : [],
        assertions: [{ type: 'no_burnout' }, { type: 'no_water_flood' }],
      },
    ];
  } else if (cname === 'frost_dripstone_copper_jukebox_lab') {
    trials = [
      {
        name: 'frost_dripstone_copper_jukebox_cycle',
        total_ticks: 80,
        actions: inputs.length ? [{ gt: 2, type: 'set_input', port: inputs[0].name, value: 1 }] : [],
        assertions: [{ type: 'no_burnout' }, { type: 'no_water_flood' }],
      },
    ];
  } else if (cname === 'nether_piglin_armadillo_ghast_arena') {
    trials = [
      {
        name: 'nether_piglin_armadillo_ghast_cycle',
        total_ticks: 80,
        actions: inputs.length ? [{ gt: 2, type: 'set_input', port: inputs[0].name, value: 1 }] : [],
        assertions: [{ type: 'no_burnout' }, { type: 'no_water_flood' }],
      },
    ];
  } else if (LAB_TRIAL_TICKS[cname]) {
    const ticks = LAB_TRIAL_TICKS[cname];
    const calm = [{ type: 'no_burnout' }, { type: 'no_water_flood' }];
    trials = [
      { name: `${cname}_idle`, total_ticks: ticks, actions: [], assertions: [...calm] },
      ...inputs.map((p) => ({
        name: `${cname}_${p.name.toLowerCase()}`,
        total_ticks: ticks,
        actions: [{ gt: 2, type: 'set_input', port: p.name, value: 1 }],
        assertions: [...calm],
      })),
    ];
  } else if (inputs.length >= 2 && outputs.length >= 1) {
    const in0 = inputs[0].name;
    const in1 = inputs[1].name;
    const out0 = outputs[0].name;
    const knownGate = cname.includes('xor') || cname === 'and_gate' || cname === 'or_gate' || cname === 'half_adder' || cname === 'cpu_pipeline_32';
    for (const [a, b] of [[0, 0], [1, 0], [0, 1], [1, 1]]) {
      const assertions = [{ type: 'no_burnout' }, { type: 'no_water_flood' }];
      if (knownGate) {
        const exp = cname.includes('xor') || cname === 'half_adder' ? (a ^ b)
          : (cname === 'and_gate' ? (a & b) : (a | b));
        assertions.unshift({ at_gt: 40, type: 'output_equals', port: out0, expected: exp });
      }
      trials.push({
        name: `vec_${in0}${a}_${in1}${b}`,
        total_ticks: 40,
        actions: [
          { gt: 0, type: 'set_input', port: in0, value: a },
          { gt: 0, type: 'set_input', port: in1, value: b },
        ],
        assertions,
      });
    }
  } else if (inputs.length === 1) {
    const in0 = inputs[0].name;
    const baseAsserts = [{ type: 'no_burnout' }, { type: 'no_water_flood' }];
    if (hasStorage) baseAsserts.push({ type: 'no_item_loss' });
    trials = [
      { name: `input_${in0}_off`, total_ticks: 30, actions: [{ gt: 0, type: 'set_input', port: in0, value: 0 }], assertions: [...baseAsserts] },
      { name: `input_${in0}_on`, total_ticks: 30, actions: [{ gt: 0, type: 'set_input', port: in0, value: 1 }], assertions: [...baseAsserts] },
    ];
  } else {
    const baseAsserts = [{ type: 'no_burnout' }, { type: 'no_water_flood' }];
    if (hasStorage) baseAsserts.push({ type: 'no_item_loss' });
    trials = [
      {
        name: 'stability_check',
        total_ticks: 40,
        actions: [],
        assertions: baseAsserts,
      },
    ];
  }
  state.visualTrials = trials;
  syncTrialJson();
  renderVisualTrialBlocks();
}

function syncTrialJson() {
  $('trialJsonEditor').value = JSON.stringify(state.visualTrials, null, 2);
}

function parseTrialJson() {
  const trials = JSON.parse($('trialJsonEditor').value);
  if (!Array.isArray(trials)) throw new Error('expected an array of trials');
  return trials;
}

/** Editable rows for the first trial; the rest of the suite is edited as JSON. */
function renderVisualTrialBlocks() {
  if (!state.visualTrials.length) {
    state.visualTrials.push({ name: 'trial_1', total_ticks: 40, actions: [], assertions: [] });
  }
  const trial = state.visualTrials[0];
  trial.actions ||= [];
  trial.assertions ||= [];

  const field = (act, key, type, fallback, cls) => {
    const inp = h('input', { type, value: act[key] ?? fallback, class: cls, 'aria-label': key });
    inp.onchange = () => {
      act[key] = type === 'number' ? Number(inp.value) : inp.value;
      syncTrialJson();
    };
    return inp;
  };
  const removeBtn = (list, idx) => h('button', {
    class: 'remove',
    'aria-label': 'Remove row',
    title: 'Remove',
    onclick: () => {
      list.splice(idx, 1);
      syncTrialJson();
      renderVisualTrialBlocks();
    },
  }, icon('x'));

  const actionRow = (act, idx) => {
    let args = [];
    if (act.type === 'set_input') {
      args = [field(act, 'port', 'text', 'A'), '=', field(act, 'value', 'number', 0)];
    } else if (act.type === 'spawn_item' || act.type === 'insert_item') {
      args = [field(act, 'item', 'text', 'diamond', 'wide'), 'x', field(act, 'count', 'number', 1)];
    } else if (act.type === 'set_environment') {
      const env = act.environment || act;
      args = [h('span', { class: 'dim' }, `${env.time_of_day ?? 6000} · ${env.weather || 'clear'} · ${env.dimension || 'overworld'}`)];
    }
    return h('div', { class: 'vblock' },
      h('span', { class: 'tag' }, 'GT'), field(act, 'gt', 'number', 0),
      h('span', { class: 'what', title: act.type }, act.type), args, removeBtn(trial.actions, idx));
  };

  const assertRow = (as, idx) => {
    let detail = '';
    if (as.port !== undefined) detail = `${as.port} == ${as.expected}`;
    else if (as.item !== undefined) detail = `${as.item} >= ${as.min_count}`;
    else if (as.expected_kind !== undefined) detail = `${as.expected_kind}`;
    else if (as.min_chunks !== undefined) detail = `>= ${as.min_chunks} chunks`;
    else if (as.kind !== undefined) detail = `${as.kind} [${as.min_count ?? 0}..${as.max_count ?? '*'}]`;
    else if (as.min_count !== undefined) detail = `>= ${as.min_count}`;
    if (detail && as.at_gt !== undefined) detail += ` @${as.at_gt}`;
    const text = detail ? `${as.type} ${detail}` : as.type;
    return h('div', { class: 'vblock' },
      h('span', { class: 'tag' }, 'assert'), h('span', { class: 'what', title: text }, text), removeBtn(trial.assertions, idx));
  };

  const count = state.visualTrials.length;
  $('visualBlocksList').replaceChildren(
    hint(count > 1 ? `Editing ${trial.name}, 1 of ${count}. Use Code to edit the rest.` : `Editing ${trial.name}.`),
    ...trial.actions.map(actionRow),
    ...trial.assertions.map(assertRow),
  );
}

function setTrialMode(mode) {
  if (mode === state.trialMode) return;
  if (mode === 'blocks') {
    try {
      state.visualTrials = parseTrialJson();
    } catch (err) {
      toast(`Fix the trial JSON first: ${err.message}`, 4000);
      return;
    }
    renderVisualTrialBlocks();
  } else {
    syncTrialJson();
  }
  state.trialMode = mode;
  $('btnTrialModeBlocks').setAttribute('aria-pressed', String(mode === 'blocks'));
  $('btnTrialModeCode').setAttribute('aria-pressed', String(mode === 'code'));
  $('trialBlocksPane').hidden = mode !== 'blocks';
  $('trialCodePane').hidden = mode !== 'code';
}

function playTrialLiveIn3D() {
  if (!state.circuit) return;
  let baseTrials;
  try {
    baseTrials = state.trialMode === 'code' ? parseTrialJson() : state.visualTrials;
  } catch (err) {
    toast(`Invalid trial JSON: ${err.message}`, 4000);
    return;
  }
  const trial = baseTrials[0];
  if (!trial) return;
  const totalGt = Math.max(1, Number(trial.total_ticks || 60));
  const seed = Number(trial.seed || 0) || getSelectedWorldSeed();
  openCircuit(state.circuit, { resetCamera: false, actions: trial.actions || [], seed });
  if (totalGt >= 120 && Number($('playSpeed').value) < 60) {
    $('playSpeed').value = '60';
  }
  toast(`Playing ${trial.name} live in 3D (${totalGt} GT)...`);
  startPlayback(totalGt);
}

async function runParallelTrialsUI() {
  if (!state.circuit) return;
  let baseTrials;
  try {
    baseTrials = state.trialMode === 'code' ? parseTrialJson() : state.visualTrials;
  } catch (err) {
    toast(`Invalid trial JSON: ${err.message}`, 4000);
    return;
  }
  const worldSeed = getSelectedWorldSeed();
  const reps = Math.max(1, Math.min(64, Number($('trialReplicas').value || 1)));
  const suite = [];
  for (let r = 0; r < reps; r++) {
    for (const tr of baseTrials) {
      const baseSeed = Number(tr.seed || 0) || worldSeed;
      const repSeed = baseSeed + r;
      const entry = {
        ...tr,
        name: reps > 1 ? `${tr.name}_r${r + 1}` : tr.name,
        seed: repSeed,
      };
      if (repSeed > 0) entry.world_seed = repSeed;
      suite.push(entry);
    }
  }

  const circuit = state.circuit;
  await withBusy('btnRunTrials', `Running ${plural(suite.length, 'trial')}`, async () => {
    const rep = await state.engine.runTrialsParallel(circuit, suite, state.version);
    const total = rep.total ?? rep.outcomes?.length ?? 0;
    const passed = rep.passed ?? 0;
    $('trialStats').textContent = `${passed}/${total} passed, ${(rep.elapsed_ms || 0).toFixed(1)} ms, ${rep.threads_used || 1}T`;
    $('trialStats').dataset.tone = rep.failed === 0 ? 'pass' : 'fail';
    const qt = $('btnQuickTest');
    if (qt) {
      qt.dataset.tone = rep.failed === 0 ? 'pass' : 'fail';
      $('quickTestLabel').textContent = rep.failed === 0 ? `Tests ${passed}/${total}` : `Failed ${rep.failed}/${total}`;
    }
    $('trialResultsList').replaceChildren(...(rep.outcomes || []).map((o, idx) => {
      const failed = o.fail_gt !== null && o.fail_gt !== undefined;
      const jumpGt = failed ? o.fail_gt : (suite[idx]?.total_ticks || 40);
      const trialSeed = o.seed ?? suite[idx]?.seed ?? 0;
      return h('button', {
        class: `list-item ${o.passed ? 'pass' : 'fail'}`,
        title: `Open this trial at GT ${jumpGt}${trialSeed > 0 ? ` (seed ${trialSeed})` : ''}`,
        onclick: guard(() => {
          if (trialSeed >= 0) setWorldSeedInputs(trialSeed);
          openCircuit(circuit, { resetCamera: false, actions: suite[idx]?.actions || [], seed: trialSeed });
          seekTimeline(jumpGt);
          toast(`${o.name} at GT ${jumpGt}${trialSeed > 0 ? ` (seed ${trialSeed})` : ''}. Use Trace on a block to see why it changed.`);
        }),
      },
      icon(o.passed ? 'check' : 'x'),
      h('span', { class: 'main' }, o.name, h('span', { class: 'sub' }, o.detail)),
      h('span', { class: 'aside' }, failed ? `GT ${o.fail_gt}` : (o.passed ? 'PASS' : 'FAIL')));
    }));
  });
}

async function runSeedSweepUI() {
  if (!state.circuit) return;
  let baseTrials;
  try {
    baseTrials = state.trialMode === 'code' ? parseTrialJson() : state.visualTrials;
  } catch (err) {
    toast(`Invalid trial JSON: ${err.message}`, 4000);
    return;
  }
  if (!baseTrials.length) return toast('Add at least one trial first.');

  const circuit = state.circuit;
  const seeds = [1, 2, 3, 4, 5, 6, 7, 8];
  await withBusy('btnSeedSweep', 'Sweeping 8...', async () => {
    const t0 = performance.now();
    const seedResults = [];
    for (let i = 0; i < seeds.length; i++) {
      const s = seeds[i];
      const seededTrials = baseTrials.map((tr) => ({
        ...tr,
        seed: s,
        world_seed: s,
      }));
      const rep = await state.engine.callAsync('run_trials', {
        circuit,
        trials: seededTrials,
        version: state.version,
        max_threads: 1,
        world_seed: s,
        bedrock_seed: s,
      });
      const outcomes = rep.outcomes || [];
      const failIdx = outcomes.findIndex((o) => !o.passed);
      const firstFail = failIdx >= 0 ? outcomes[failIdx] : null;
      const targetTrial = failIdx >= 0 ? seededTrials[failIdx] : seededTrials[0];
      const jumpGt = firstFail && firstFail.fail_gt !== null && firstFail.fail_gt !== undefined
        ? firstFail.fail_gt
        : (targetTrial?.total_ticks || 40);
      seedResults.push({
        seed: s,
        passed: (rep.failed ?? 0) === 0,
        passedCount: rep.passed ?? outcomes.filter((o) => o.passed).length,
        totalCount: rep.total ?? outcomes.length,
        jumpGt,
        failGt: firstFail?.fail_gt ?? null,
        actions: targetTrial?.actions || [],
        detail: firstFail
          ? `${firstFail.name}: ${firstFail.detail || 'failed'}`
          : `${rep.passed ?? outcomes.length}/${rep.total ?? outcomes.length} trials passed`,
      });
    }
    const elapsedMs = performance.now() - t0;
    const passedSeeds = seedResults.filter((r) => r.passed).length;
    const allPass = passedSeeds === seeds.length;

    $('trialStats').textContent = allPass
      ? `${passedSeeds}/${seeds.length} seeds passed (${elapsedMs.toFixed(0)} ms)`
      : `${passedSeeds}/${seeds.length} seeds passed — click failing seed to debug`;
    $('trialStats').dataset.tone = allPass ? 'pass' : 'fail';
    const qt = $('btnQuickTest');
    if (qt) {
      qt.dataset.tone = allPass ? 'pass' : 'fail';
      $('quickTestLabel').textContent = allPass ? `Seeds ${passedSeeds}/${seeds.length}` : `Flaky ${passedSeeds}/${seeds.length}`;
    }

    $('trialResultsList').replaceChildren(...seedResults.map((r) => h('button', {
      class: `list-item ${r.passed ? 'pass' : 'fail'}`,
      title: `Open world_seed=${r.seed} at GT ${r.jumpGt} in 3D Time-Travel`,
      onclick: guard(() => {
        setWorldSeedInputs(r.seed);
        openCircuit(circuit, { resetCamera: false, actions: r.actions, seed: r.seed });
        seekTimeline(r.jumpGt);
        toast(`Seed ${r.seed} at GT ${r.jumpGt} (${r.passed ? 'PASS' : 'FAIL'}). Use Trace or Wave to inspect.`);
      }),
    },
    icon(r.passed ? 'check' : 'x'),
    h('span', { class: 'main' }, `world_seed = ${r.seed}`, h('span', { class: 'sub' }, r.detail)),
    h('span', { class: 'aside' }, r.failGt !== null ? `GT ${r.failGt}` : (r.passed ? 'PASS' : 'FAIL')))));
  });
}

// --- Spec-Free Multi-Version Diff (3 Core or All 12 Minecraft Eras, Blocks + Entities + Inventories) ---
const DIFF_CORE_VERSIONS = [
  { id: 'java_1_21_4', label: 'Java 1.21.4' },
  { id: 'java_26_1', label: 'Java 26.1' },
  { id: 'bedrock_1_21', label: 'Bedrock 1.21' },
];

function getDiffVersionsList(scope = state.diffScope) {
  if (scope !== 'all') return DIFF_CORE_VERSIONS;
  const allIds = state.allVersions.length
    ? state.allVersions.map((v) => v.version)
    : Object.keys(VERSION_LABELS);
  const baseId = allIds.includes('java_1_21_4') ? 'java_1_21_4' : allIds[0];
  const ordered = [baseId, ...allIds.filter((id) => id !== baseId)];
  return ordered.map((id) => ({
    id,
    label: (VERSION_LABELS[id] || id).replace(/^Java\s+/, 'J '),
  }));
}

function blockDiffSig(b) {
  if (!b) return 'air';
  return JSON.stringify([
    b.type || '',
    b.facing || '',
    b.attached || '',
    b.powered ? 1 : 0,
    b.lit ? 1 : 0,
    b.extended ? 1 : 0,
    b.power | 0,
    b.output | 0,
    b.signal | 0,
    (b.open || b.props?.open === 'true') ? 1 : 0,
    b.delay || 0,
    b.mode || '',
    b.locked ? 1 : 0,
    b.kind || '',
    b.inverted ? 1 : 0,
    b.triggered ? 1 : 0,
    b.progress || 0,
    b.extending ? 1 : 0,
    b.moved?.type || '',
    b.props ? Object.entries(b.props).sort(([a], [c]) => a.localeCompare(c)) : null,
  ]);
}

function entityDiffSig(entities) {
  if (!entities || !entities.length) return '';
  return entities.map((e) => {
    const p = e.pos || [0, 0, 0];
    const rx = Math.round((Number(p[0]) || 0) * 20);
    const ry = Math.round((Number(p[1]) || 0) * 20);
    const rz = Math.round((Number(p[2]) || 0) * 20);
    return `${e.type || e.kind || ''}|${e.mob || ''}|${e.item || ''}|${e.count || 0}|${rx},${ry},${rz}|${Math.round(e.health ?? 0)}|${e.sheared ? 1 : 0}|${e.baby ? 1 : 0}|${e.inventory?.total_items ?? ''}`;
  }).sort().join(';');
}

function inventoryDiffSig(inventories) {
  if (!inventories || !inventories.length) return '';
  return inventories.map((iv) => {
    const slots = (iv.slots || [])
      .map((s) => `${s.slot}:${s.item}:${s.count}`)
      .sort()
      .join(',');
    return `${(iv.pos || []).join(',')}|${iv.signal ?? ''}|${iv.total_items ?? ''}|${slots}`;
  }).sort().join(';');
}

function diffSimulatedBlocks(blocksA, blocksB) {
  const mapA = new Map();
  const mapB = new Map();
  for (const b of blocksA || []) if (b?.pos && b.type !== 'air') mapA.set(posStr(b.pos), b);
  for (const b of blocksB || []) if (b?.pos && b.type !== 'air') mapB.set(posStr(b.pos), b);
  const coords = [];
  const seen = new Set();
  for (const [k, a] of mapA) {
    seen.add(k);
    const b = mapB.get(k);
    if (!b || blockDiffSig(a) !== blockDiffSig(b)) coords.push(a.pos);
  }
  for (const [k, b] of mapB) {
    if (seen.has(k)) continue;
    coords.push(b.pos);
  }
  return coords;
}

function findFirstTraceDivergence(traceA, traceB) {
  const n = Math.min(traceA?.length || 0, traceB?.length || 0);
  for (let i = 0; i < n; i++) {
    const oa = traceA[i]?.outputs || {};
    const ob = traceB[i]?.outputs || {};
    const keys = new Set([...Object.keys(oa), ...Object.keys(ob)]);
    for (const k of keys) {
      if ((oa[k] ?? 0) !== (ob[k] ?? 0)) {
        return { gt: traceA[i].gt ?? i, port: k, baseVal: oa[k] ?? 0, otherVal: ob[k] ?? 0 };
      }
    }
  }
  return null;
}

async function runVersionDiff(ticks = 40, scope = state.diffScope) {
  if (!state.circuit) return null;
  const circuit = state.circuit;
  const seed = getSelectedWorldSeed();
  const versions = getDiffVersionsList(scope);
  const baseVerId = versions[0].id;
  const simFor = async (version, nTicks, schedule, withTrace = false) => {
    const payload = { circuit, version, ticks: nTicks, trace: withTrace };
    if (schedule && schedule.length) payload.schedule = schedule;
    if (seed > 0) {
      payload.world_seed = seed;
      payload.bedrock_seed = seed;
    }
    return state.engine.callAsync('simulate', payload);
  };

  const evaluateSchedule = async (schedule) => {
    const runs = {};
    for (const v of versions) {
      runs[v.id] = await simFor(v.id, ticks, schedule, true);
    }
    const base = runs[baseVerId];
    const baseEntSig = entityDiffSig(base.entities);
    const baseInvSig = inventoryDiffSig(base.final_circuit?.inventories || base.inventories);
    const results = [];
    let anyDiv = false;
    for (const v of versions) {
      if (v.id === baseVerId) {
        results.push({ ...v, baseline: true, diverged: false, firstGt: null, coords: [], outputDiff: null, entDiff: false, invDiff: false });
        continue;
      }
      const cur = runs[v.id];
      const traceDiff = findFirstTraceDivergence(base.trace, cur.trace);
      const finalCoords = diffSimulatedBlocks(base.final_circuit?.blocks, cur.final_circuit?.blocks);
      const entDiff = entityDiffSig(cur.entities) !== baseEntSig;
      const invDiff = inventoryDiffSig(cur.final_circuit?.inventories || cur.inventories) !== baseInvSig;
      const diverged = !!traceDiff || finalCoords.length > 0 || entDiff || invDiff;
      if (diverged) anyDiv = true;
      results.push({
        ...v,
        baseline: false,
        diverged,
        firstGt: traceDiff ? traceDiff.gt : null,
        coords: finalCoords,
        outputDiff: traceDiff,
        entDiff,
        invDiff,
      });
    }
    return { results, anyDiv, schedule };
  };

  return withBusy('btnDiffVersions', scope === 'all' ? 'Diffing 12...' : 'Diffing...', async () => {
    const t0 = performance.now();
    let evalRes = await evaluateSchedule([]);
    let autoPulseLabel = '';
    if (!evalRes.anyDiv && (circuit.inputs || []).length > 0) {
      const inp = circuit.inputs[0];
      const pulseVal = (inp.kind === 'analog' || inp.analog) ? 15 : 1;
      const pulsed = await evaluateSchedule([{ gt: 1, port: inp.name, value: pulseVal }]);
      if (pulsed.anyDiv) {
        evalRes = pulsed;
        autoPulseLabel = ` (with ${inp.name}=${pulseVal} @ GT 1)`;
      }
    }

    // Binary-search exact earliest diverging tick for each diverging version
    const allCoordMap = new Map();
    let globalFirstGt = null;
    for (const r of evalRes.results) {
      if (!r.diverged) continue;
      let lo = 1;
      let hi = r.firstGt !== null ? Math.max(1, r.firstGt) : ticks;
      let bestGt = hi;
      let bestCoords = r.coords;
      while (lo <= hi) {
        const mid = (lo + hi) >> 1;
        const [rb, ro] = await Promise.all([
          simFor(baseVerId, mid, evalRes.schedule, false),
          simFor(r.id, mid, evalRes.schedule, false),
        ]);
        const cMid = diffSimulatedBlocks(rb.final_circuit?.blocks, ro.final_circuit?.blocks);
        const outDiffMid = JSON.stringify(rb.outputs || {}) !== JSON.stringify(ro.outputs || {});
        const entDiffMid = entityDiffSig(rb.entities) !== entityDiffSig(ro.entities);
        const invDiffMid = inventoryDiffSig(rb.final_circuit?.inventories || rb.inventories) !== inventoryDiffSig(ro.final_circuit?.inventories || ro.inventories);
        if (cMid.length > 0 || outDiffMid || entDiffMid || invDiffMid) {
          bestGt = mid;
          if (cMid.length > 0) bestCoords = cMid;
          hi = mid - 1;
        } else {
          lo = mid + 1;
        }
      }
      r.firstGt = bestGt;
      if (bestCoords.length) r.coords = bestCoords;
      if (globalFirstGt === null || bestGt < globalFirstGt) globalFirstGt = bestGt;
      for (const pos of r.coords) allCoordMap.set(posStr(pos), pos);
    }

    const elapsedMs = performance.now() - t0;
    const allCoords = Array.from(allCoordMap.values());
    state.renderer.setDiffHighlights(allCoords);
    const nVers = versions.length;

    const box = $('versionDiffBox');
    if (box) {
      const cardChildren = [
        h('div', { class: 'vdiff-row' },
          h('span', { class: 'status', 'data-tone': evalRes.anyDiv ? 'fail' : 'pass' },
            evalRes.anyDiv ? `Diverged @ GT ${globalFirstGt} (${evalRes.results.filter((r) => r.diverged).length}/${nVers - 1})` : `All ${nVers} versions match (${ticks} GT)`),
          h('span', { class: 'meta mono' }, `${elapsedMs.toFixed(1)} ms`)),
      ];
      if (autoPulseLabel) {
        cardChildren.push(h('div', { class: 'hint' }, `Auto-stimulated${autoPulseLabel}`));
      }
      for (const r of evalRes.results) {
        const parts = [];
        if (r.coords.length) parts.push(plural(r.coords.length, 'block'));
        if (r.outputDiff) parts.push(`${r.outputDiff.port}: ${r.outputDiff.baseVal} vs ${r.outputDiff.otherVal}`);
        if (r.entDiff) parts.push('entities');
        if (r.invDiff) parts.push('inventory');
        const detail = r.baseline
          ? 'Baseline'
          : (r.diverged ? `GT ${r.firstGt}${parts.length ? ` · ${parts.join(' · ')}` : ''}` : 'Identical');
        cardChildren.push(h('div', { class: 'vdiff-row' },
          h('strong', {}, r.label),
          h('span', { class: 'mono', style: r.diverged ? 'color: var(--fail);' : 'color: var(--dim);' }, detail)));
      }
      if (allCoords.length) {
        const shown = allCoords.slice(0, 12);
        cardChildren.push(h('div', { class: 'vdiff-coords' },
          ...shown.map((pos) => h('button', {
            class: 'sm mono',
            title: `Focus diverging block at (${fmtPos(pos)})`,
            onclick: () => {
              state.renderer.focusBlock(pos);
              updateInspector(pos);
            },
          }, `(${fmtPos(pos)})`)),
          allCoords.length > shown.length ? h('span', { class: 'meta mono' }, `+${allCoords.length - shown.length} more`) : null));
      }
      if (evalRes.anyDiv && globalFirstGt !== null) {
        const firstDivVer = evalRes.results.find((r) => r.diverged);
        cardChildren.push(h('div', { class: 'row compact' },
          h('button', {
            class: 'sm primary',
            onclick: guard(() => {
              const actions = (evalRes.schedule || []).map((s) => ({ gt: s.gt, type: 'set_input', port: s.port, value: s.value }));
              openCircuit(circuit, { resetCamera: false, actions, seed });
              seekTimeline(globalFirstGt);
              state.renderer.setDiffHighlights(allCoords);
              if (allCoords[0]) state.renderer.focusBlock(allCoords[0]);
              toast(`Jumped to first diverging tick GT ${globalFirstGt}`);
            }),
          }, `Jump to GT ${globalFirstGt}`),
          firstDivVer ? h('button', {
            class: 'sm',
            onclick: guard(() => {
              state.version = firstDivVer.id;
              if ($('versionSelect')) $('versionSelect').value = firstDivVer.id;
              const actions = (evalRes.schedule || []).map((s) => ({ gt: s.gt, type: 'set_input', port: s.port, value: s.value }));
              openCircuit(circuit, { resetCamera: false, actions, seed });
              seekTimeline(globalFirstGt);
              state.renderer.setDiffHighlights(allCoords);
              toast(`Switched to ${firstDivVer.label} at GT ${globalFirstGt}`);
            }),
          }, `View in ${firstDivVer.label}`) : null,
          h('button', {
            class: 'sm',
            onclick: () => { state.renderer.setDiffHighlights([]); toast('Cleared diff highlights'); },
          }, 'Clear')));
      }
      box.hidden = false;
      box.replaceChildren(h('div', { class: 'vdiff-card' }, ...cardChildren));
    }

    showVerdict(!evalRes.anyDiv,
      evalRes.anyDiv ? `Version diff (${nVers}): DIVERGED @ GT ${globalFirstGt}` : `Version diff (${nVers}): IDENTICAL (${ticks} GT)`,
      ...evalRes.results.map((r) => `${(r.diverged ? 'DIFF' : 'OK  ')}  ${r.label.padEnd(16)} ${r.baseline ? 'baseline' : (r.diverged ? `GT ${r.firstGt} (${plural(r.coords.length, 'block')}${r.entDiff ? ', ent' : ''}${r.invDiff ? ', inv' : ''})` : 'matches')}`));
    toast(evalRes.anyDiv
      ? `Version divergence at GT ${globalFirstGt} (${plural(allCoords.length, 'block')} highlighted)`
      : `Identical across all ${nVers} versions (${ticks} GT)`);
    return { ...evalRes, firstGt: globalFirstGt, coords: allCoords };
  });
}

// --- Verification, 12-Version Diff, World Logic, Hill-Climb & Headed Minecraft Bridge ---
function showVerdict(ok, title, ...lines) {
  $('verifyOutput').replaceChildren(
    h('span', { class: 'status', 'data-tone': ok ? 'pass' : 'fail' }, title),
    `\n${lines.filter(Boolean).join('\n')}`,
  );
}

async function runFormalCheck(kind) {
  if (!state.circuit) return;
  const spec = $('specInput').value.trim();
  const { circuit, version } = state;
  try {
    if (kind === 'tt') {
      const r = state.engine.call('verify_truth_table', { circuit, version, spec });
      showVerdict(r.verified, `Truth table: ${r.verified ? 'VERIFIED' : 'FAILED'}`,
        `Rules          ${VERSION_LABELS[version] || version}`,
        `Vectors        ${r.passed}/${r.total} passed`,
        `Worst latency  ${r.worst_latency_gt} GT`,
        `DRC errors     ${r.drc.error_count}`);
    } else if (kind === 'sat') {
      await withBusy('btnVerifySat', 'Proving...', async () => {
        const r = await state.engine.callAsync('verify_symbolic_sat', { circuit, spec });
        showVerdict(r.verified, `SAT proof: ${r.verified ? 'EQUIVALENT (UNSAT)' : r.status}`,
          `CNF variables  ${r.cnf_vars}`,
          `Clauses        ${r.cnf_clauses}`,
          `Gates          ${r.gate_count}`,
          r.notes);
      });
    } else if (kind === 'hazards') {
      const r = state.engine.call('verify_hazards', { circuit });
      showVerdict(r.glitch_free, `Hazards: ${r.glitch_free ? 'GLITCH-FREE' : `${r.hazard_count} FOUND`}`,
        `Transitions    ${r.transitions_tested} tested`);
    } else if (kind === 'tile') {
      const r = state.engine.call('verify_tileable', { circuit, stride: [0, 0, 1] });
      showVerdict(r.tileable, `1-wide tiling: ${r.tileable ? 'TILEABLE' : 'NOT TILEABLE'}`,
        `Collisions     ${r.collision_count}`,
        `Crosstalk      ${r.crosstalk_count}`);
    } else if (kind === 'cross') {
      await withBusy('btnCrossVersion', 'Comparing...', async () => {
        const requireDrc = $('chkCrossVersionStrictDrc') ? $('chkCrossVersionStrictDrc').checked : true;
        const r = await state.engine.callAsync('verify_cross_version', { circuit, spec, require_drc: requireDrc });
        const entries = r.entries || [];
        showVerdict(r.all_verified, `Versions: ${entries.filter((e) => e.verified).length}/${entries.length} PASS${requireDrc ? ' (Strict DRC)' : ''}`,
          ...entries.map((e) => {
            const name = VERSION_LABELS[e.version] || e.version;
            const why = String(e.reason).replace(/^PASS \((.*)\)$/, '$1').replace(/^VERSION_UNSUPPORTED: /, '').replace(/ \(target=[^)]*\)$/, '');
            return `${e.verified ? 'PASS' : 'FAIL'}  ${name.padEnd(16)} ${why}`;
          }));
        // Outline the block types whose behaviour differs between versions if any version diverges
        const VERSION_SENSITIVE_TYPES = new Set([
          'piston', 'sticky_piston', 'glass', 'honey', 'copper_bulb', 'comparator', 'observer', 'container',
          'crafter', 'sculk_sensor', 'calibrated_sculk_sensor', 'rail', 'powered_rail', 'detector_rail',
          'activator_rail', 'tnt', 'dispenser', 'dropper',
        ]);
        const sensitive = r.all_verified ? [] : (circuit.blocks || [])
          .filter((b) => VERSION_SENSITIVE_TYPES.has(b.type))
          .map((b) => b.pos);
        state.renderer.setDiffHighlights(sensitive);
        if (sensitive.length) toast(`Outlined ${plural(sensitive.length, 'version-sensitive block')}`);
      });
    }
  } catch (err) {
    $('verifyOutput').textContent = `Error: ${err.message}`;
  }
}

// --- Wave 16 UX Superpower 2: Multi-Port Truth-Table & Propagation-Delay Matrix ---
function delayMatrixToMarkdown(dm) {
  if (!dm || !dm.rows?.length) return '';
  const headers = [...dm.inputs, ...dm.outputs, 'Settle GT', 'Hazards'];
  const lines = [
    `| ${headers.join(' | ')} |`,
    `| ${headers.map(() => '---').join(' | ')} |`,
  ];
  for (const r of dm.rows) {
    const vals = [
      ...dm.inputs.map((n) => String(r.inVals[n] ?? 0)),
      ...dm.outputs.map((n) => String(r.outVals[n] ?? 0)),
      String(r.settleGt),
      r.hazards > 0 ? `${r.hazards}` : '0',
    ];
    lines.push(`| ${vals.join(' | ')} |`);
  }
  return lines.join('\n');
}

function delayMatrixToCsv(dm) {
  if (!dm || !dm.rows?.length) return '';
  const esc = (v) => {
    const s = String(v);
    return /[",\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
  };
  const headers = [...dm.inputs, ...dm.outputs, 'settle_gt', 'hazards'];
  const lines = [headers.map(esc).join(',')];
  for (const r of dm.rows) {
    lines.push([
      ...dm.inputs.map((n) => r.inVals[n] ?? 0),
      ...dm.outputs.map((n) => r.outVals[n] ?? 0),
      r.settleGt,
      r.hazards,
    ].map(esc).join(','));
  }
  return lines.join('\n');
}

function injectDelayMatrixRow(dm, rowIdx) {
  const r = dm?.rows?.[rowIdx];
  if (!r || !state.circuit) return;
  stopPlayback();
  const actions = dm.inputs.map((port) => ({ gt: 0, type: 'set_input', port, value: r.inVals[port] ? 1 : 0 }));
  openCircuit(state.circuit, { resetCamera: false, actions, preserveLightOverlay: state.lightOverlayActive });
  const targetGt = Math.max(1, Math.min(dm.maxGt || 60, (r.settleGt | 0) + 2));
  seekTimeline(targetGt);
  const tbody = $('delayMatrixBox')?.querySelector('tbody');
  if (tbody) {
    for (let i = 0; i < tbody.children.length; i++) {
      tbody.children[i].classList.toggle('is-active', i === rowIdx);
    }
  }
  const vecStr = dm.inputs.map((n) => `${n}=${r.inVals[n]}`).join(' ');
  toast(`Injected [${vecStr}] and sought to GT ${targetGt} (settled @ ${r.settleGt} GT)`);
}

function renderDelayMatrixUi(dm) {
  const box = $('delayMatrixBox');
  if (!box) return;
  if (!dm || !dm.rows?.length) {
    box.hidden = true;
    box.replaceChildren();
    return;
  }
  const worstGt = dm.worstSettleGt ?? 0;
  const hazCount = dm.totalHazards ?? 0;
  const metaTxt = `${dm.rows.length} vectors · worst ${worstGt} GT · ${hazCount ? `${hazCount} hazards` : 'glitch-free'}${dm.truncated ? ' (first 6 inputs)' : ''}`;
  const head = h('div', { class: 'delay-matrix-head' },
    h('span', { class: 'delay-matrix-meta' }, metaTxt),
    h('div', { class: 'row compact' },
      h('button', {
        type: 'button',
        class: 'sm',
        title: 'Copy Delay Matrix as Markdown table',
        onclick: async () => {
          const md = delayMatrixToMarkdown(dm);
          try {
            await navigator.clipboard.writeText(md);
            toast('Copied Delay Matrix Markdown');
          } catch {
            toast('Clipboard unavailable', 2500);
          }
        },
      }, 'Copy MD'),
      h('button', {
        type: 'button',
        class: 'sm',
        title: 'Download Delay Matrix as CSV',
        onclick: () => {
          const csv = delayMatrixToCsv(dm);
          const fn = `${fileBase(state.circuit?.name)}_delay_matrix.csv`;
          downloadBlob(new Blob([csv], { type: 'text/csv;charset=utf-8' }), fn);
          toast(`Exported ${fn}`);
        },
      }, 'Export CSV')));

  const thead = h('thead', {},
    h('tr', {},
      ...dm.inputs.map((n) => h('th', { title: `Input ${n}` }, n)),
      ...dm.outputs.map((n) => h('th', { title: `Output ${n}` }, n)),
      h('th', { class: 'dm-num' }, 'Settle'),
      h('th', { class: 'dm-num' }, 'Haz')));

  const tbody = h('tbody', {}, ...dm.rows.map((r, idx) => h('tr', {
    title: 'Click row to inject this vector and seek to settle GT',
    onclick: guard(() => injectDelayMatrixRow(dm, idx)),
  },
    ...dm.inputs.map((n) => h('td', {}, String(r.inVals[n] ?? 0))),
    ...dm.outputs.map((n) => h('td', {}, String(r.outVals[n] ?? 0))),
    h('td', { class: 'dm-num' }, `${r.settleGt} GT`),
    h('td', { class: `dm-num ${r.hazards > 0 ? 'dm-haz-warn' : 'dm-haz-ok'}` }, r.hazards > 0 ? `${r.hazards}` : '0'))));

  box.replaceChildren(head, h('div', { class: 'delay-matrix-wrap' }, h('table', { class: 'delay-matrix-table' }, thead, tbody)));
  box.hidden = false;
}

function runDelayMatrix({ maxGt = 50, maxInputs = 6 } = {}) {
  if (!state.circuit || !state.engine) {
    toast('Load a circuit first.');
    return null;
  }
  const allIn = Array.isArray(state.circuit.inputs) ? state.circuit.inputs : [];
  const allOut = Array.isArray(state.circuit.outputs) ? state.circuit.outputs : [];
  if (!allIn.length) {
    toast('Circuit has no Input ports for Delay Matrix.');
    return null;
  }
  const cappedInputs = allIn.slice(0, Math.max(1, Math.min(6, maxInputs)));
  const inNames = cappedInputs.map((p) => p.name);
  const outNames = allOut.map((p) => p.name);
  const numVec = 1 << inNames.length;
  const rows = [];
  let worstSettleGt = 0;
  let totalHazards = 0;
  const simTicks = Math.max(4, Math.min(120, Number(maxGt) || 50));

  for (let mask = 0; mask < numVec; mask++) {
    const inVals = {};
    const actions = [];
    for (let bi = 0; bi < inNames.length; bi++) {
      const bit = (mask >> (inNames.length - 1 - bi)) & 1;
      inVals[inNames[bi]] = bit;
      actions.push({ gt: 0, type: 'set_input', port: inNames[bi], value: bit });
    }
    let tid = null;
    try {
      const opened = state.engine.call('timeline_open', {
        circuit: state.circuit,
        version: state.version,
        keyframe_interval: 64,
        actions,
      });
      tid = opened.timeline_id;
      let curOut = opened.state?.outputs || {};
      const prevOut = {};
      const transitions = {};
      for (const on of outNames) {
        prevOut[on] = Number(curOut[on] ?? 0);
        transitions[on] = 0;
      }
      let settleGt = 0;
      let stableStreak = 0;
      for (let gt = 1; gt <= simTicks; gt++) {
        const st = state.engine.call('timeline_step', { timeline_id: tid, ticks: 1 });
        curOut = st?.outputs || {};
        let changed = false;
        for (const on of outNames) {
          const nv = Number(curOut[on] ?? 0);
          if (nv !== prevOut[on]) {
            prevOut[on] = nv;
            transitions[on]++;
            changed = true;
          }
        }
        if (changed) {
          settleGt = gt;
          stableStreak = 0;
        } else {
          stableStreak++;
          if (stableStreak >= 12 && gt >= 16) break;
        }
      }
      let hazards = 0;
      for (const on of outNames) {
        if (transitions[on] >= 2) hazards += transitions[on] - 1;
      }
      const outVals = {};
      for (const on of outNames) outVals[on] = prevOut[on];
      if (settleGt > worstSettleGt) worstSettleGt = settleGt;
      totalHazards += hazards;
      rows.push({ mask, inVals, outVals, settleGt, hazards });
    } finally {
      if (tid !== null) {
        try { state.engine.call('timeline_close', { timeline_id: tid }); } catch {}
      }
    }
  }

  const dm = {
    circuit: state.circuit.name || 'circuit',
    version: state.version,
    inputs: inNames,
    outputs: outNames,
    maxGt: simTicks,
    truncated: allIn.length > inNames.length,
    worstSettleGt,
    totalHazards,
    rows,
  };
  state.lastDelayMatrix = dm;
  renderDelayMatrixUi(dm);
  showVerdict(totalHazards === 0,
    `Delay Matrix: ${rows.length} vectors (${inNames.length} in -> ${outNames.length} out)`,
    `Worst settle   ${worstSettleGt} GT`,
    `Glitch hazards ${totalHazards === 0 ? '0 (glitch-free)' : `${totalHazards} detected`}`,
    'Click any row above to inject inputs & seek viewport.');
  return dm;
}

function setLightOverlayActive(active) {
  state.lightOverlayActive = !!active;
  const topBtn = $('btnLightOverlay');
  if (topBtn) topBtn.setAttribute('aria-pressed', String(state.lightOverlayActive));
  const cardBtn = $('btnToggleLightOverlayCard');
  if (cardBtn) {
    cardBtn.setAttribute('aria-pressed', String(state.lightOverlayActive));
    cardBtn.textContent = state.lightOverlayActive ? 'Hide 3D overlay' : 'Toggle 3D overlay';
  }
  if (!state.lightOverlayActive) {
    state.renderer?.setLightOverlay(null);
  }
}

const BEACON_TINT_HEX = {
  white: '#f9fffe', orange: '#f9801d', magenta: '#c74ebd', light_blue: '#3ab3da',
  yellow: '#fed83d', lime: '#80c71f', pink: '#f38baa', gray: '#474f52',
  light_gray: '#9d9d97', cyan: '#169c9c', purple: '#8932b8', blue: '#3c44aa',
  brown: '#835432', green: '#5e7c16', red: '#b02e26', black: '#1d1d21',
};

const WORLD_LOGIC_OBJECTIVE_META = {
  spawn_proof: {
    steps: 200,
    diffLabel: 'Spawn-proof',
    helper: 'Places minimal light or spawn-proof blocks over dark cells without altering existing structure.',
  },
  min_lights: {
    steps: 15000,
    diffLabel: 'Fewest lanterns',
    helper: 'Simulated annealing search for the minimum lantern count that eliminates every spawnable dark cell.',
  },
  mob_farm: {
    steps: 8000,
    diffLabel: 'Mob farm',
    helper: 'Searches roof/platform layouts to maximize creeper-only dark cells and spawns/hr while minimizing block cost.',
  },
  mob_farm_patch: {
    steps: 200,
    diffLabel: 'Mob farm patch',
    helper: 'Patches exterior light/roof spawn leaks around an existing mob farm while keeping interior pads dark.',
  },
  crop_layout: {
    steps: 1500,
    diffLabel: 'Crop layout',
    helper: 'Optimizes alternating wheat/carrot rows and water hydration slots for peak ripe crops/hr (Minecraft growth rules).',
  },
};

function syncWorldLogicObjectiveUi() {
  const obj = $('worldLogicObjective')?.value || 'spawn_proof';
  const meta = WORLD_LOGIC_OBJECTIVE_META[obj] || WORLD_LOGIC_OBJECTIVE_META.spawn_proof;
  if ($('worldLogicSteps')) $('worldLogicSteps').value = String(meta.steps);
  if ($('worldLogicHelper')) $('worldLogicHelper').textContent = meta.helper;
}

function renderWorldLogicSummary(rep, optMeta = null, optRes = null) {
  const box = $('worldLogicSummary');
  if (!box) return;
  const bcCard = $('worldBeaconConduitCard');
  if (!rep) {
    box.replaceChildren(hint(WORLD_LOGIC_IDLE));
    if (bcCard) {
      bcCard.hidden = true;
      bcCard.classList.add('hidden');
      bcCard.replaceChildren();
    }
    return;
  }
  const detectors = rep.daylight_detectors || [];
  const daylightVal = detectors.length
    ? detectors.map((d) => `SS ${d.expected_signal}${d.inverted ? ' inv' : ''}`).join(', ')
    : '0';
  const fluidGens = rep.fluid_generators || [];
  const fluidVal = fluidGens.length
    ? `${fluidGens.length} (${[...new Set(fluidGens.map((g) => g.product))].join(', ')})`
    : '0';
  const enchTables = Array.isArray(rep.enchanting_tables) ? rep.enchanting_tables : [];
  const rows = [
    kvRow('Spawn cells', String(rep.total_spawnable_cells ?? 0)),
    kvRow('Creeper-only', String(rep.creeper_only_cells ?? 0)),
    kvRow('Leaks', String(rep.leak_spawn_cells ?? 0)),
    kvRow('Spawns/hr', Math.round(rep.estimated_spawns_per_hour ?? 0).toLocaleString()),
    kvRow('Daylight', daylightVal),
    kvRow('Fluid gens', fluidVal),
  ];
  if (enchTables.length) {
    const maxEnch = enchTables.reduce((m, t) => Math.max(m, Number(t.max_level ?? t.level ?? 0)), 0);
    rows.push(kvRow('Enchanting', `${enchTables.length} (peak Lv ${maxEnch})`));
  }
  const activeOpt = optRes || state.lastWorldLogicOpt?.res || null;
  if (activeOpt?.objective === 'crop_layout' && activeOpt.best_crop_layout) {
    const ic = activeOpt.initial_crop_layout || {};
    const bc = activeOpt.best_crop_layout;
    rows.unshift(
      kvRow('Yield', `${Number(ic.ripe_crops_per_hour ?? 0).toFixed(1)} -> ${Number(bc.ripe_crops_per_hour ?? 0).toFixed(1)} ripe/h`),
      kvRow('Crops', `${bc.planted_crops ?? 0} (${bc.wheat_count ?? 0} wheat, ${bc.carrot_count ?? 0} carrot)`),
      kvRow('Hydration', `${bc.hydrated_crops ?? 0} hydrated, ${bc.water_count ?? 0} water, ${bc.penalized_crops ?? 0} penalized`),
    );
  } else if (activeOpt?.objective === 'min_lights' && activeOpt.best_min_lights) {
    const im = activeOpt.initial_min_lights || {};
    const bm = activeOpt.best_min_lights;
    rows.unshift(
      kvRow('Lanterns', `${bm.lanterns_placed ?? 0} placed (${bm.total_light_sources ?? 0} total lights)`),
      kvRow('Dark cells', `${im.spawnable_dark_cells ?? 0} -> ${bm.spawnable_dark_cells ?? 0} (${bm.is_spawn_proof ? 'SPAWN-PROOF' : 'UNPROOFED'})`),
    );
  }
  if (optMeta) {
    rows.unshift(kvRow('Result', optMeta));
  }
  box.replaceChildren(h('dl', { class: 'kv' }, ...rows));

  // Live World-Logic Beacon, Conduit & Enchanting Table Inspector Card
  if (bcCard) {
    const beacons = Array.isArray(rep.beacons) ? rep.beacons : [];
    const conduits = Array.isArray(rep.conduits) ? rep.conduits : [];
    const villages = (state.tlState?.villages || []).filter((v) => v.villagers > 0);
    if (!beacons.length && !conduits.length && !enchTables.length && !villages.length) {
      bcCard.hidden = true;
      bcCard.classList.add('hidden');
      bcCard.replaceChildren();
    } else {
      const cards = [];
      for (const b of beacons) {
        const lvl = Number(b.level || 0);
        const active = lvl > 0 && !!b.beam_clear;
        const baseTarget = lvl < 1 ? 9 : (lvl < 2 ? 34 : (lvl < 3 ? 83 : 164));
        const durGt = Number(b.effect_duration_gt || 0);
        const durSec = (durGt / 20).toFixed(1);
        const tintKey = b.tint ? String(b.tint).toLowerCase() : null;
        const tintHex = tintKey ? (BEACON_TINT_HEX[tintKey] || '#7dd3fc') : null;
        const badges = [
          h('span', { class: `wl-bc-badge mono ${active ? 'active' : ''}` }, lvl > 0 ? `Tier ${lvl}` : 'Inactive'),
          h('span', { class: `wl-bc-badge mono ${b.beam_clear ? 'accent' : 'warn'}` }, b.beam_clear ? 'Beam Clear' : 'Beam Blocked'),
        ];
        if (lvl >= 4 && b.beam_clear) {
          badges.push(h('span', { class: 'wl-bc-badge mono active' }, 'Haste II'));
        }
        const metaItems = [
          h('span', { class: 'mono' }, `(${fmtPos(b.pos)})`),
          h('span', { class: 'mono' }, `Base ${b.valid_base_blocks ?? 0}/${baseTarget}`),
          h('span', { class: 'mono' }, `Range ${b.range ?? 0}m`),
          h('span', { class: 'mono' }, `${durGt} GT (${durSec}s)`),
        ];
        if (tintKey) {
          metaItems.push(h('span', { class: 'mono' },
            h('span', { class: 'wl-bc-swatch', style: `background:${tintHex}` }),
            tintKey));
        }
        cards.push(h('button', {
          type: 'button',
          class: 'wl-bc-item',
          title: `Focus Beacon at (${fmtPos(b.pos)})`,
          onclick: () => {
            state.renderer?.focusBlock(b.pos);
            updateInspector(b.pos, true);
          },
        },
        h('div', { class: 'wl-bc-head' },
          h('span', { class: 'wl-bc-title' }, 'Beacon'),
          h('div', { class: 'wl-bc-badges' }, ...badges)),
        h('div', { class: 'wl-bc-meta' }, ...metaItems)));
      }
      for (const c of conduits) {
        const fb = Number(c.frame_blocks || 0);
        const pct = Math.max(0, Math.min(100, Math.round((fb / 42) * 100)));
        const badges = [
          h('span', { class: `wl-bc-badge mono ${c.active ? 'active' : ''}` }, c.active ? 'Active' : 'Inactive'),
          h('span', { class: `wl-bc-badge mono ${c.water_cube_ok ? 'accent' : 'warn'}` }, c.water_cube_ok ? '3x3x3 Water OK' : 'Needs 3x3x3 Water'),
        ];
        if (c.attacks_hostiles) {
          badges.push(h('span', { class: 'wl-bc-badge mono active' }, 'Attacks Hostiles'));
        }
        cards.push(h('button', {
          type: 'button',
          class: 'wl-bc-item',
          title: `Focus Conduit at (${fmtPos(c.pos)})`,
          onclick: () => {
            state.renderer?.focusBlock(c.pos);
            updateInspector(c.pos, true);
          },
        },
        h('div', { class: 'wl-bc-head' },
          h('span', { class: 'wl-bc-title' }, 'Conduit'),
          h('div', { class: 'wl-bc-badges' }, ...badges)),
        h('div', { class: 'wl-bc-bar', title: `${fb}/42 activating prismarine blocks` },
          h('div', { class: 'wl-bc-bar-fill', style: `width:${pct}%` })),
        h('div', { class: 'wl-bc-meta' },
          h('span', { class: 'mono' }, `(${fmtPos(c.pos)})`),
          h('span', { class: 'mono' }, `Frame ${fb}/42`),
          h('span', { class: 'mono' }, `Range ${c.range ?? 0}m`))));
      }
      for (const et of enchTables) {
        const shelves = Number(et.bookshelves ?? et.effective_bookshelves ?? et.valid_bookshelves ?? 0);
        const effShelves = Math.min(15, Math.max(0, shelves));
        const maxLvl = Number(et.max_level ?? et.level ?? (effShelves >= 15 ? 30 : Math.min(30, 8 + Math.floor(effShelves * 1.5))));
        const blocked = Number(et.blocked_shelves ?? et.obstructed_bookshelves ?? 0);
        const pct = Math.max(0, Math.min(100, Math.round((effShelves / 15) * 100)));
        const badges = [
          h('span', { class: `wl-bc-badge mono ${maxLvl >= 30 ? 'active' : 'accent'}` }, `Lv ${maxLvl}`),
          h('span', { class: `wl-bc-badge mono ${effShelves >= 15 ? 'active' : ''}` }, `${effShelves}/15 Shelves`),
        ];
        if (blocked > 0) {
          badges.push(h('span', { class: 'wl-bc-badge mono warn' }, `${blocked} Blocked`));
        }
        const metaItems = [
          h('span', { class: 'mono' }, `(${fmtPos(et.pos)})`),
          h('span', { class: 'mono' }, maxLvl >= 30 ? 'Max Tier Ready' : `${15 - effShelves} more for Lv 30`),
        ];
        if (et.slot_levels && Array.isArray(et.slot_levels)) {
          metaItems.push(h('span', { class: 'mono' }, `Slots ${et.slot_levels.join('/')}`));
        }
        cards.push(h('button', {
          type: 'button',
          class: 'wl-bc-item',
          title: `Focus Enchanting Table at (${fmtPos(et.pos)})`,
          onclick: () => {
            state.renderer?.focusBlock(et.pos);
            updateInspector(et.pos, true);
          },
        },
        h('div', { class: 'wl-bc-head' },
          h('span', { class: 'wl-bc-title' }, 'Enchanting Table'),
          h('div', { class: 'wl-bc-badges' }, ...badges)),
        h('div', { class: 'wl-bc-bar', title: `${effShelves}/15 active bookshelves` },
          h('div', { class: 'wl-bc-bar-fill', style: `width:${pct}%` })),
        h('div', { class: 'wl-bc-meta' }, ...metaItems)));
      }
      for (const v of villages) {
        const size = [0, 1, 2].map((i) => v.max[i] - v.min[i]).join(' x ');
        const waits = v.no_golem_because || [];
        const claimed = Object.entries(v.claimed || {}).map(([kind, at]) => plural(at.length, kind));
        cards.push(h('button', {
          type: 'button',
          class: 'wl-bc-item',
          title: `Mark where golems appear: (${fmtPos(v.golems_from)}) to (${fmtPos(v.golems_to)})`,
          onclick: () => {
            state.renderer?.setSelectionBox(v.golems_from, v.golems_to);
            state.renderer?.focusBlock(v.center);
          },
        },
        h('div', { class: 'wl-bc-head' },
          h('span', { class: 'wl-bc-title' }, 'Bedrock Village'),
          h('div', { class: 'wl-bc-badges' },
            h('span', { class: `wl-bc-badge mono ${waits.length ? 'warn' : 'active'}` }, waits.length ? 'No Golems' : 'Makes Golems'),
            h('span', { class: 'wl-bc-badge mono' }, `${v.golems_made} Made`))),
        h('div', { class: 'wl-bc-meta' },
          h('span', { class: 'mono' }, `Centre (${fmtPos(v.center)})`),
          h('span', { class: 'mono' }, size),
          h('span', { class: 'mono' }, plural(v.villagers, 'villager')),
          h('span', { class: 'mono' }, `Claimed ${claimed.join(', ')}`),
          ...waits.map((w) => h('span', {}, w)))));
      }
      bcCard.replaceChildren(...cards);
      bcCard.hidden = false;
      bcCard.classList.remove('hidden');
    }
  }
}

async function refreshWorldLogic({ updateOverlay = state.lightOverlayActive, silent = false } = {}) {
  const liveCircuit = getCurrentLiveCircuit();
  if (!state.engine || !liveCircuit) return null;
  const seq = ++state._worldLogicReqSeq;
  const environment = getSelectedWorldEnvironment();
  const rep = await state.engine.callAsync('analyze_world_logic', {
    circuit: liveCircuit,
    version: state.version,
    environment,
  });
  if (seq !== state._worldLogicReqSeq) return rep;
  state.worldLogicReport = rep;
  renderWorldLogicSummary(rep);
  if (updateOverlay && state.lightOverlayActive) {
    const cells = (rep.spawn_cells || []).map((c) => ({
      pos: c.pos,
      kind: c.is_leak
        ? 'leak'
        : ((c.spawn_classes?.length === 1 && c.spawn_classes[0] === 'creeper') ? 'creeper_only' : 'spawnable'),
      block_light: c.block_light,
      sky_light: c.sky_light,
    }));
    state.renderer?.setLightOverlay(cells);
  }
  if (!silent) {
    toast(`Light analysis: ${rep.total_spawnable_cells} spawn cells (${rep.creeper_only_cells} creeper-only, ${rep.leak_spawn_cells} leaks)`);
  }
  return rep;
}

async function toggleLightOverlayUI() {
  if (!state.circuit) return;
  if (state.lightOverlayActive) {
    setLightOverlayActive(false);
    toast('3D light & spawning overlay hidden');
    return;
  }
  setLightOverlayActive(true);
  await refreshWorldLogic({ updateOverlay: true, silent: false });
}

function applyWorldEnvironmentChange(sourceId = null) {
  const environment = getSelectedWorldEnvironment();
  if (state.circuit) state.circuit.environment = environment;
  const liveOnlyFields = new Set(['envBiome', 'envMoonPhase', 'envWeather', 'envTimeOfDay', 'envWitchHut', 'envPillagerOutpost']);
  if (state.timelineId !== null && state.engine) {
    let appliedDirect = false;
    if (sourceId && liveOnlyFields.has(sourceId)) {
      try {
        const res = state.engine.call('timeline_set_environment', {
          timeline_id: state.timelineId,
          biome: environment.biome,
          moon_phase: environment.moon_phase,
          weather: environment.weather,
          time_of_day: environment.time_of_day,
          witch_hut: environment.witch_hut,
          pillager_outpost: environment.pillager_outpost,
        });
        const nextState = res?.state || (res && Array.isArray(res.blocks) ? res : null);
        if (nextState) {
          state.tlState = nextState;
          rebuildBlockIndex(state.tlState.blocks);
          renderTimelineState(false);
          appliedDirect = true;
        } else if (res?.ok) {
          appliedDirect = true;
        }
      } catch {
        appliedDirect = false;
      }
    }
    if (!appliedDirect) {
      applyTimelineAction({ type: 'set_environment', environment });
    } else if (state.lightOverlayActive || state.worldLogicReport) {
      refreshWorldLogic({ updateOverlay: state.lightOverlayActive, silent: true }).catch(() => {});
    }
  } else if (state.lightOverlayActive || state.worldLogicReport) {
    refreshWorldLogic({ updateOverlay: state.lightOverlayActive, silent: true }).catch(() => {});
  }
}

async function runSpawnProofUI() {
  const liveCircuit = getCurrentLiveCircuit();
  if (!liveCircuit) return;
  const objective = $('worldLogicObjective')?.value || 'spawn_proof';
  const objMeta = WORLD_LOGIC_OBJECTIVE_META[objective] || WORLD_LOGIC_OBJECTIVE_META.spawn_proof;
  const rawSteps = Number($('worldLogicSteps')?.value);
  const steps = Number.isFinite(rawSteps) && rawSteps >= 10 ? Math.min(50000, Math.round(rawSteps)) : objMeta.steps;
  const allowReplace = !!$('worldLogicAllowReplace')?.checked;
  await withBusy('btnSpawnProof', 'Optimizing...', async () => {
    try {
      const original = structuredClone(liveCircuit);
      const environment = getSelectedWorldEnvironment();
      const t0 = performance.now();
      const res = await state.engine.callAsync('optimize_world_logic', {
        circuit: liveCircuit,
        version: state.version,
        environment,
        objective,
        steps,
        seed: 42,
        allow_replace_blocks: allowReplace,
      });
      const dt = performance.now() - t0;
      state.originalCircuit = original;
      state.optimizedCircuit = res.best_circuit;
      state.beforeAfterSource = 'spawn_proof';
      state.beforeAfterObjective = objective;
      state.lastWorldLogicOpt = { objective, res, elapsedMs: dt, steps, allowReplace };
      showBeforeAfter(false);
      const rep = await refreshWorldLogic({ updateOverlay: state.lightOverlayActive, silent: true });
      let optNote = '';
      let toastMsg = '';
      if (objective === 'crop_layout') {
        const bRate = res.initial_crop_layout?.ripe_crops_per_hour ?? 0;
        const aRate = res.best_crop_layout?.ripe_crops_per_hour ?? 0;
        optNote = `Crops ${bRate.toFixed(1)} -> ${aRate.toFixed(1)}/h (${res.evaluations} evals, ${dt.toFixed(0)} ms)`;
        toastMsg = `Crop layout: ${bRate.toFixed(1)} -> ${aRate.toFixed(1)} ripe/h (${plural(res.blocks_changed, 'block')} changed) -- click Show before to compare`;
      } else if (objective === 'min_lights') {
        const bDark = res.initial_min_lights?.spawnable_dark_cells ?? res.initial_spawn_proof?.spawnable_dark_cells ?? 0;
        const aDark = res.best_min_lights?.spawnable_dark_cells ?? res.best_spawn_proof?.spawnable_dark_cells ?? 0;
        const lanterns = res.best_min_lights?.lanterns_placed ?? res.blocks_changed;
        optNote = `${lanterns} lanterns, ${bDark} -> ${aDark} dark (${res.evaluations} evals, ${dt.toFixed(0)} ms)`;
        toastMsg = `Fewest lights: ${lanterns} lanterns (${bDark} -> ${aDark} dark cells) -- click Show before to compare`;
      } else if (objective === 'mob_farm' || objective === 'mob_farm_patch') {
        const bRate = res.initial_mob_farm?.creeper_spawns_per_hour ?? 0;
        const aRate = res.best_mob_farm?.creeper_spawns_per_hour ?? 0;
        const bBlk = res.initial_mob_farm?.block_count ?? 0;
        const aBlk = res.best_mob_farm?.block_count ?? 0;
        optNote = `Farm ${bRate.toFixed(0)} -> ${aRate.toFixed(0)}/h, ${bBlk} -> ${aBlk} blk (${res.evaluations} evals, ${dt.toFixed(0)} ms)`;
        toastMsg = `Mob farm: ${bRate.toFixed(0)} -> ${aRate.toFixed(0)}/h, ${bBlk} -> ${aBlk} blocks -- click Show before to compare`;
      } else {
        const beforeDark = res.initial_spawn_proof?.spawnable_dark_cells ?? 0;
        const afterDark = res.best_spawn_proof?.spawnable_dark_cells ?? 0;
        const proofed = !!res.best_spawn_proof?.is_spawn_proof;
        optNote = `${beforeDark} -> ${afterDark} dark (${res.blocks_changed} blk, ${dt.toFixed(0)} ms${proofed ? ', proof' : ''})`;
        toastMsg = proofed
          ? `Spawn-proofed: ${beforeDark} -> 0 dark cells (${plural(res.blocks_changed, 'block')} changed) -- click Show before to compare`
          : `Spawn-proof pass: ${beforeDark} -> ${afterDark} dark cells (${plural(res.blocks_changed, 'block')} changed) -- click Show before to compare`;
      }
      if (rep) renderWorldLogicSummary(rep, optNote, res);
      toast(toastMsg, 3800);
    } catch (err) {
      $('worldLogicSummary').replaceChildren(hint(`Error: ${err.message}`));
    }
  });
}

// --- Wave 20 W20-UX2: TNT Cannon Ballistic Optimizer UI ---
function fmtVec3Short(v) {
  if (!Array.isArray(v) || v.length < 3) return '--';
  return `${Number(v[0]).toFixed(1)}, ${Number(v[1]).toFixed(1)}, ${Number(v[2]).toFixed(1)}`;
}

function renderTntCannonUi(rep) {
  const badge = $('cannonStatusBadge');
  const oorBanner = $('cannonOutOfReachBanner');
  const sumEl = $('cannonSummary');
  const changesWrap = $('cannonChangesWrap');
  const shotsWrap = $('cannonShotsWrap');
  const prevBtn = $('btnPreviewCannon3d');
  const applyBtn = $('btnApplyCannon');
  if (!rep || !sumEl) return;

  const initDist = Number(rep.initial_dist ?? 0);
  const bestDist = Number(rep.best_dist ?? 0);
  const changes = Array.isArray(rep.changes) ? rep.changes : [];
  const shots = Array.isArray(rep.shots) ? rep.shots : [];

  if (badge) {
    badge.textContent = rep.out_of_reach
      ? `Out of reach (${bestDist.toFixed(1)}m)`
      : `Miss ${bestDist.toFixed(2)}m`;
  }
  if (oorBanner) {
    if (rep.out_of_reach) {
      const reason = rep.out_of_reach_reason || 'Target lies beyond cannon maximum ballistic range.';
      const farTxt = rep.furthest_impact_pos
        ? ` Furthest impact: (${fmtVec3Short(rep.furthest_impact_pos)}), max range ${Number(rep.furthest_range ?? 0).toFixed(1)}m.`
        : '';
      oorBanner.textContent = `Out of reach: ${reason}${farTxt}`;
      oorBanner.hidden = false;
    } else {
      oorBanner.hidden = true;
      oorBanner.textContent = '';
    }
  }

  sumEl.replaceChildren(h('dl', { class: 'kv' },
    kvRow('Target', `(${fmtVec3Short(rep.target)})`),
    kvRow('Miss dist', `${initDist.toFixed(2)}m -> ${bestDist.toFixed(2)}m`),
    kvRow('Best impact', `(${fmtVec3Short(rep.best_impact_pos)})`),
    kvRow('Self damage', `${Number(rep.self_damage ?? 0)} blk`),
    kvRow('Search', `${rep.evaluations ?? 0} evals${rep.exhaustive_used ? ' (exhaustive)' : ''} · ${Number(rep.elapsed_ms ?? 0).toFixed(0)} ms`),
    kvRow('Changes', `${changes.length} block${changes.length === 1 ? '' : 's'}`),
  ));

  if (changesWrap) {
    if (changes.length) {
      const thead = h('thead', {}, h('tr', {},
        h('th', {}, 'Coord'),
        h('th', {}, 'Before'),
        h('th', {}, 'After'),
      ));
      const tbody = h('tbody', {}, ...changes.map((ch) => h('tr', {
        class: 'is-clickable',
        title: `Focus block at (${fmtPos(ch.pos)})`,
        onclick: () => {
          if (Array.isArray(ch.pos)) {
            state.renderer?.focusBlock(ch.pos);
            updateInspector(ch.pos, true);
          }
        },
      },
      h('td', { class: 'mono' }, fmtPos(ch.pos)),
      h('td', { class: 'mono' }, String(ch.before || 'air')),
      h('td', { class: 'mono' }, String(ch.after || 'air')),
      )));
      changesWrap.replaceChildren(h('table', { class: 'compact-table' }, thead, tbody));
      changesWrap.hidden = false;
    } else {
      changesWrap.hidden = true;
      changesWrap.replaceChildren();
    }
  }

  if (shotsWrap) {
    if (shots.length) {
      const shown = shots.slice(-14);
      shotsWrap.replaceChildren(
        h('div', { class: 'cannon-shots-head' }, `Shot convergence (${shots.length} logged)`),
        ...shown.map((s) => h('div', { class: `cannon-shot-row mono ${s.accepted ? 'accepted' : ''}` },
          h('span', {}, `#${s.evaluation} -> (${fmtVec3Short(s.impact_pos)})`),
          h('span', {}, `miss ${Number(s.miss ?? 0).toFixed(2)}m${s.self_damage ? ` · dmg ${s.self_damage}` : ''}`),
          h('span', { class: 'cannon-shot-tag' }, s.accepted ? 'best' : 'trial'),
        )),
      );
      shotsWrap.hidden = false;
    } else {
      shotsWrap.hidden = true;
      shotsWrap.replaceChildren();
    }
  }

  if (prevBtn) {
    prevBtn.disabled = false;
    prevBtn.setAttribute('aria-pressed', String(!!state.cannonPreviewActive));
    prevBtn.textContent = state.cannonPreviewActive ? 'Hide 3D arc' : 'Preview in 3D';
  }
  if (applyBtn) {
    applyBtn.disabled = !rep.best_circuit;
  }
}

async function runTntCannonOptUI() {
  const liveCircuit = getCurrentLiveCircuit();
  if (!liveCircuit || !state.engine) {
    toast('Load a circuit first.');
    return;
  }
  const target = [
    Number($('cannonAimX')?.value ?? 36),
    Number($('cannonAimY')?.value ?? 2),
    Number($('cannonAimZ')?.value ?? 2),
  ];
  const fire_port = String($('cannonFirePort')?.value || 'FIRE').trim() || 'FIRE';
  const min_charge_tnt = Math.max(1, Math.round(Number($('cannonMinTnt')?.value ?? 1)));
  const max_charge_tnt = Math.max(min_charge_tnt, Math.round(Number($('cannonMaxTnt')?.value ?? 6)));
  const steps = Math.max(5, Math.min(2000, Math.round(Number($('cannonSteps')?.value ?? 40))));
  const reach_tolerance = Math.max(0.5, Number($('cannonReachTol')?.value ?? 3.0));
  const exhaustive = !!$('cannonExhaustive')?.checked;

  await withBusy('btnOptimizeCannon', 'Simulating...', async () => {
    try {
      const res = await state.engine.callAsync('optimize_tnt_cannon', {
        circuit: liveCircuit,
        fire_port,
        target,
        steps,
        seed: 42,
        min_charge_tnt,
        max_charge_tnt,
        reach_tolerance,
        exhaustive,
        max_shots_logged: 32,
      });
      const report = { ...res, target, fire_port };
      state.lastCannonReport = report;
      state.cannonPreviewActive = true;
      state.renderer?.setCannonTrajectory?.(report);
      renderTntCannonUi(report);
      if (report.out_of_reach) {
        toast(`TNT Cannon: target out of reach (best miss ${Number(report.best_dist ?? 0).toFixed(1)}m)`, 3600);
      } else {
        toast(`TNT Cannon optimized: miss ${Number(report.initial_dist ?? 0).toFixed(2)}m -> ${Number(report.best_dist ?? 0).toFixed(2)}m (${(report.changes || []).length} changes)`, 3600);
      }
    } catch (err) {
      if ($('cannonSummary')) $('cannonSummary').replaceChildren(hint(`Error: ${err.message}`));
      toast(`TNT Cannon optimizer error: ${err.message}`, 3600);
    }
  });
}

function toggleCannonPreview3dUI() {
  if (!state.lastCannonReport) return;
  state.cannonPreviewActive = !state.cannonPreviewActive;
  state.renderer?.setCannonTrajectory?.(state.cannonPreviewActive ? state.lastCannonReport : null);
  renderTntCannonUi(state.lastCannonReport);
  toast(state.cannonPreviewActive ? '3D ballistic arc shown' : '3D ballistic arc hidden', 1800);
}

function applyCannonChangesUI() {
  const rep = state.lastCannonReport;
  if (!rep?.best_circuit) return;
  const original = structuredClone(getCurrentLiveCircuit() || state.circuit);
  state.originalCircuit = original;
  state.optimizedCircuit = structuredClone(rep.best_circuit);
  state.beforeAfterSource = 'tnt_cannon';
  state.beforeAfterObjective = 'tnt_cannon';
  showBeforeAfter(false);
  if (state.cannonPreviewActive) state.renderer?.setCannonTrajectory?.(rep);
  toast(`Applied ${(rep.changes || []).length} TNT cannon change(s) -- click Show before to compare`, 3200);
}

// --- Wave 20 W20-UX3: Mace Loadout Calculator UI ---
const MACE_PRESETS = {
  player: { label: 'Player 20 HP', target_health: 20, armor: 0, toughness: 0, protection: 0, max_height: 40, allow_crit: true },
  netherite: { label: 'Netherite Prot IV', target_health: 20, armor: 20, toughness: 12, protection: 16, max_height: 40, allow_crit: true },
  golem: { label: 'Iron Golem 100 HP', target_health: 100, armor: 0, toughness: 0, protection: 0, max_height: 60, allow_crit: true },
  warden: { label: 'Warden 500 HP', target_health: 500, armor: 0, toughness: 0, protection: 0, max_height: 150, allow_crit: true },
};

function renderMaceSvgCurve(res) {
  const curve = Array.isArray(res?.damage_curve) ? res.damage_curve : [];
  if (!curve.length) return hint('No curve data.');
  const W = 280;
  const H = 128;
  const padL = 34;
  const padR = 10;
  const padT = 10;
  const padB = 22;
  const plotW = W - padL - padR;
  const plotH = H - padT - padB;
  const targetHp = Math.max(1, Number(res.target_health ?? 20));
  const maxH = Math.max(2, Number(res.max_height ?? curve[curve.length - 1].height ?? 40));
  let maxDmg = targetHp * 1.25;
  for (const pt of curve) {
    const v = Math.max(Number(pt.best_damage ?? 0), Number(pt.density_5 ?? 0), Number(pt.breach_4 ?? 0), Number(pt.none ?? 0));
    if (v > maxDmg) maxDmg = v;
  }
  maxDmg = Math.max(10, Math.ceil(maxDmg / 10) * 10);
  const xOf = (ht) => padL + (Math.max(0, Math.min(maxH, ht)) / maxH) * plotW;
  const yOf = (dmg) => padT + plotH - (Math.max(0, Math.min(maxDmg, dmg)) / maxDmg) * plotH;
  const mkPts = (key) => curve.map((pt) => `${xOf(pt.height).toFixed(1)},${yOf(Number(pt[key] ?? 0)).toFixed(1)}`).join(' ');

  const threshY = yOf(targetHp);
  const bestH = res.best_min_one_shot_height;
  const bestDot = (bestH !== null && bestH !== undefined && Number.isFinite(Number(bestH)))
    ? `<circle cx="${xOf(Number(bestH)).toFixed(1)}" cy="${threshY.toFixed(1)}" r="3.4" fill="#38bdf8" stroke="#0b0e14" stroke-width="1.2" />`
    : '';
  const midH = Math.round(maxH / 2);
  const svgStr = `<svg class="mace-svg" viewBox="0 0 ${W} ${H}" role="img" aria-label="Mace damage versus height">
    <line x1="${padL}" y1="${padT}" x2="${padL}" y2="${padT + plotH}" stroke="#334155" stroke-width="1" />
    <line x1="${padL}" y1="${padT + plotH}" x2="${padL + plotW}" y2="${padT + plotH}" stroke="#334155" stroke-width="1" />
    <line x1="${padL}" y1="${threshY.toFixed(1)}" x2="${padL + plotW}" y2="${threshY.toFixed(1)}" stroke="#f59e0b" stroke-width="1.2" stroke-dasharray="4 3" />
    <polyline fill="none" stroke="#64748b" stroke-width="1.4" points="${mkPts('none')}" />
    <polyline fill="none" stroke="#94a3b8" stroke-width="1.6" stroke-dasharray="3 2" points="${mkPts('breach_4')}" />
    <polyline fill="none" stroke="#38bdf8" stroke-width="1.6" points="${mkPts('density_5')}" />
    ${bestDot}
    <text x="${padL - 4}" y="${(padT + 4).toFixed(1)}" fill="#94a3b8" font-size="8.5" font-family="monospace" text-anchor="end">${Math.round(maxDmg)}</text>
    <text x="${padL - 4}" y="${(threshY + 3).toFixed(1)}" fill="#f59e0b" font-size="8.5" font-family="monospace" text-anchor="end">${Math.round(targetHp)}</text>
    <text x="${padL - 4}" y="${(padT + plotH).toFixed(1)}" fill="#64748b" font-size="8.5" font-family="monospace" text-anchor="end">0</text>
    <text x="${padL}" y="${H - 6}" fill="#64748b" font-size="8.5" font-family="monospace" text-anchor="start">0m</text>
    <text x="${(padL + plotW / 2).toFixed(1)}" y="${H - 6}" fill="#64748b" font-size="8.5" font-family="monospace" text-anchor="middle">${midH}m</text>
    <text x="${padL + plotW}" y="${H - 6}" fill="#94a3b8" font-size="8.5" font-family="monospace" text-anchor="end">${maxH}m</text>
  </svg>`;

  const wrap = document.createElement('div');
  wrap.innerHTML = svgStr;
  const legend = h('div', { class: 'mace-legend mono' },
    h('span', { class: 'mace-leg-item' }, h('span', { class: 'mace-leg-swatch', style: 'background:#38bdf8' }), 'Density V'),
    h('span', { class: 'mace-leg-item' }, h('span', { class: 'mace-leg-swatch', style: 'background:#94a3b8' }), 'Breach IV'),
    h('span', { class: 'mace-leg-item' }, h('span', { class: 'mace-leg-swatch', style: 'background:#64748b' }), 'Base'),
    h('span', { class: 'mace-leg-item' }, h('span', { class: 'mace-leg-swatch', style: 'background:#f59e0b' }), `1-shot (${Math.round(targetHp)} HP)`),
  );
  wrap.appendChild(legend);
  return wrap;
}

function renderMaceUi(res) {
  const badge = $('maceBestBadge');
  const curveWrap = $('maceCurveWrap');
  const tableWrap = $('maceLoadoutTableWrap');
  if (!res || !curveWrap || !tableWrap) return;

  if (badge) {
    const hMin = res.best_min_one_shot_height;
    badge.textContent = (hMin !== null && hMin !== undefined)
      ? `${res.best_choice} @ ${hMin}m`
      : `${res.best_choice || 'None'} (>${res.max_height}m)`;
  }

  curveWrap.replaceChildren(renderMaceSvgCurve(res));

  const loadouts = Array.isArray(res.loadouts) ? res.loadouts : [];
  if (!loadouts.length) {
    tableWrap.replaceChildren(hint('No loadouts returned.'));
    return;
  }
  const thead = h('thead', {}, h('tr', {},
    h('th', {}, 'Loadout'),
    h('th', { class: 'num' }, '1-Shot'),
    h('th', { class: 'num' }, 'Dmg @Min'),
    h('th', { class: 'num' }, 'Dmg @Max'),
  ));
  const tbody = h('tbody', {}, ...loadouts.map((lo) => {
    const isBest = lo.name === res.best_choice;
    const minH = lo.min_one_shot_height;
    return h('tr', { class: isBest ? 'is-best' : '' },
      h('td', { class: 'mono' }, String(lo.name || '')),
      h('td', { class: 'num mono' }, (minH !== null && minH !== undefined) ? `${minH}m` : `--`),
      h('td', { class: 'num mono' }, lo.damage_at_min_height != null ? Number(lo.damage_at_min_height).toFixed(1) : '--'),
      h('td', { class: 'num mono' }, Number(lo.damage_at_max_height ?? 0).toFixed(1)),
    );
  }));
  tableWrap.replaceChildren(h('table', { class: 'compact-table' }, thead, tbody));
}

async function runMaceCalcUI() {
  if (!state.engine) return;
  const target_health = Math.max(1, Number($('maceTargetHealth')?.value ?? 20));
  const armor = Math.max(0, Math.min(30, Number($('maceArmor')?.value ?? 0)));
  const toughness = Math.max(0, Math.min(20, Number($('maceToughness')?.value ?? 0)));
  const protection = Math.max(0, Math.min(20, Math.round(Number($('maceProtection')?.value ?? 0))));
  const max_height = Math.max(2, Math.min(320, Math.round(Number($('maceMaxHeight')?.value ?? 40))));
  const critical = $('maceAllowCrit') ? $('maceAllowCrit').checked : true;
  try {
    const res = await state.engine.callAsync('optimize_mace_loadout', {
      target_health,
      armor,
      toughness,
      protection,
      max_height,
      critical,
    });
    state.lastMaceReport = res;
    renderMaceUi(res);
  } catch (err) {
    if ($('maceCurveWrap')) $('maceCurveWrap').replaceChildren(hint(`Error: ${err.message}`));
  }
}

function scheduleMaceCalcUI() {
  if (state._maceDebounceTimer) clearTimeout(state._maceDebounceTimer);
  state._maceDebounceTimer = setTimeout(() => {
    state._maceDebounceTimer = 0;
    runMaceCalcUI();
  }, 120);
}

async function runHillClimbUI() {
  if (!state.circuit) return;
  await withBusy('btnHillClimb', 'Compacting', async () => {
    try {
      const original = structuredClone(state.circuit);
      const t0 = performance.now();
      const res = await state.engine.callAsync('hill_climb', {
        circuit: state.circuit,
        spec: $('specInput').value.trim(),
        objective: $('climbObjective').value,
        strategy: 'hybrid',
        steps: Number($('climbSteps').value || 600),
        restarts: 1,
        seed: 42,
      });
      const dt = performance.now() - t0;
      const im = res.initial_metrics, bm = res.best_metrics;
      $('climbSummary').replaceChildren(h('dl', { class: 'kv' },
        kvRow('Volume', `${im.volume} → ${bm.volume}`),
        kvRow('Latency', `${im.worst_latency_gt} → ${bm.worst_latency_gt} GT`),
        kvRow('Blocks', `${im.block_count} → ${bm.block_count}`),
        kvRow('Search', `${res.evaluations} evals, ${dt.toFixed(0)} ms`)));
      state.originalCircuit = original;
      state.optimizedCircuit = res.best_circuit;
      state.beforeAfterSource = 'compactor';
      showBeforeAfter(false);
    } catch (err) {
      $('climbSummary').replaceChildren(hint(`Error: ${err.message}`));
    }
  });
}

function computeCircuitDiffPositions(circA, circB) {
  const mapA = new Map();
  const mapB = new Map();
  const blockKey = (b) => {
    const rest = { ...b };
    delete rest.pos;
    return JSON.stringify(rest);
  };
  for (const b of circA?.blocks || []) {
    if (b?.pos && b.type !== 'air') mapA.set(posStr(b.pos), { pos: b.pos, sig: blockKey(b) });
  }
  for (const b of circB?.blocks || []) {
    if (b?.pos && b.type !== 'air') mapB.set(posStr(b.pos), { pos: b.pos, sig: blockKey(b) });
  }
  const diffs = [];
  for (const [k, a] of mapA.entries()) {
    const b = mapB.get(k);
    if (!b || b.sig !== a.sig) diffs.push(a.pos);
  }
  for (const [k, b] of mapB.entries()) {
    if (!mapA.has(k)) diffs.push(b.pos);
  }
  return diffs;
}

// --- True 3D Schematic Diff Overlay (Snapshot Baseline / Compare File / Before-After) ---
function computeDetailedSchematicDiff(baseCirc, targetCirc) {
  const mapA = new Map();
  const mapB = new Map();
  const blockSigNoPos = (b) => {
    const rest = { ...b };
    delete rest.pos;
    return JSON.stringify(rest);
  };
  for (const b of baseCirc?.blocks || []) {
    if (b?.pos && b.type !== 'air') mapA.set(posStr(b.pos), { pos: [...b.pos], block: b, sig: blockSigNoPos(b) });
  }
  for (const b of targetCirc?.blocks || []) {
    if (b?.pos && b.type !== 'air') mapB.set(posStr(b.pos), { pos: [...b.pos], block: b, sig: blockSigNoPos(b) });
  }
  const added = [];
  const removed = [];
  const modified = [];
  for (const [k, a] of mapA.entries()) {
    const b = mapB.get(k);
    if (!b) removed.push({ pos: a.pos, block: a.block });
    else if (b.sig !== a.sig) modified.push({ pos: b.pos, prev: a.block, next: b.block });
  }
  for (const [k, b] of mapB.entries()) {
    if (!mapA.has(k)) added.push({ pos: b.pos, block: b.block });
  }
  return { added, removed, modified };
}

function syncSchematicDiffOverlay() {
  const diff = state.schematicDiff;
  if (!diff || !state.abCompare.overlayVisible) {
    state.renderer?.setSchematicDiffOverlay({ added: [], removed: [], modified: [] });
    return;
  }
  state.renderer?.setSchematicDiffOverlay({
    added: diff.added,
    removed: diff.removed,
    modified: diff.modified.map((m) => ({ ...m, before: m.prev, after: m.next })),
    filter: { ...state.diffFilter },
  });
}

function toggleDiffFilter(kind) {
  if (!['added', 'removed', 'modified'].includes(kind)) return;
  state.diffFilter[kind] = !state.diffFilter[kind];
  syncSchematicDiffOverlay();
  renderSchematicDiffUi();
}

function extractDiffPropsMap(blk) {
  if (!blk || blk.type === 'air') return { type: 'air' };
  const out = {};
  const id = blk.props?._mc_id || blk._mc_id || blk.kind || blk.type;
  out.type = String(id || 'air');
  const keys = ['facing', 'power', 'signal', 'output', 'delay', 'mode', 'powered', 'lit', 'inverted', 'extended', 'open', 'waterlogged', 'half', 'shape', 'axis'];
  for (const k of keys) {
    if (blk[k] !== undefined && blk[k] !== null && blk[k] !== false) {
      out[k] = String(blk[k]);
    }
  }
  if (blk.props && typeof blk.props === 'object') {
    for (const [pk, pv] of Object.entries(blk.props)) {
      if (pk === '_mc_id' || pv === undefined || pv === null) continue;
      if (out[pk] === undefined) out[pk] = String(pv);
    }
  }
  return out;
}

function applyDiffEntryToLive(kind, item, actionMode) {
  if (state.timelineId === null || !item?.pos) return;
  const pos = [...item.pos];
  const curBlk = state.blockByPos.get(posStr(pos)) || { type: 'air' };
  let beforeBlk = { type: 'air' };
  let afterBlk = { type: 'air' };
  if (kind === 'added') {
    beforeBlk = { type: 'air' };
    afterBlk = item.block ? structuredClone(item.block) : { type: 'air' };
  } else if (kind === 'removed') {
    beforeBlk = item.block ? structuredClone(item.block) : { type: 'air' };
    afterBlk = { type: 'air' };
  } else {
    beforeBlk = item.prev ? structuredClone(item.prev) : { type: 'air' };
    afterBlk = item.next ? structuredClone(item.next) : { type: 'air' };
  }
  const targetBlk = actionMode === 'apply' ? afterBlk : beforeBlk;
  const verb = actionMode === 'apply' ? 'Apply' : 'Revert';
  recordBuildUndo(pos, curBlk, targetBlk, `${verb} diff ${getBlockLabel(targetBlk.kind || targetBlk.type)} @ ${fmtPos(pos)}`);
  applyTimelineAction({ type: 'set_block', pos, block: structuredClone(targetBlk) });

  // Recompute diff cleanly in the active compare direction
  const live = getCurrentLiveCircuit();
  if (state.schematicDiff && live) {
    if (state.abCompare.mode === 'file' && state.abCompare.circuitB) {
      applySchematicDiff(live, state.abCompare.circuitB, state.schematicDiff.label, 'file');
    } else if (state.abCompare.circuitA) {
      applySchematicDiff(state.abCompare.circuitA, live, state.schematicDiff.label, 'baseline');
    }
  }
  toast(`${verb}ed block at (${fmtPos(pos)}) (Ctrl+Z to undo)`, 2200);
}

function renderSchematicDiffUi() {
  const diff = state.schematicDiff;
  const pill = $('schematicDiffPill');
  const listEl = $('schematicDiffList');
  const actionsEl = $('schematicDiffActions');
  const metaEl = $('schematicDiffMeta');
  if (!diff) {
    if (pill) pill.hidden = true;
    if (actionsEl) actionsEl.hidden = !state.diffBaseline;
    if (metaEl) metaEl.textContent = state.diffBaseline ? `Baseline (${state.diffBaseline.blocks.length} blk)` : 'No baseline';
    if (listEl) {
      listEl.replaceChildren(hint(
        state.diffBaseline
          ? 'Baseline snapshotted. Edit blocks and click Refresh diff, or choose Compare file...'
          : 'Snapshot a baseline or pick a second schematic file to view +added, -removed, and ~modified blocks in 3D.',
      ));
    }
    return;
  }

  const { added, removed, modified, label } = diff;
  const total = added.length + removed.length + modified.length;
  const f = state.diffFilter;
  if (pill) {
    pill.hidden = false;
    const btnA = $('diffHudAdded');
    const btnR = $('diffHudRemoved');
    const btnM = $('diffHudModified');
    if (btnA) { btnA.textContent = `+${added.length}`; btnA.setAttribute('aria-pressed', String(!!f.added)); }
    if (btnR) { btnR.textContent = `-${removed.length}`; btnR.setAttribute('aria-pressed', String(!!f.removed)); }
    if (btnM) { btnM.textContent = `~${modified.length}`; btnM.setAttribute('aria-pressed', String(!!f.modified)); }
  }
  if (actionsEl) actionsEl.hidden = false;
  if (metaEl) metaEl.textContent = `${label || 'Diff'}: +${added.length} -${removed.length} ~${modified.length}`;
  if (!listEl) return;
  if (!total) {
    listEl.replaceChildren(hint('Identical! Zero block differences found.'));
    return;
  }

  const rows = [];
  const CAP = 180;
  const pushRow = (kind, sym, item, text) => {
    if (!f[kind] || rows.length >= CAP) return;
    const pos = item.pos;
    const rowKey = `${kind}:${posStr(pos)}`;
    const isOpen = state.expandedDiffKey === rowKey;
    const mainBtn = h('button', {
      type: 'button',
      class: 'list-item',
      title: `Focus camera on (${fmtPos(pos)}) and inspect Before/After blockstate`,
      onclick: () => {
        state.expandedDiffKey = isOpen ? null : rowKey;
        state.renderer?.focusBlock(pos);
        updateInspector(pos, true);
        renderSchematicDiffUi();
      },
    },
      h('span', { class: `diff-tag ${kind}` }, sym),
      h('span', { class: 'main' }, text),
      h('span', { class: 'aside' }, fmtPos(pos)));

    if (!isOpen) {
      rows.push(h('div', { class: 'diff-item-wrap' }, mainBtn));
      return;
    }

    const blkBefore = kind === 'added' ? { type: 'air' } : (kind === 'removed' ? item.block : item.prev);
    const blkAfter = kind === 'removed' ? { type: 'air' } : (kind === 'added' ? item.block : item.next);
    const mapA = extractDiffPropsMap(blkBefore);
    const mapB = extractDiffPropsMap(blkAfter);
    const allKeys = [...new Set([...Object.keys(mapA), ...Object.keys(mapB)])];
    const renderPropCol = (title, selfMap, otherMap) => h('div', { class: 'diff-ab-col' },
      h('div', { class: 'diff-ab-head' }, title),
      h('div', { class: 'diff-ab-props' },
        ...allKeys.map((k) => {
          const val = selfMap[k];
          if (val === undefined) return null;
          const changed = otherMap[k] !== val;
          return h('span', { class: changed ? 'diff-prop-changed' : '' }, `${k}: ${val}`);
        }).filter(Boolean)));

    const detailEl = h('div', { class: 'diff-detail' },
      h('div', { class: 'diff-ab-cols' },
        renderPropCol('Before (A)', mapA, mapB),
        renderPropCol('After (B)', mapB, mapA)),
      h('div', { class: 'diff-detail-actions' },
        h('button', {
          type: 'button',
          class: 'sm',
          title: 'Revert this block to Build A state (pushed onto Undo/Redo stack)',
          onclick: guard(() => applyDiffEntryToLive(kind, item, 'revert')),
        }, 'Revert Block'),
        h('button', {
          type: 'button',
          class: 'sm primary',
          title: 'Apply Build B block state here (pushed onto Undo/Redo stack)',
          onclick: guard(() => applyDiffEntryToLive(kind, item, 'apply')),
        }, 'Apply Block')));
    rows.push(h('div', { class: 'diff-item-wrap expanded' }, mainBtn, detailEl));
  };
  for (const it of added) pushRow('added', '+', it, getBlockLabel(it.block.kind || it.block.type));
  for (const it of removed) pushRow('removed', '-', it, getBlockLabel(it.block.kind || it.block.type));
  for (const it of modified) {
    const aLbl = getBlockLabel(it.prev.kind || it.prev.type);
    const bLbl = getBlockLabel(it.next.kind || it.next.type);
    pushRow('modified', '~', it, aLbl === bLbl ? `${bLbl} (state)` : `${aLbl} → ${bLbl}`);
  }
  if (!rows.length) {
    listEl.replaceChildren(hint('All diff categories are filtered out. Click + / - / ~ chips above to show.'));
    return;
  }
  if (total > CAP) {
    rows.push(hint(`Showing first ${CAP} of ${total.toLocaleString()} differences.`));
  }
  listEl.replaceChildren(...rows);
}

function applySchematicDiff(baseCirc, targetCirc, label = 'Diff', mode = 'baseline') {
  const diff = computeDetailedSchematicDiff(baseCirc, targetCirc);
  state.abCompare.circuitA = baseCirc ? structuredClone(baseCirc) : null;
  state.abCompare.circuitB = targetCirc ? structuredClone(targetCirc) : null;
  state.abCompare.labelA = baseCirc?.name ? formatTemplateName(baseCirc.name) : 'Build A';
  state.abCompare.labelB = targetCirc?.name ? formatTemplateName(targetCirc.name) : 'Build B';
  state.abCompare.mode = mode;
  state.schematicDiff = { ...diff, label };
  syncSchematicDiffOverlay();
  renderSchematicDiffUi();
  renderAbCompareGrid();
  return diff;
}

function clearSchematicDiff(silent = false) {
  const had = !!state.schematicDiff;
  state.schematicDiff = null;
  state.expandedDiffKey = null;
  state.diffFilter = { added: true, removed: true, modified: true };
  state.abCompare.circuitA = null;
  state.abCompare.circuitB = null;
  state.abCompare.overlayVisible = true;
  state.renderer?.setSchematicDiffOverlay({ added: [], removed: [], modified: [] });
  renderSchematicDiffUi();
  renderAbCompareGrid();
  if (had && !silent) toast('Cleared 3D schematic diff');
}

function snapshotDiffBaseline() {
  const live = getCurrentLiveCircuit();
  if (!live) return;
  state.diffBaseline = structuredClone(live);
  state.abCompare.overlayVisible = true;
  applySchematicDiff(state.diffBaseline, live, 'A vs B', 'baseline');
  toast(`Build A snapshotted (${plural(live.blocks?.length || 0, 'block')})`);
}

async function compareSchematicFile(file) {
  if (!file) return;
  const live = getCurrentLiveCircuit();
  if (!live) return;
  try {
    const parsed = await parseAnySchematicFile(file.name, await file.arrayBuffer());
    state.abCompare.overlayVisible = true;
    const diff = applySchematicDiff(live, parsed, `vs ${file.name}`, 'file');
    const total = diff.added.length + diff.removed.length + diff.modified.length;
    toast(`A/B Diff vs ${file.name}: +${diff.added.length} -${diff.removed.length} ~${diff.modified.length} (${plural(total, 'change')})`, 3600);
  } catch (err) {
    toast(`Compare failed: ${err.message}`, 4200);
  }
}

function showBeforeAfter(before) {
  state.showingBefore = before;
  const label = before ? 'Show after' : 'Show before';
  $('btnToggleBeforeAfter').hidden = false;
  $('btnToggleBeforeAfter').textContent = label;
  const spBtn = $('btnToggleSpawnProofBefore');
  if (spBtn) {
    spBtn.hidden = state.beforeAfterSource !== 'spawn_proof';
    spBtn.textContent = label;
  }
  openCircuit(before ? state.originalCircuit : state.optimizedCircuit, {
    resetCamera: false,
    preserveLightOverlay: state.lightOverlayActive,
  });
  const baseC = before ? state.optimizedCircuit : state.originalCircuit;
  const curC = before ? state.originalCircuit : state.optimizedCircuit;
  let diffLabel = 'Compactor';
  if (state.beforeAfterSource === 'spawn_proof') {
    const objKey = state.beforeAfterObjective || $('worldLogicObjective')?.value || 'spawn_proof';
    diffLabel = WORLD_LOGIC_OBJECTIVE_META[objKey]?.diffLabel || 'Spawn-proof';
  } else if (state.beforeAfterSource === 'tnt_cannon') {
    diffLabel = 'TNT Cannon';
  }
  applySchematicDiff(baseC, curC, diffLabel);
  if (state.beforeAfterSource === 'spawn_proof' && !state.lightOverlayActive && state.worldLogicReport) {
    refreshWorldLogic({ updateOverlay: false, silent: true }).catch(() => {});
  }
}

// --- 1-Click Redstone X-Ray (V) + Signal Power & Tick-Activity / Lag Hotspot Heatmap ---
function syncQuickXrayUi() {
  const active = !!state.quickXrayActive;
  if ($('btnQuickXray')) $('btnQuickXray').setAttribute('aria-pressed', String(active));
  if ($('btnQuickXrayCard')) $('btnQuickXrayCard').setAttribute('aria-pressed', String(active));
}

function toggleQuickXray() {
  if (!state.renderer) return;
  if (!state.quickXrayActive) {
    const curSolid = Number($('opSolid')?.value ?? 100);
    state.quickXrayPrevSolid = curSolid > 25 ? curSolid : 100;
    state.quickXrayActive = true;
    if ($('opSolid')) { $('opSolid').value = '18'; $('opSolidVal').textContent = '18%'; }
    if ($('opContainer')) { $('opContainer').value = '100'; $('opContainerVal').textContent = '100%'; }
    if ($('opRedstone')) { $('opRedstone').value = '100'; $('opRedstoneVal').textContent = '100%'; }
    state.renderer.setXray({ solidOpacity: 0.18, containerOpacity: 1.0, redstoneOpacity: 1.0 });
    syncQuickXrayUi();
    toast('Redstone X-Ray ON (solid blocks 18% · V to restore)', 2000);
  } else {
    const restore = Math.max(0, Math.min(100, Number(state.quickXrayPrevSolid ?? 100)));
    state.quickXrayActive = false;
    if ($('opSolid')) { $('opSolid').value = String(restore); $('opSolidVal').textContent = `${restore}%`; }
    state.renderer.setXray({ solidOpacity: restore / 100 });
    syncQuickXrayUi();
    toast(`Redstone X-Ray OFF (solid blocks ${restore}%)`, 1800);
  }
}

function setHeatmapMode(mode) {
  const norm = mode === 'signal' ? 'power' : mode;
  state.heatmapMode = (norm === 'power' || norm === 'activity') ? norm : 'off';
  if ($('heatmapModeGroup')) {
    setPressed($('heatmapModeGroup').querySelectorAll('button'), (b) => b.dataset.hmode === state.heatmapMode);
  }
  refreshHeatmapOverlay();
}

function cycleHeatmapMode() {
  const next = state.heatmapMode === 'off' ? 'power' : (state.heatmapMode === 'power' ? 'activity' : 'off');
  setHeatmapMode(next);
  const lbl = next === 'power' ? 'Signal 0..15' : (next === 'activity' ? 'Activity Hotspots' : 'Off');
  toast(`3D Heatmap: ${lbl} (Shift+H to cycle)`, 2000);
}

function toggleHeatmapBadges() {
  state.heatmapBadges = !state.heatmapBadges;
  if ($('btnHeatmapBadges')) $('btnHeatmapBadges').setAttribute('aria-pressed', String(state.heatmapBadges));
  if ($('btnHeatmapCardBadges')) $('btnHeatmapCardBadges').setAttribute('aria-pressed', String(state.heatmapBadges));
  refreshHeatmapOverlay();
  toast(state.heatmapBadges ? 'Heatmap numeric badges ON' : 'Heatmap numeric badges OFF', 1600);
}

function jumpToHeatmapHotspot() {
  if (!state.heatmapPeakPos) {
    toast(state.heatmapMode === 'activity'
      ? 'No activity hotspot yet — step or play simulation first.'
      : 'No active signal block found at this tick.');
    return;
  }
  state.renderer?.focusBlock(state.heatmapPeakPos);
  updateInspector(state.heatmapPeakPos, true);
  toast(`Jumped to peak hotspot at (${fmtPos(state.heatmapPeakPos)})`, 1800);
}

function resetHeatmapActivity() {
  state.activityCounts.clear();
  resetSimProfiler(true);
  refreshHeatmapOverlay();
  toast('Reset tick-activity counters');
}

function refreshHeatmapOverlay() {
  const mode = state.heatmapMode;
  const sumEl = $('heatmapSummary');
  const listEl = $('heatmapHotspotsList');
  const pill = $('heatmapLegendPill');
  const lblEl = $('heatmapLegendLabel');
  const minEl = $('heatmapLegendMin');
  const maxEl = $('heatmapLegendMax');
  const badgeBtn = $('btnHeatmapBadges');
  const cardBadgeBtn = $('btnHeatmapCardBadges');
  if (badgeBtn) badgeBtn.setAttribute('aria-pressed', String(!!state.heatmapBadges));
  if (cardBadgeBtn) cardBadgeBtn.setAttribute('aria-pressed', String(!!state.heatmapBadges));
  if (!state.renderer) return;

  if (mode === 'off') {
    state.heatmapPeakPos = null;
    if (pill) pill.hidden = true;
    state.renderer.setHeatmapOverlay([]);
    if (sumEl) sumEl.textContent = 'Heatmap inactive. Press Shift+H to cycle.';
    if (listEl) listEl.hidden = true;
    return;
  }

  if (pill) pill.hidden = false;

  if (mode === 'power') {
    const entries = [];
    let maxP = 0;
    let peakPos = null;
    for (const b of state.blockByPos.values()) {
      if (!b?.pos) continue;
      let ss = 0;
      if (b.type === 'dust') ss = b.power | 0;
      else if (b.type === 'comparator') ss = b.output | 0;
      else if (b.type === 'repeater' || b.type === 'lever' || b.type === 'button' || b.type === 'observer') ss = b.powered ? 15 : 0;
      else if (b.type === 'torch') ss = b.lit !== false ? 15 : 0;
      else if (b.type === 'redstone_block') ss = 15;
      else if (b.type === 'lamp' || b.type?.endsWith('copper_bulb')) ss = b.lit ? 15 : 0;
      else if (typeof b.signal === 'number' && b.signal > 0) ss = Math.min(15, b.signal | 0);
      else if (typeof b.power === 'number' && b.power > 0) ss = Math.min(15, b.power | 0);
      if (ss > 0) {
        entries.push({ pos: b.pos, value: ss / 15, label: String(ss) });
        if (ss > maxP) { maxP = ss; peakPos = b.pos; }
      }
    }
    state.heatmapPeakPos = peakPos;
    if (lblEl) lblEl.textContent = 'Signal 0..15';
    if (minEl) minEl.textContent = '0';
    if (maxEl) maxEl.textContent = '15';
    state.renderer.setHeatmapOverlay(entries, { showBadges: !!state.heatmapBadges, mode: 'power' });
    if (sumEl) sumEl.textContent = entries.length ? `Power heatmap: ${plural(entries.length, 'active block')} (peak SS ${maxP})` : 'Power heatmap: no powered blocks at this tick.';
    if (listEl) listEl.hidden = true;
    return;
  }

  // Activity / Lag Hotspot Profiler
  if (lblEl) lblEl.textContent = 'Activity';
  if (minEl) minEl.textContent = 'Low';
  const all = Array.from(state.activityCounts.values());
  if (!all.length) {
    state.heatmapPeakPos = null;
    if (maxEl) maxEl.textContent = 'Hot';
    state.renderer.setHeatmapOverlay([]);
    if (sumEl) sumEl.textContent = 'Lag profiler: step or play simulation to record block updates.';
    if (listEl) {
      listEl.hidden = false;
      listEl.replaceChildren(hint('No block updates recorded yet. Press Play or Step to profile hotspots.'));
    }
    return;
  }
  all.sort((a, b) => b.count - a.count);
  const maxC = all[0].count || 1;
  state.heatmapPeakPos = all[0].pos;
  if (maxEl) maxEl.textContent = String(maxC);
  let totalUpdates = 0;
  const entries = all.map((r) => {
    totalUpdates += r.count;
    return { pos: r.pos, value: r.count / maxC, label: String(r.count) };
  });
  state.renderer.setHeatmapOverlay(entries, { showBadges: !!state.heatmapBadges, mode: 'activity' });
  if (sumEl) sumEl.textContent = `${totalUpdates.toLocaleString()} updates across ${plural(all.length, 'block')} · peak ${maxC}`;
  if (listEl) {
    listEl.hidden = false;
    const top5 = all.slice(0, 5);
    listEl.replaceChildren(...top5.map((r, idx) => h('button', {
      class: 'list-item',
      title: `Jump to hotspot #${idx + 1} at (${fmtPos(r.pos)})`,
      onclick: () => {
        state.renderer?.focusBlock(r.pos);
        updateInspector(r.pos, true);
      },
    },
      h('span', { class: 'hotspot-rank' }, `#${idx + 1}`),
      h('span', { class: 'main' }, `${getBlockLabel(r.type)} (${fmtPos(r.pos)})`),
      h('span', { class: 'aside' }, `${r.count}×`))));
  }
}

const BRIDGE_HINT = 'Start with "python cli.py studio" to use the Minecraft bridge.';

async function checkMcStatus() {
  if (!state.engine.nativeBridge) {
    setStatus('mcStatusBadge', 'Bridge off', 'warn');
    toast(BRIDGE_HINT);
    return;
  }
  const r = await fetch('/api/mc/status');
  const j = await r.json();
  if (j.server_online && j.headed_players?.length) setStatus('mcStatusBadge', j.headed_players[0], 'pass');
  else if (j.server_online) setStatus('mcStatusBadge', 'No player online', 'warn');
  else setStatus('mcStatusBadge', 'Offline', 'fail');
}

async function postBridge(path, body) {
  const r = await fetch(path, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });
  return r.json();
}

async function deployToMc() {
  if (!state.engine.nativeBridge) return toast(BRIDGE_HINT);
  const j = await postBridge('/api/mc/deploy', { circuit: state.circuit });
  if (!j.ok) return toast(`Paste failed: ${j.error}`, 4000);
  toast(`Pasted ${plural(j.blocks, 'block')} at ${fmtPos(j.origin)}`);
}

async function verifyInHeadedMc() {
  if (!state.engine.nativeBridge) return toast(BRIDGE_HINT);
  await withBusy('btnMcVerify', 'Verifying', async () => {
    const j = await postBridge('/api/mc/verify', { circuit: state.circuit, spec: $('specInput').value.trim() });
    if (!j.ok) {
      showVerdict(false, 'Minecraft 1.21.4: ERROR', j.error);
      toast(`Live check failed: ${j.error}`, 4000);
      return;
    }
    const ok = !!j.result.all_match;
    showVerdict(ok, `Minecraft 1.21.4: ${ok ? 'MATCH' : 'MISMATCH'}`, JSON.stringify(j.result, null, 2));
    toast(ok ? 'Minecraft matches the simulator' : 'Minecraft does not match the simulator');
  });
}

// --- File Quick-Drop, Merge, Resource Pack & Export ---
async function importPackFile(file) {
  try {
    const buf = await file.arrayBuffer();
    const res = await loadResourcePackZip(buf, file.name);
    toast(`Loaded ${res.loaded.toLocaleString()} Minecraft textures from ${file.name}`);
  } catch (err) {
    console.error(err);
    toast(`Texture pack error: ${err.message}`, 4500);
  }
}

function readMcaCropInputs() {
  const rawMinX = Math.trunc(Number($('mcaMinX')?.value ?? 0));
  const rawMaxX = Math.trunc(Number($('mcaMaxX')?.value ?? 15));
  const rawMinY = Math.trunc(Number($('mcaMinY')?.value ?? -64));
  const rawMaxY = Math.trunc(Number($('mcaMaxY')?.value ?? 319));
  const rawMinZ = Math.trunc(Number($('mcaMinZ')?.value ?? 0));
  const rawMaxZ = Math.trunc(Number($('mcaMaxZ')?.value ?? 15));
  return {
    minX: Math.min(rawMinX, rawMaxX),
    maxX: Math.max(rawMinX, rawMaxX),
    minY: Math.min(rawMinY, rawMaxY),
    maxY: Math.max(rawMinY, rawMaxY),
    minZ: Math.min(rawMinZ, rawMaxZ),
    maxZ: Math.max(rawMinZ, rawMaxZ),
  };
}

function writeMcaCropInputs(crop) {
  if ($('mcaMinX')) $('mcaMinX').value = String(crop.minX);
  if ($('mcaMaxX')) $('mcaMaxX').value = String(crop.maxX);
  if ($('mcaMinY')) $('mcaMinY').value = String(crop.minY);
  if ($('mcaMaxY')) $('mcaMaxY').value = String(crop.maxY);
  if ($('mcaMinZ')) $('mcaMinZ').value = String(crop.minZ);
  if ($('mcaMaxZ')) $('mcaMaxZ').value = String(crop.maxZ);
}

function renderMcaChunkMap() {
  const canvas = $('mcaChunkCanvas');
  const info = state.mcaPicker?.info;
  if (!canvas || !info) return;
  const ctx = canvas.getContext('2d');
  const w = canvas.width;
  const hgt = canvas.height;
  const cell = w / 32;
  ctx.fillStyle = '#0b0f14';
  ctx.fillRect(0, 0, w, hgt);

  // Subtle 4-chunk grid
  ctx.strokeStyle = '#1b2230';
  ctx.lineWidth = 1;
  for (let i = 0; i <= 32; i += 4) {
    const p = Math.floor(i * cell) + 0.5;
    ctx.beginPath(); ctx.moveTo(p, 0); ctx.lineTo(p, hgt); ctx.stroke();
    ctx.beginPath(); ctx.moveTo(0, p); ctx.lineTo(w, p); ctx.stroke();
  }

  // Populated chunks
  for (let i = 0; i < info.chunks.length; i++) {
    const c = info.chunks[i];
    ctx.fillStyle = '#38bdf8';
    ctx.fillRect(c.lx * cell + 0.5, c.lz * cell + 0.5, Math.max(2, cell - 1), Math.max(2, cell - 1));
  }

  // Highlight active crop bounding box
  const crop = readMcaCropInputs();
  const baseCx = info.rx * 32;
  const baseCz = info.rz * 32;
  const cx0 = Math.floor(crop.minX / 16) - baseCx;
  const cx1 = Math.floor(crop.maxX / 16) - baseCx;
  const cz0 = Math.floor(crop.minZ / 16) - baseCz;
  const cz1 = Math.floor(crop.maxZ / 16) - baseCz;
  const rx0 = Math.max(0, Math.min(31, cx0)) * cell;
  const rz0 = Math.max(0, Math.min(31, cz0)) * cell;
  const rw = Math.max(1, Math.min(32, cx1 + 1) - Math.max(0, cx0)) * cell;
  const rh = Math.max(1, Math.min(32, cz1 + 1) - Math.max(0, cz0)) * cell;
  ctx.fillStyle = 'rgba(245, 158, 11, 0.28)';
  ctx.fillRect(rx0, rz0, rw, rh);
  ctx.strokeStyle = '#f59e0b';
  ctx.lineWidth = 1.5;
  ctx.strokeRect(rx0 + 0.75, rz0 + 0.75, Math.max(2, rw - 1.5), Math.max(2, rh - 1.5));

  const sx = crop.maxX - crop.minX + 1;
  const sy = crop.maxY - crop.minY + 1;
  const sz = crop.maxZ - crop.minZ + 1;
  if ($('mcaCropSelectionHint')) {
    $('mcaCropSelectionHint').textContent = `Crop: ${sx}x${sy}x${sz} blocks (chunks ${Math.floor(crop.minX / 16)}..${Math.floor(crop.maxX / 16)}, ${Math.floor(crop.minZ / 16)}..${Math.floor(crop.maxZ / 16)})`;
  }
}

function openMcaRegionPicker(buf, fileName, { merge = false } = {}) {
  const info = inspectRegionMcaBytes(buf, fileName);
  if (!info.totalChunks) {
    toast(`${fileName}: Anvil region contains 0 populated chunks.`, 3600);
    return null;
  }
  state.mcaPicker = { buf, fileName, info, merge: !!merge, selectedChunk: info.chunks[0] || null };
  openQuickDropModal();
  const panel = $('mcaCropPanel');
  if (panel) panel.hidden = false;
  if ($('mcaCropTitle')) $('mcaCropTitle').textContent = `${fileName} (r.${info.rx}.${info.rz})`;
  if ($('mcaCropMeta')) {
    $('mcaCropMeta').textContent = `${info.totalChunks} chunks · X[${info.minChunkX}..${info.maxChunkX}] Z[${info.minChunkZ}..${info.maxChunkZ}]`;
  }
  writeMcaCropInputs(info.defaultCrop);
  renderMcaChunkMap();
  toast(`Inspecting ${fileName} (${info.totalChunks} populated chunks) — pick crop bounds and click Import.`, 3200);
  return info;
}

function closeMcaRegionPicker() {
  state.mcaPicker.buf = null;
  state.mcaPicker.info = null;
  if ($('mcaCropPanel')) $('mcaCropPanel').hidden = true;
}

async function importMcaCroppedRegion() {
  const mp = state.mcaPicker;
  if (!mp?.buf) return toast('No .mca region file loaded.');
  const crop = readMcaCropInputs();
  const parsed = await parseRegionMcaBytes(mp.buf, crop, mp.fileName);
  const circuit = mp.merge && state.circuit
    ? mergeCircuits({ ...state.circuit, blocks: state.tlState ? getBlocksArray() : state.circuit.blocks, inventories: state.tlState?.inventories || state.circuit.inventories }, parsed)
    : parsed;
  closeMcaRegionPicker();
  $('quickDropModal')?.close();
  openFresh(circuit);
  const sel = $('templateSelect');
  sel.querySelector('option[value=""]')?.remove();
  sel.prepend(h('option', { value: '', hidden: true }, circuit.name));
  sel.value = '';
  toast(`${mp.merge ? 'Merged' : 'Imported'} ${mp.fileName} crop (${plural(circuit.blocks.length, 'block')})`, 3800);
  return circuit;
}

function openMcaFileChooser() {
  const inp = document.createElement('input');
  inp.type = 'file';
  inp.accept = '.mca';
  inp.onchange = guard(async () => {
    const f = inp.files?.[0];
    if (!f) return;
    await importSchematicFile(f, { merge: false });
  });
  inp.click();
}

async function importSchematicFile(file, { merge = false } = {}) {
  try {
    const lower = file.name.toLowerCase();
    const buf = await file.arrayBuffer();
    if (lower.endsWith('.mca')) {
      openMcaRegionPicker(buf, file.name, { merge });
      return;
    }
    if (lower.endsWith('.zip') || lower.endsWith('.jar')) {
      if (isDatapackZipBytes(new Uint8Array(buf))) {
        const parsedDp = await parseDatapackZipBytes(buf, file.name);
        const circuit = merge && state.circuit
          ? mergeCircuits({ ...state.circuit, blocks: state.tlState ? getBlocksArray() : state.circuit.blocks, inventories: state.tlState?.inventories || state.circuit.inventories }, parsedDp)
          : parsedDp;
        openFresh(circuit);
        const sel = $('templateSelect');
        sel.querySelector('option[value=""]')?.remove();
        sel.prepend(h('option', { value: '', hidden: true }, circuit.name));
        sel.value = '';
        toast(`${merge ? 'Merged' : 'Imported'} datapack ${file.name} (${plural(circuit.blocks.length, 'block')})`, 3800);
        return;
      }
      await importPackFile(file);
      return;
    }
    const parsed = await parseAnySchematicFile(file.name, buf);
    const circuit = merge && state.circuit
      ? mergeCircuits({ ...state.circuit, blocks: state.tlState ? getBlocksArray() : state.circuit.blocks, inventories: state.tlState?.inventories || state.circuit.inventories }, parsed)
      : parsed;
    openFresh(circuit);

    // Show the import in the template selector, so any template can be picked again afterwards
    const sel = $('templateSelect');
    sel.querySelector('option[value=""]')?.remove();
    sel.prepend(h('option', { value: '', hidden: true }, circuit.name));
    sel.value = '';
    const verb = merge ? 'Merged' : 'Dropped';
    toast(`${verb} ${file.name} (${plural(circuit.blocks.length, 'block')}) — ready to Simulate or Run tests`, 3800);
  } catch (err) {
    console.error(err);
    toast(`Import failed: ${err.message}`, 4000);
  }
}

function bytesToBase64Url(u8) {
  let bin = '';
  const chunk = 0x8000;
  for (let i = 0; i < u8.length; i += chunk) {
    bin += String.fromCharCode(...u8.subarray(i, i + chunk));
  }
  return btoa(bin).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

function base64UrlToBytes(b64) {
  const norm = b64.replace(/-/g, '+').replace(/_/g, '/');
  const pad = norm.length % 4 ? '='.repeat(4 - (norm.length % 4)) : '';
  const bin = atob(norm + pad);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

async function compressCircuitToHash(payloadObj) {
  const jsonBytes = new TextEncoder().encode(JSON.stringify(payloadObj));
  if (typeof CompressionStream !== 'undefined') {
    const cs = new CompressionStream('deflate-raw');
    const stream = new Blob([jsonBytes]).stream().pipeThrough(cs);
    const buf = await new Response(stream).arrayBuffer();
    return bytesToBase64Url(new Uint8Array(buf));
  }
  return `j:${bytesToBase64Url(jsonBytes)}`;
}

async function decompressCircuitFromHash(token) {
  if (!token) return null;
  if (token.startsWith('j:')) {
    const u8 = base64UrlToBytes(token.slice(2));
    return JSON.parse(new TextDecoder('utf-8').decode(u8));
  }
  const u8 = base64UrlToBytes(token);
  if (typeof DecompressionStream !== 'undefined') {
    const ds = new DecompressionStream('deflate-raw');
    const stream = new Blob([u8]).stream().pipeThrough(ds);
    const buf = await new Response(stream).arrayBuffer();
    return JSON.parse(new TextDecoder('utf-8').decode(buf));
  }
  throw new Error('Browser does not support DecompressionStream deflate-raw');
}

function normalizeCameraViewpoints(list) {
  if (!Array.isArray(list)) return [];
  const out = [];
  for (let i = 0; i < list.length && out.length < 16; i++) {
    const v = list[i];
    if (!v || !Array.isArray(v.pos) || !Array.isArray(v.target) || v.pos.length < 3 || v.target.length < 3) continue;
    const name = String(v.name || `View ${out.length + 1}`).trim().slice(0, 32) || `View ${out.length + 1}`;
    out.push({
      name,
      pos: [Number(v.pos[0]) || 0, Number(v.pos[1]) || 0, Number(v.pos[2]) || 0],
      target: [Number(v.target[0]) || 0, Number(v.target[1]) || 0, Number(v.target[2]) || 0],
    });
  }
  return out;
}

function syncCameraPresetStripUi() {
  const strip = $('camPresetStrip');
  if (!strip) return;
  for (const btn of strip.querySelectorAll('[data-campreset]')) {
    btn.setAttribute('aria-pressed', String(btn.dataset.campreset === state.activeCameraPreset));
  }
}

function setCameraPreset(preset) {
  const p = String(preset || 'ne').toLowerCase();
  if (!state.renderer?.setCameraPreset) return false;
  const ok = state.renderer.setCameraPreset(p, getBlocksArray());
  if (ok) {
    state.activeCameraPreset = p;
    syncCameraPresetStripUi();
    const names = { ne: 'Isometric NE', nw: 'Isometric NW', sw: 'Isometric SW', se: 'Isometric SE', top: 'Top', front: 'Front' };
    toast(`Camera: ${names[p] || p.toUpperCase()}`, 1400);
  }
  return ok;
}

function renderCameraViewpointsUi() {
  const listEl = $('viewpointsList');
  if (!listEl) return;
  const vps = state.cameraViewpoints || [];
  if (!vps.length) {
    listEl.replaceChildren(hint('Save named camera viewpoints to jump back instantly (saved in Local Projects & Share URLs).'));
    return;
  }
  listEl.replaceChildren(...vps.map((vp, idx) => h('div', { class: 'viewpoint-row' },
    h('button', {
      type: 'button',
      class: 'sm vp-jump',
      title: `Jump to camera viewpoint "${vp.name}"`,
      onclick: () => jumpCameraViewpoint(idx),
    }, vp.name),
    h('button', {
      type: 'button',
      class: 'sm',
      title: `Delete viewpoint "${vp.name}"`,
      onclick: () => deleteCameraViewpoint(idx),
    }, 'Del'))));
}

function saveCameraViewpoint(explicitName = null) {
  const camState = state.renderer?.getCameraState?.();
  if (!camState) return null;
  const inp = $('viewpointNameInput');
  const rawName = explicitName !== null ? String(explicitName) : String(inp?.value || '');
  const name = rawName.trim().slice(0, 32) || `View ${(state.cameraViewpoints?.length || 0) + 1}`;
  const entry = { name, pos: camState.pos, target: camState.target };
  const idx = state.cameraViewpoints.findIndex((v) => v.name.toLowerCase() === name.toLowerCase());
  if (idx >= 0) state.cameraViewpoints[idx] = entry;
  else state.cameraViewpoints.push(entry);
  if (inp && explicitName === null) inp.value = '';
  renderCameraViewpointsUi();
  toast(`Saved viewpoint "${name}"`, 1800);
  return entry;
}

function jumpCameraViewpoint(idxOrName) {
  const vps = state.cameraViewpoints || [];
  const vp = typeof idxOrName === 'number'
    ? vps[idxOrName]
    : vps.find((v) => v.name.toLowerCase() === String(idxOrName || '').toLowerCase());
  if (!vp || !state.renderer?.setCameraState) return false;
  state.activeCameraPreset = null;
  syncCameraPresetStripUi();
  state.renderer.setCameraState(vp);
  toast(`Viewpoint: ${vp.name}`, 1400);
  return true;
}

function deleteCameraViewpoint(idx) {
  if (!state.cameraViewpoints?.[idx]) return;
  const [rem] = state.cameraViewpoints.splice(idx, 1);
  renderCameraViewpointsUi();
  toast(`Deleted viewpoint "${rem.name}"`, 1500);
}

function parseUrlBookmarksParam(urlParams, decodedPayload = null) {
  const rawQ = urlParams.get('bm') || urlParams.get('bookmarks');
  if (rawQ) {
    try {
      const parsed = JSON.parse(rawQ);
      if (Array.isArray(parsed)) return normalizeBookmarks(parsed);
    } catch {}
  }
  const fromPayload = decodedPayload?.bookmarks || decodedPayload?.bm;
  if (Array.isArray(fromPayload)) return normalizeBookmarks(fromPayload);
  return [];
}

function parseUrlViewpointsParam(urlParams, decodedPayload = null) {
  const rawQ = urlParams.get('vp') || urlParams.get('viewpoints');
  if (rawQ) {
    try {
      const parsed = JSON.parse(rawQ);
      if (Array.isArray(parsed)) return normalizeCameraViewpoints(parsed);
    } catch {}
  }
  const fromPayload = decodedPayload?.viewpoints || decodedPayload?.vp;
  if (Array.isArray(fromPayload)) return normalizeCameraViewpoints(fromPayload);
  return [];
}

async function buildShareUrl() {
  const base = `${window.location.origin}${window.location.pathname}`;
  const seedRaw = state.worldSeedRaw && state.worldSeedRaw !== '0' ? state.worldSeedRaw : '';
  const bms = (state.bookmarks || []).map((b) => ({ gt: b.gt, label: b.label }));
  const vps = (state.cameraViewpoints || []).map((v) => ({ name: v.name, pos: v.pos, target: v.target }));
  if (state.loadedTemplateId && state.loadedTemplateClean && (state.tlState?.gt | 0) === 0) {
    const qs = new URLSearchParams({ tpl: state.loadedTemplateId, v: state.version });
    if (seedRaw) qs.set('seed', seedRaw);
    if (bms.length) qs.set('bm', JSON.stringify(bms));
    if (vps.length) qs.set('vp', JSON.stringify(vps));
    return `${base}?${qs.toString()}`;
  }
  const liveCircuit = {
    ...state.circuit,
    environment: getSelectedWorldEnvironment(),
    blocks: state.tlState ? getBlocksArray() : (state.circuit?.blocks || []),
    inventories: state.tlState?.inventories || state.circuit?.inventories,
    entities: state.tlState?.entities || state.circuit?.entities,
  };
  if (liveCircuit.inventories && !liveCircuit.inventories.length) delete liveCircuit.inventories;
  if (liveCircuit.entities && !liveCircuit.entities.length) delete liveCircuit.entities;
  const payload = { v: state.version, c: liveCircuit };
  if (seedRaw) payload.seed = seedRaw;
  if (bms.length) payload.bookmarks = bms;
  if (vps.length) payload.viewpoints = vps;
  const encoded = await compressCircuitToHash(payload);
  const qs = new URLSearchParams();
  if (seedRaw) qs.set('seed', seedRaw);
  const qStr = qs.toString();
  return qStr ? `${base}?${qStr}#c=${encoded}` : `${base}#c=${encoded}`;
}

async function copyShareLink() {
  if (!state.circuit) return;
  try {
    const url = await buildShareUrl();
    if (url.length > 100000) {
      toast('Circuit is too large for a URL permalink — use Export .litematic or .json instead.', 4500);
      return;
    }
    try {
      await navigator.clipboard.writeText(url);
      toast(`Copied share link (${url.length.toLocaleString()} chars)`);
    } catch {
      window.history.replaceState(null, '', url);
      toast('Share link written to browser address bar (clipboard unavailable)', 4000);
    }
  } catch (err) {
    console.error(err);
    toast(`Share link failed: ${err.message}`, 4000);
  }
}

async function exportCurrentCircuit(fmt) {
  if (!state.circuit || !fmt) return;
  if (fmt === 'share') {
    await copyShareLink();
    return;
  }
  const liveCircuit = {
    ...state.circuit,
    blocks: state.tlState ? getBlocksArray() : state.circuit.blocks,
    inventories: state.tlState?.inventories || state.circuit.inventories,
    entities: state.tlState?.entities || state.circuit.entities,
  };
  if (fmt === 'blueprint_png') {
    if (!state.renderer?.renderSixAngleBlueprintPng) {
      toast('3D renderer not ready for blueprint capture.', 3000);
      return;
    }
    toast('Rendering 6-angle blueprint PNG...', 2000);
    const blob = await state.renderer.renderSixAngleBlueprintPng({
      name: formatTemplateName(liveCircuit.name),
      version: VERSION_LABELS[state.version] || state.version,
      blockCount: liveCircuit.blocks?.length || 0,
      entityCount: liveCircuit.entities?.length || 0,
      gt: state.tlState?.gt || 0,
      inputs: liveCircuit.inputs || [],
      outputs: liveCircuit.outputs || [],
    });
    const bpName = `${fileBase(liveCircuit.name)}_blueprint.png`;
    downloadBlob(blob, bpName);
    toast(`Exported ${bpName}`);
    return;
  }
  if (fmt === 'html_report') {
    const html = await buildOfflineHtmlReport({ circuit: liveCircuit });
    const repName = `${fileBase(liveCircuit.name)}_report.html`;
    downloadBlob(new Blob([html], { type: 'text/html;charset=utf-8' }), repName);
    toast(`Exported ${repName}`);
    return;
  }
  if (fmt === 'datapack') {
    const dpVersionMap = {
      java_1_21: '1.21',
      java_1_21_exp: '1.21.2',
      java_1_21_4: '1.21.4',
      java_26_1: '1.21.5',
    };
    const mcVer = dpVersionMap[state.version] || '1.21.4';
    const dpBytes = await exportDatapackZipBytes(liveCircuit, {
      namespace: 'rsenginemc',
      mc_version: mcVer,
      includeLoadTag: true,
    });
    const dpName = `${fileBase(liveCircuit.name)}_datapack_${mcVer.replace(/\./g, '_')}.zip`;
    downloadBlob(new Blob([dpBytes], { type: 'application/zip' }), dpName);
    toast(`Exported ${dpName} (MC ${mcVer}, place/clear/reset_inputs)`);
    return;
  }
  if (fmt === 'vcd') {
    const vcdText = buildWaveformVcdText({ autoCapture: true });
    const vcdName = `${fileBase(liveCircuit.name)}.vcd`;
    downloadBlob(new Blob([vcdText], { type: 'text/plain;charset=utf-8' }), vcdName);
    toast(`Exported ${vcdName}`);
    return;
  }
  const ext = fmt === 'schem3' ? 'schem' : fmt;
  const filename = `${fileBase(liveCircuit.name)}${fmt === 'schem3' ? '_v3' : ''}.${ext}`;
  if (fmt === 'litematic') {
    downloadBlob(new Blob([await exportLitematicBytes(liveCircuit)], { type: 'application/octet-stream' }), filename);
  } else if (fmt === 'schem') {
    downloadBlob(new Blob([await exportSchemBytes(liveCircuit)], { type: 'application/octet-stream' }), filename);
  } else if (fmt === 'schem3') {
    downloadBlob(new Blob([await exportSchemV3Bytes(liveCircuit)], { type: 'application/octet-stream' }), filename);
  } else if (fmt === 'nbt') {
    downloadBlob(new Blob([await exportStructureNbtBytes(liveCircuit)], { type: 'application/octet-stream' }), filename);
  } else if (fmt === 'mcstructure') {
    downloadBlob(new Blob([await exportMcstructureBytes(liveCircuit)], { type: 'application/octet-stream' }), filename);
  } else if (fmt === 'mcfunction') {
    downloadBlob(new Blob([exportMcfunctionText(liveCircuit)], { type: 'text/plain' }), filename);
  } else if (fmt === 'json') {
    downloadBlob(new Blob([JSON.stringify(liveCircuit, null, 2)], { type: 'application/json' }), filename);
  }
  toast(`Exported ${filename}`);
}

function flushVisibleTab() {
  if (isInspectorVisible()) {
    if (state._entitiesDirty) renderEntitiesList(state.tlState?.entities || []);
    if (state._inspectorDirty && state.selectedPos) updateInspector(state.selectedPos);
  }
  if (isCodeTabVisible() && (state.decompileDirty || !state.decompileReport)) {
    refreshDecompileNow();
  }
  if (isSidebarVisible() && !$('tab-video').hidden) {
    renderMaterialListBom();
  }
}

// --- UI Event Wiring & Bootstrap ---
function selectTab(btn) {
  for (const b of document.querySelectorAll('.tab-btn')) {
    const active = b === btn;
    b.setAttribute('aria-selected', String(active));
    b.tabIndex = active ? 0 : -1;
    $(`tab-${b.dataset.tab}`).hidden = !active;
  }
  flushVisibleTab();
}

function setPanelVisible(visible) {
  const shell = $('appShell');
  shell.classList.toggle('panel-hidden', !visible);
  shell.classList.toggle('panel-collapsed', !visible);
  $('btnTogglePanel').setAttribute('aria-pressed', String(visible));
  const bd = $('sidebarBackdrop');
  if (bd) {
    const isOverlay = window.matchMedia('(max-width: 900px)').matches;
    bd.hidden = !(visible && isOverlay);
  }
  state.renderer?.resize();
  if (visible) {
    hideSelectionPill();
    flushVisibleTab();
  }
}

// --- UI Theme (Dark / Light CAD Interface) ---
function applyUiTheme(theme, persist = true) {
  const isLight = theme === 'light';
  document.documentElement.dataset.theme = isLight ? 'light' : 'dark';
  const btn = $('btnThemeToggle');
  if (btn) btn.setAttribute('aria-pressed', String(isLight));
  if (persist) {
    try { localStorage.setItem('rsenginemc_theme', isLight ? 'light' : 'dark'); } catch {}
  }
  ruler.draw();
  if (waveform.open) waveform.draw();
}

function toggleUiTheme() {
  const cur = document.documentElement.dataset.theme === 'light' ? 'light' : 'dark';
  const next = cur === 'light' ? 'dark' : 'light';
  applyUiTheme(next, true);
  toast(`Interface theme: ${next === 'light' ? 'Light' : 'Dark'}`);
}

// --- Searchable Template Gallery Modal (Ctrl+K) ---
const GALLERY_CATS = {
  featured: new Set([
    'equid_camel_tadpole_trader_lab', 'open_water_fishing_conduit_bell_rig', 'anvil_grindstone_composter_cauldron_workshop',
    'jukebox_allay_parrot_duplicator', 'axolotl_guardian_trident_arena', 'swamp_husk_snowgolem_biome_lab',
    'lingering_creeper_evoker_arena', 'bee_goat_ravager_village_ranch', 'bedrock_cauldron_bookshelf_pufferfish_lab',
    'witch_shulker_spider_combat_lab', 'nether_gold_blaze_strider_farm', 'milestone_100_aquatic_sniffer_tnt_park',
    'spawner_disc_silverfish_arena', 'frost_dripstone_copper_jukebox_lab', 'nether_piglin_armadillo_ghast_arena',
    'auto_melon_moss_campfire_farm', 'end_portal_stronghold_trading_hall', 'frost_honey_flaming_tripwire_lab',
    'nether_portal_fire_anvil_lab', 'enchanting_turtle_enderman_lab', 'slime_fox_guardian_crystal_lab',
    'pale_garden_warden_chorus_lab', 'wither_tnt_blast_chamber_lab', 'villager_trading_raid_trial_lab',
    'nether_blast_chamber_lab', 'trial_potion_breeze_golem_lab', 'villager_rail_iceboat_cauldron_lab',
    'allay_nonstackable_sorter', 'lightning_rod_storm_lab', 'sponge_kelp_bud_lab',
    'auto_brewing_station', 'diagonal_piston_bolt_segment', 'multi_item_sorter_mis_1wide',
    'hopper_minecart_super_smelter', 'auto_crafter_honey_recycler', 'slime_chunk_farm_lcg',
    'analog_redcoder_16ch', 'instant_vertical_droppervator',
    'flush_2x2_jeb_door', '3x3_spiral_piston_door', 'shulker_box_unloader_1wide', 'calibrated_sculk_freq_decoder',
    'zero_tick_update_order', 'double_piston_extender', 'instant_repeater_wire', 'piston_feed_tape',
    'qc_tree_farm_utf', 'slimestone_mbe_flying_machine',
    'flying_machine_2way', 'slimestone_interleaved_quarry', 'minecraft_piston_door',
    'java_tnt_duper', 'sticky_piston_tff', 'impulsesv_item_sorter', 'shulker_loader_slice',
    'cpu_pipeline_32', 'tnt_cannon', 'copper_bulb_tff', 'xor_gate', 'xor_bulky',
  ]),
  world: new Set([
    'equid_camel_tadpole_trader_lab', 'open_water_fishing_conduit_bell_rig', 'anvil_grindstone_composter_cauldron_workshop',
    'jukebox_allay_parrot_duplicator', 'axolotl_guardian_trident_arena', 'swamp_husk_snowgolem_biome_lab',
    'lingering_creeper_evoker_arena', 'bee_goat_ravager_village_ranch', 'bedrock_cauldron_bookshelf_pufferfish_lab',
    'witch_shulker_spider_combat_lab', 'nether_gold_blaze_strider_farm', 'milestone_100_aquatic_sniffer_tnt_park',
    'spawner_disc_silverfish_arena', 'frost_dripstone_copper_jukebox_lab', 'nether_piglin_armadillo_ghast_arena',
    'auto_melon_moss_campfire_farm', 'end_portal_stronghold_trading_hall', 'frost_honey_flaming_tripwire_lab',
    'nether_portal_fire_anvil_lab', 'enchanting_turtle_enderman_lab', 'slime_fox_guardian_crystal_lab',
    'pale_garden_warden_chorus_lab', 'wither_tnt_blast_chamber_lab', 'villager_trading_raid_trial_lab',
    'nether_blast_chamber_lab', 'trial_potion_breeze_golem_lab', 'villager_rail_iceboat_cauldron_lab',
    'lightning_rod_storm_lab', 'sponge_kelp_bud_lab',
    'diagonal_piston_bolt_segment',
    'calibrated_sculk_freq_decoder',
    'zero_tick_update_order', 'double_piston_extender', 'instant_repeater_wire', 'piston_feed_tape',
    'slimestone_mbe_flying_machine', 'slimestone_interleaved_quarry',
    'flying_machine_2way', 'java_tnt_duper', 'creeper_trapdoor_farm', 'ender_pearl_stasis_chamber',
    'copper_age_wind_shelf_sorter', 'mace_wind_cramming_trap', 'instant_wallstone_leafstone',
    'dripstone_lava_basalt_farm', 'beehive_froglight_smelter', 'cobblestone_generator',
    'daylight_sensor_lamp', 'cactus_auto_farm', 'portal_chunk_loader_rollercoaster',
    'cobble_generator', 'concrete_hardener', 'daylight_lamp',
  ]),
  farms: new Set([
    'equid_camel_tadpole_trader_lab', 'open_water_fishing_conduit_bell_rig', 'anvil_grindstone_composter_cauldron_workshop',
    'jukebox_allay_parrot_duplicator', 'axolotl_guardian_trident_arena', 'swamp_husk_snowgolem_biome_lab',
    'lingering_creeper_evoker_arena', 'bee_goat_ravager_village_ranch', 'bedrock_cauldron_bookshelf_pufferfish_lab',
    'witch_shulker_spider_combat_lab', 'nether_gold_blaze_strider_farm', 'milestone_100_aquatic_sniffer_tnt_park',
    'spawner_disc_silverfish_arena', 'frost_dripstone_copper_jukebox_lab', 'nether_piglin_armadillo_ghast_arena',
    'auto_melon_moss_campfire_farm', 'end_portal_stronghold_trading_hall',
    'enchanting_turtle_enderman_lab', 'slime_fox_guardian_crystal_lab',
    'pale_garden_warden_chorus_lab', 'wither_tnt_blast_chamber_lab', 'villager_trading_raid_trial_lab',
    'trial_potion_breeze_golem_lab', 'lightning_rod_storm_lab', 'sponge_kelp_bud_lab',
    'slime_chunk_farm_lcg', 'enderman_xp_farm_endermite',
    'qc_tree_farm_utf', 'auto_wool_farm', 'iron_golem_farm_killchamber', 'bonemeal_bamboo_farm',
    'auto_crafter_iron_blocks', 'creeper_trapdoor_farm', 'cactus_auto_farm',
    'beehive_froglight_smelter', 'villager_iron_farm', 'piglin_bartering_farm',
    'dripstone_lava_basalt_farm',
  ]),
  storage: new Set([
    'anvil_grindstone_composter_cauldron_workshop', 'jukebox_allay_parrot_duplicator',
    'bedrock_cauldron_bookshelf_pufferfish_lab',
    'villager_rail_iceboat_cauldron_lab', 'allay_nonstackable_sorter',
    'auto_brewing_station', 'multi_item_sorter_mis_1wide',
    'hopper_minecart_super_smelter', 'auto_crafter_honey_recycler',
    'instant_vertical_droppervator', 'shulker_box_unloader_1wide',
    'impulsesv_item_sorter', 'shulker_loader_slice', 'unstackable_sorter', 'minecart_unloader_station',
    'dropper_item_elevator', 'chest_boat_4hopper_unloader', 'blue_ice_item_highway', 'minecart_station',
    'copper_age_wind_shelf_sorter', 'bedrock_movable_chest', 'portal_chunk_loader_rollercoaster',
    'slimestone_mbe_flying_machine',
  ]),
};

function updateDynamicUiCounts() {
  const tplCount = state.allTemplates?.length || 0;
  if (tplCount > 0) {
    const btnT = $('btnTemplates');
    if (btnT) {
      btnT.title = `Browse all ${tplCount} templates (Ctrl+K)`;
      btnT.setAttribute('aria-label', `Browse all ${tplCount} templates`);
    }
    const mobT = $('mobileTemplatesLabel');
    if (mobT) mobT.textContent = `Template gallery (${tplCount})`;
    const scT = $('scTemplatesRow');
    if (scT) scT.textContent = `Browse all ${tplCount} templates`;
    const galCnt = $('tplGalleryCount');
    if (galCnt && !state.tplGalleryQuery && state.tplGalleryCat === 'all') {
      galCnt.textContent = `${tplCount} templates`;
    }
  }
  const blkCount = getBlockCatalog().length || 0;
  if (blkCount > 0) {
    const fmt = blkCount.toLocaleString();
    const moreBtn = $('btnMoreBlocks');
    if (moreBtn) {
      moreBtn.title = `Browse all ${fmt} Minecraft blocks (B)`;
      moreBtn.setAttribute('aria-label', `All ${fmt} Minecraft blocks`);
    }
    const bSearch = $('blockSearchInput');
    if (bSearch) bSearch.placeholder = `Search ${fmt} Minecraft blocks...`;
    const bCnt = $('blockBrowserCount');
    if (bCnt && !bCnt.textContent.trim()) bCnt.textContent = `${fmt} blocks`;
    const scB = $('scBlocksRow');
    if (scB) scB.textContent = `Open ${fmt}-block creative browser`;
  }
}

const TPL_FAV_STORAGE_KEY = 'rsenginemc_tpl_favorites_v1';

function loadTemplateFavorites() {
  try {
    const raw = localStorage.getItem(TPL_FAV_STORAGE_KEY);
    const arr = raw ? JSON.parse(raw) : [];
    state.tplFavorites = new Set(Array.isArray(arr) ? arr.map(String) : []);
  } catch {
    state.tplFavorites = new Set();
  }
}

function saveTemplateFavorites() {
  try {
    localStorage.setItem(TPL_FAV_STORAGE_KEY, JSON.stringify(Array.from(state.tplFavorites)));
  } catch {}
}

function toggleTemplateFavorite(name) {
  if (!name) return false;
  let added = false;
  if (state.tplFavorites.has(name)) {
    state.tplFavorites.delete(name);
  } else {
    state.tplFavorites.add(name);
    added = true;
  }
  saveTemplateFavorites();
  renderTemplateGallery();
  return added;
}

function ensureTemplateMetaCache() {
  if (!state.engine || !state.allTemplates?.length) return;
  for (let i = 0; i < state.allTemplates.length; i++) {
    const name = state.allTemplates[i]?.name;
    if (!name || state._tplMetaCache.has(name)) continue;
    try {
      const c = state.engine.call('get_template', { name });
      state._tplMetaCache.set(name, {
        blk: Array.isArray(c?.blocks) ? c.blocks.length : 0,
        io: (Array.isArray(c?.inputs) ? c.inputs.length : 0) + (Array.isArray(c?.outputs) ? c.outputs.length : 0),
        ent: Array.isArray(c?.entities) ? c.entities.length : 0,
      });
    } catch {
      state._tplMetaCache.set(name, { blk: 0, io: 0, ent: 0 });
    }
  }
}

function classifyTemplateTags(t) {
  const name = String(t?.name || '');
  const text = `${name} ${formatTemplateName(name)} ${t?.description || ''}`.toLowerCase();
  const tags = new Set();
  if (/piston|jeb|spiral|door|dpe|flying|slime|honey|quarry|bolt|tape|bud|qc_|duper|extender|pusher|cobble|tree_farm|gravity/.test(text)) tags.add('piston');
  if (/sculk|warden|catalyst|calibrat/.test(text)) tags.add('sculk');
  if (/copper|bulb|lightning|patina|shelf|golem|trial|vault/.test(text)) tags.add('copper');
  if (/nether|piglin|ghast|blaze|strider|hoglin|wither|anchor|basalt|lava|barter|portal/.test(text)) tags.add('nether');
  if (/farm|arena|ranch|spawner|golem|creeper|sheep|wool|bee|frog|slime|enderman|silverfish|armadillo|shulker|witch|spider|sniffer|dolphin|squid|fox|guardian|turtle|combat|aquatic|goat|ocelot|puffer|evoker|ravager|vex|lingering|allay|parrot|rabbit|axolotl|husk|snow_?golem|horse|donkey|equid|camel|llama|vindicator|tadpole|trader|trident|fishing/.test(text)) tags.add('mob_farm');
  if (/villager|trading|raid|bell|cure|gossip|village|trader/.test(text)) tags.add('villager');
  if (/minecart|rail|cart|boat|station|smelter|unloader|rollercoaster|highway|ice/.test(text)) tags.add('minecart');
  if (/analog|comparator|redcoder|subtractor|\bss\b|sorter|\bmis\b|crafter|brewing|cauldron|jukebox|lectern|bookshelf|enchant|signal|anvil|grindstone|composter/.test(text)) tags.add('analog');
  if (/zero_tick|0-tick|0-gt|instant|wallstone|leafstone/.test(text)) tags.add('zero_tick');
  const meta = state._tplMetaCache.get(name);
  if (meta && meta.ent > 0 && /mob|farm|arena|lab|park/.test(text)) tags.add('mob_farm');
  return tags;
}

function classifyTemplate(name) {
  if (GALLERY_CATS.world.has(name)) return 'World Logic';
  if (GALLERY_CATS.farms.has(name)) return 'Farms';
  if (GALLERY_CATS.storage.has(name)) return 'Storage';
  if (GALLERY_CATS.featured.has(name)) return 'Featured';
  return 'Logic';
}

function applyTemplateGalleryFocus(idx) {
  const grid = $('tplGalleryGrid');
  if (!grid) return;
  const cards = grid.querySelectorAll('.tpl-card');
  if (!cards.length) { state.tplGalleryFocusIdx = -1; return; }
  const clamped = Math.max(0, Math.min(cards.length - 1, idx));
  state.tplGalleryFocusIdx = clamped;
  for (let i = 0; i < cards.length; i++) {
    cards[i].classList.toggle('kbd-focus', i === clamped);
  }
  cards[clamped].scrollIntoView({ block: 'nearest' });
}

function loadTemplateFromGalleryCard(name) {
  $('templateGalleryModal')?.close();
  const sel = $('templateSelect');
  if (sel) {
    sel.value = name;
    sel.dispatchEvent(new Event('change'));
  }
}

function renderTemplateGallery() {
  const grid = $('tplGalleryGrid');
  if (!grid) return;
  const q = state.tplGalleryQuery.trim().toLowerCase();
  const cat = state.tplGalleryCat;
  const tag = state.tplGalleryTag || 'all';
  const all = [
    ...state.allTemplates,
    { name: '__blank__', description: 'Start from an empty 7×7 smooth stone platform and build freely.' },
  ];
  const filtered = all.filter((t) => {
    if (cat === 'featured' && !GALLERY_CATS.featured.has(t.name)) return false;
    if (cat === 'world' && !GALLERY_CATS.world.has(t.name)) return false;
    if (cat === 'farms' && !GALLERY_CATS.farms.has(t.name)) return false;
    if (cat === 'storage' && !GALLERY_CATS.storage.has(t.name)) return false;
    if (cat === 'logic' && (GALLERY_CATS.world.has(t.name) || GALLERY_CATS.farms.has(t.name) || GALLERY_CATS.storage.has(t.name))) return false;
    if (tag === 'favorites') {
      if (!state.tplFavorites.has(t.name)) return false;
    } else if (tag !== 'all') {
      if (t.name === '__blank__' || !classifyTemplateTags(t).has(tag)) return false;
    }
    if (!q) return true;
    const lbl = formatTemplateName(t.name).toLowerCase();
    return lbl.includes(q) || t.name.toLowerCase().includes(q) || (t.description || '').toLowerCase().includes(q);
  });
  const tplFilteredCnt = filtered.filter((t) => t.name !== '__blank__').length;
  $('tplGalleryCount').textContent = `${tplFilteredCnt} / ${state.allTemplates.length} templates`;
  if (!filtered.length) {
    state.tplGalleryFocusIdx = -1;
    const emptyMsg = tag === 'favorites' && !q
      ? 'No favorite templates yet. Click the star on any template card to pin it.'
      : `No templates match "${state.tplGalleryQuery || tag}".`;
    grid.replaceChildren(h('div', { class: 'bb-empty' }, emptyMsg));
    return;
  }
  const curName = state.circuit?.name;
  if (state.tplGalleryFocusIdx >= filtered.length) state.tplGalleryFocusIdx = 0;
  grid.replaceChildren(...filtered.map((t, idx) => {
    const isFav = state.tplFavorites.has(t.name);
    const meta = t.name === '__blank__'
      ? { blk: 49, io: 0, ent: 0 }
      : (state._tplMetaCache.get(t.name) || null);
    const favBtn = h('button', {
      type: 'button',
      class: 'tpl-fav-btn',
      'aria-pressed': String(isFav),
      'aria-label': `${isFav ? 'Remove' : 'Add'} ${formatTemplateName(t.name)} ${isFav ? 'from' : 'to'} favorites`,
      title: isFav ? 'Remove from favorites' : 'Pin to favorites',
      onclick: (ev) => {
        ev.stopPropagation();
        toggleTemplateFavorite(t.name);
      },
    }, icon(isFav ? 'star-fill' : 'star', 'i i-sm'));
    const pills = meta
      ? h('span', { class: 'tpl-card-pills' },
          h('span', { class: 'tpl-pill' }, `BLK ${meta.blk}`),
          h('span', { class: 'tpl-pill' }, `I/O ${meta.io}`),
          h('span', { class: 'tpl-pill' }, `ENT ${meta.ent}`))
      : null;
    return h('div', {
      role: 'button',
      tabindex: '0',
      'data-tpl-name': t.name,
      class: `tpl-card${t.name === curName ? ' active' : ''}${idx === state.tplGalleryFocusIdx ? ' kbd-focus' : ''}`,
      onclick: guard(() => loadTemplateFromGalleryCard(t.name)),
      onkeydown: (ev) => {
        if (ev.key === 'Enter' || ev.key === ' ') {
          ev.preventDefault();
          guard(() => loadTemplateFromGalleryCard(t.name))();
        }
      },
    },
    h('span', { class: 'tpl-card-head' },
      h('span', { class: 'tpl-card-cat' }, t.name === '__blank__' ? 'Blank' : classifyTemplate(t.name)),
      favBtn),
    h('span', { class: 'tpl-card-name' }, formatTemplateName(t.name)),
    h('span', { class: 'tpl-card-desc' }, t.description || t.name),
    pills);
  }));
}

function openTemplateGallery() {
  const dlg = $('templateGalleryModal');
  if (!dlg) return;
  ensureTemplateMetaCache();
  state.tplGalleryFocusIdx = 0;
  renderTemplateGallery();
  if (!dlg.open) dlg.showModal();
  if (!window.matchMedia('(pointer: coarse)').matches) {
    setTimeout(() => $('tplGallerySearch')?.focus(), 20);
  }
}

// --- 1-Click Live In-Browser WebAssembly Benchmark Suite ---
async function runBrowserBenchSuite() {
  if (!state.engine) return [];
  const tbody = $('benchResultsBody');
  const copyBtn = $('btnCopyBenchMd');
  setStatus('benchStatus', 'Running...', 'warn');
  if (copyBtn) copyBtn.disabled = true;
  tbody.replaceChildren(h('tr', {}, h('td', { colspan: '4', class: 'dim' }, 'Running active-switching WebAssembly benchmarks...')));

  const rows = [];
  const yieldPaint = () => new Promise((r) => setTimeout(r, 16));
  const addRow = (name, rateText, vsVanilla, elapsedMs, highlight = false) => {
    rows.push({ name, rateText, vsVanilla, elapsedMs });
    if (rows.length === 1) tbody.replaceChildren();
    tbody.appendChild(h('tr', {},
      h('td', {}, name),
      h('td', { class: highlight ? 'val-hi' : '' }, rateText),
      h('td', { class: highlight ? 'val-hi' : '' }, vsVanilla),
      h('td', { class: 'dim' }, `${elapsedMs.toFixed(2)} ms`)));
  };

  try {
    // 1. Active-toggling Compiled JIT on cpu_pipeline_32 (500K GT)
    await yieldPaint();
    const pipe = state.engine.call('get_template', { name: 'cpu_pipeline_32' });
    const jc = state.engine.call('jit_compile', { circuit: pipe, version: 'java_1_21' });
    const jTicks = 500_000;
    const t0 = performance.now();
    state.engine.call('jit_bench_active', { jit_id: jc.jit_id, ticks: jTicks });
    const jMs = Math.max(0.05, performance.now() - t0);
    state.engine.call('jit_close', { jit_id: jc.jit_id });
    const jTps = jTicks / (jMs / 1000);
    addRow('WASM JIT (cpu_pipeline_32, active)', formatTps(jTps), `${Math.round(jTps / 20).toLocaleString()}x`, jMs, true);

    // 2. Active-toggling Voxel Simulator on cpu_pipeline_32 (2K GT)
    await yieldPaint();
    const vTicks = 2_000;
    const t1 = performance.now();
    state.engine.call('voxel_bench_active', { circuit: pipe, version: 'java_1_21', ticks: vTicks });
    const vMs = Math.max(0.05, performance.now() - t1);
    const vTps = vTicks / (vMs / 1000);
    addRow('WASM Voxel (cpu_pipeline_32, active)', formatTps(vTps), `${Math.round(vTps / 20).toLocaleString()}x`, vMs, false);

    // 3. Formal Truth-Table Verification (xor_gate x 100)
    await yieldPaint();
    const xor = state.engine.call('get_template', { name: 'xor_gate' });
    const t2 = performance.now();
    for (let i = 0; i < 100; i++) state.engine.call('verify_truth_table', { circuit: xor, spec: 'Y = A ^ B', require_drc: false });
    const xMs = Math.max(0.05, performance.now() - t2);
    const xRate = 100 / (xMs / 1000);
    addRow('Formal Verify (xor_gate, 4 vec)', `${Math.round(xRate).toLocaleString()} runs/s`, 'Bit-exact DAG', xMs, true);

    // 4. Analog 16x16=256 Verification (analog_subtractor x 25)
    await yieldPaint();
    const sub = state.engine.call('get_template', { name: 'analog_subtractor' });
    const t3 = performance.now();
    for (let i = 0; i < 25; i++) state.engine.call('verify_truth_table', { circuit: sub, spec: 'Y = sub(A, B)', require_drc: false });
    const aMs = Math.max(0.05, performance.now() - t3);
    const aVecRate = (25 * 256) / (aMs / 1000);
    addRow('Analog 256-Vec Verify (subtractor)', `${(aVecRate / 1e3).toFixed(1)}K vec/s`, `${(aMs / 25).toFixed(2)} ms/run`, aMs, false);

    // 5. World-Logic Light & Spawn Analysis (creeper_trapdoor_farm x 20)
    await yieldPaint();
    const creeper = state.engine.call('get_template', { name: 'creeper_trapdoor_farm' });
    const t4 = performance.now();
    for (let i = 0; i < 20; i++) state.engine.call('analyze_world_logic', { circuit: creeper, version: 'java_1_21_4' });
    const wMs = Math.max(0.05, performance.now() - t4);
    const wRate = 20 / (wMs / 1000);
    addRow('World Logic Light+Spawn (379 blk)', `${Math.round(wRate).toLocaleString()} scans/s`, `${(wMs / 20).toFixed(2)} ms/scan`, wMs, false);

    // 6. 2-Way Slimestone Flying Machine + Auto-Bounce (10 round-trips = 960 GT)
    await yieldPaint();
    const flyer = state.engine.call('get_template', { name: 'flying_machine_2way' });
    const t5 = performance.now();
    for (let i = 0; i < 10; i++) {
      state.engine.call('simulate', { circuit: flyer, version: 'java_1_21_4', ticks: 96, schedule: [{ gt: 0, port: 'LAUNCH', value: 1 }] });
    }
    const fMs = Math.max(0.05, performance.now() - t5);
    const fTps = 960 / (fMs / 1000);
    addRow('Slimestone 2-Way Flying Machine', formatTps(fTps), `${Math.round(fTps / 20).toLocaleString()}x`, fMs, true);

    // 7. Carpet MBE Flying Machine (Chest + Smelting Furnace + QC Dispenser, 480 GT)
    await yieldPaint();
    const mbe = state.engine.call('get_template', { name: 'slimestone_mbe_flying_machine' });
    const t6 = performance.now();
    for (let i = 0; i < 10; i++) {
      state.engine.call('simulate', { circuit: mbe, version: 'java_1_21_4', ticks: 48, schedule: [{ gt: 0, port: 'LAUNCH', value: 1 }] });
    }
    const mMs = Math.max(0.05, performance.now() - t6);
    const mTps = 480 / (mMs / 1000);
    addRow('Carpet MBE Flying Machine (BE+QC)', formatTps(mTps), `${Math.round(mTps / 20).toLocaleString()}x`, mMs, false);

    // 8. 0-Tick Rail Update-Order Generator (Left vs Right waves, 20 runs = 400 GT)
    await yieldPaint();
    const ztick = state.engine.call('get_template', { name: 'zero_tick_update_order' });
    const t7 = performance.now();
    for (let i = 0; i < 20; i++) {
      state.engine.call('simulate', {
        circuit: ztick,
        version: 'java_1_21_4',
        ticks: 20,
        schedule: [{ gt: 0, port: i % 2 === 0 ? 'LEFT_A' : 'RIGHT_B', value: 1 }],
      });
    }
    const zMs = Math.max(0.05, performance.now() - t7);
    const zTps = 400 / (zMs / 1000);
    addRow('0-Tick Update-Order Generator', formatTps(zTps), `${Math.round(zTps / 20).toLocaleString()}x`, zMs, false);

    state.lastBenchRows = rows;
    setStatus('benchStatus', `Done (${rows.length} checks)`, 'pass');
    if (copyBtn) copyBtn.disabled = false;
  } catch (err) {
    setStatus('benchStatus', 'Error', 'fail');
    tbody.replaceChildren(h('tr', {}, h('td', { colspan: '4', class: 'dim' }, `Error: ${err.message}`)));
  }
  return rows;
}

function openBenchModal() {
  const dlg = $('benchModal');
  if (dlg && !dlg.open) dlg.showModal();
}

function openQuickDropModal() {
  const dlg = $('quickDropModal');
  if (dlg && !dlg.open) dlg.showModal();
}

function openShortcutsModal() {
  const dlg = $('shortcutsModal');
  if (dlg && !dlg.open) dlg.showModal();
}

function wireModalBackdropClose(dlg) {
  if (!dlg) return;
  dlg.addEventListener('click', (e) => {
    if (e.target === dlg) dlg.close();
  });
}

function loadPastedBuildText(raw) {
  const text = String(raw || '').trim();
  if (!text) return toast('Paste RSEngineMC JSON or .mcfunction commands first.');
  let parsed;
  if (text.startsWith('{')) {
    parsed = JSON.parse(text);
    if (!parsed || !Array.isArray(parsed.blocks)) throw new Error('JSON must contain a "blocks" array.');
  } else {
    parsed = parseMcfunctionText(text, 'pasted_build');
    if (!parsed.blocks.length) throw new Error('No setblock/fill commands found.');
  }
  openFresh(parsed);
  $('quickDropModal')?.close();
  toast(`Loaded pasted build (${plural(parsed.blocks.length, 'block')})`);
}

function wireTopbar() {
  for (const btn of document.querySelectorAll('.tool-btn')) btn.onclick = () => setTool(btn.dataset.tool);
  const envButtons = document.querySelectorAll('.env-btn');
  const envOrder = ['dark', 'daylight', 'minecraft', 'studio'];
  const setEnvMode = (env) => {
    state.renderer?.setEnvironment(env);
    setPressed(envButtons, (b) => b.dataset.env === env);
    const lbl = $('mobileEnvLabel');
    if (lbl) lbl.textContent = env[0].toUpperCase() + env.slice(1);
  };
  for (const btn of envButtons) {
    btn.onclick = () => setEnvMode(btn.dataset.env);
  }
  const lightBtn = $('btnLightOverlay');
  if (lightBtn) lightBtn.onclick = guard(toggleLightOverlayUI);
  const subtickBtn = $('btnSubtickOverlay');
  if (subtickBtn) subtickBtn.onclick = guard(toggleSubtickOverlayUI);
  if ($('btnQuickXray')) $('btnQuickXray').onclick = guard(toggleQuickXray);
  $('btnTogglePanel').onclick = () => setPanelVisible(!isSidebarVisible());
  if ($('btnCloseSidebar')) $('btnCloseSidebar').onclick = () => setPanelVisible(false);
  if ($('sidebarBackdrop')) $('sidebarBackdrop').onclick = () => setPanelVisible(false);

  if ($('btnTemplates')) $('btnTemplates').onclick = () => openTemplateGallery();
  if ($('btnCmdPalette')) $('btnCmdPalette').onclick = () => openCommandPalette();
  if ($('btnBenchModal')) $('btnBenchModal').onclick = () => openBenchModal();
  if ($('btnProjects')) $('btnProjects').onclick = () => openProjectsModal();
  if ($('btnThemeToggle')) $('btnThemeToggle').onclick = () => toggleUiTheme();
  if ($('btnShortcuts')) $('btnShortcuts').onclick = () => openShortcutsModal();

  // Mobile overflow menu ("...") keeping topbar 100% overflow-free on small phones
  const mobileMore = $('mobileMoreMenu');
  if (mobileMore) {
    mobileMore.addEventListener('beforetoggle', (e) => {
      if (e.newState !== 'open') return;
      const r = $('btnMobileMore').getBoundingClientRect();
      mobileMore.style.top = `${r.bottom + 6}px`;
      mobileMore.style.left = `${Math.max(8, Math.min(r.right - 216, window.innerWidth - 224))}px`;
    });
    for (const btn of mobileMore.querySelectorAll('button')) {
      btn.onclick = guard(async () => {
        mobileMore.hidePopover();
        const act = btn.dataset.mobile;
        if (act === 'cmd-palette') openCommandPalette();
        else if (act === 'slice-hud') toggleSliceHud();
        else if (act === 'projects') openProjectsModal();
        else if (act === 'templates') openTemplateGallery();
        else if (act === 'finder') openFinderModal();
        else if (act === 'breakpoints') openBreakpointsPanel();
        else if (act === 'undo') undoBuildEdit();
        else if (act === 'redo') redoBuildEdit();
        else if (act === 'select') { setTool('select'); toast('Select region: click Corner A then Corner B'); }
        else if (act === 'measure') { setTool('measure'); toast('Measure tool: click Point A then Point B'); }
        else if (act === 'quick-xray') toggleQuickXray();
        else if (act === 'compare-file') $('compareFileInput')?.click();
        else if (act === 'chunk-borders') {
          setChunkBordersVisible(!state.chunkBordersVisible);
          toast(state.chunkBordersVisible ? '16×16 chunk borders shown' : '16×16 chunk borders hidden');
        }
        else if (act === 'toggle-hud') {
          const hidden = $('appShell').classList.toggle('hud-hidden');
          toast(hidden ? 'HUD hidden (press H to restore)' : 'HUD visible');
        }
        else if (act === 'import') openQuickDropModal();
        else if (act === 'import-mca') openMcaFileChooser();
        else if (act === 'crop-bounds') cropCircuitToNonAirBounds();
        else if (act === 'rotate-cw') rotateCircuit90CW();
        else if (act === 'mirror-x') mirrorCircuitAxis('x');
        else if (act === 'mirror-z') mirrorCircuitAxis('z');
        else if (act === 'export-litematic') await exportCurrentCircuit('litematic');
        else if (act === 'export-schem') await exportCurrentCircuit('schem');
        else if (act === 'export-mcstructure') await exportCurrentCircuit('mcstructure');
        else if (act === 'export-datapack') await exportCurrentCircuit('datapack');
        else if (act === 'export-vcd') await exportCurrentCircuit('vcd');
        else if (act === 'export-blueprint') await exportCurrentCircuit('blueprint_png');
        else if (act === 'export-html-report') await exportCurrentCircuit('html_report');
        else if (act === 'export-json') await exportCurrentCircuit('json');
        else if (act === 'share') await copyShareLink();
        else if (act === 'version-cycle') {
          const sel = $('versionSelect');
          if (sel && sel.options.length) {
            sel.selectedIndex = (sel.selectedIndex + 1) % sel.options.length;
            sel.dispatchEvent(new Event('change'));
          }
        } else if (act === 'speed-cycle') {
          const speeds = [2, 5, 20, 60, 200];
          const sel = $('playSpeed');
          const cur = Number(sel?.value || 20);
          const idx = speeds.indexOf(cur);
          const next = speeds[(idx + 1) % speeds.length];
          if (sel) sel.value = String(next);
          if ($('mobileSpeedLabel')) $('mobileSpeedLabel').textContent = `${next} tps`;
          toast(`Playback speed: ${next} tps`);
        } else if (act === 'step-100') {
          stepBy(100);
        } else if (act === 'env-cycle') {
          const idx = envOrder.indexOf(state.renderer?.envMode || 'dark');
          setEnvMode(envOrder[(idx + 1) % envOrder.length]);
        } else if (act === 'light-overlay') await toggleLightOverlayUI();
        else if (act === 'subtick-overlay') toggleSubtickOverlayUI();
        else if (act === 'signal-labels') toggleSignalLabelsHud();
        else if (act === 'waveform') toggleWaveformUI();
        else if (act === 'bench') openBenchModal();
        else if (act === 'theme') toggleUiTheme();
        else if (act === 'shortcuts') openShortcutsModal();
      });
    }
  }

  // Wire all modals cleanly
  for (const id of ['templateGalleryModal', 'benchModal', 'quickDropModal', 'shortcutsModal', 'finderModal', 'projectsModal', 'cmdPaletteModal', 'blockSwapModal']) {
    wireModalBackdropClose($(id));
  }
  wireCommandPaletteUi();
  wireBreakpointsUi();
  wireFinderUi();
  wireProjectsUi();
  wireSimProfilerUi();
  wireSsCalcUi();
  if ($('btnCloseTplGallery')) $('btnCloseTplGallery').onclick = () => $('templateGalleryModal').close();
  if ($('tplGallerySearch')) {
    let tgTimer = 0;
    $('tplGallerySearch').oninput = (e) => {
      state.tplGalleryQuery = e.target.value || '';
      clearTimeout(tgTimer);
      tgTimer = setTimeout(renderTemplateGallery, 50);
    };
  }
  if ($('tplGalleryCats')) {
    for (const btn of $('tplGalleryCats').querySelectorAll('button')) {
      btn.onclick = () => {
        state.tplGalleryCat = btn.dataset.cat;
        state.tplGalleryFocusIdx = 0;
        for (const b of $('tplGalleryCats').querySelectorAll('button')) {
          b.setAttribute('aria-selected', String(b === btn));
        }
        renderTemplateGallery();
      };
    }
  }
  if ($('tplGalleryTags')) {
    for (const btn of $('tplGalleryTags').querySelectorAll('button')) {
      btn.onclick = () => {
        state.tplGalleryTag = btn.dataset.tag || 'all';
        state.tplGalleryFocusIdx = 0;
        for (const b of $('tplGalleryTags').querySelectorAll('button')) {
          b.setAttribute('aria-pressed', String(b === btn));
        }
        renderTemplateGallery();
      };
    }
  }
  if ($('templateGalleryModal')) {
    $('templateGalleryModal').addEventListener('keydown', (e) => {
      if (!['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Enter'].includes(e.key)) return;
      const grid = $('tplGalleryGrid');
      if (!grid) return;
      const cards = Array.from(grid.querySelectorAll('.tpl-card'));
      if (!cards.length) return;
      const inSearch = document.activeElement === $('tplGallerySearch');
      if (inSearch && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) return;
      if (e.key === 'Enter') {
        if (document.activeElement?.classList?.contains('tpl-fav-btn')) return;
        const idx = state.tplGalleryFocusIdx >= 0 ? state.tplGalleryFocusIdx : 0;
        const target = cards[idx];
        if (target?.dataset?.tplName) {
          e.preventDefault();
          guard(() => loadTemplateFromGalleryCard(target.dataset.tplName))();
        }
        return;
      }
      e.preventDefault();
      let cols = 1;
      if (cards.length > 1) {
        const top0 = cards[0].offsetTop;
        let c = 1;
        while (c < cards.length && Math.abs(cards[c].offsetTop - top0) < 4) c++;
        cols = Math.max(1, c);
      }
      let nextIdx = state.tplGalleryFocusIdx < 0 ? 0 : state.tplGalleryFocusIdx;
      if (e.key === 'ArrowRight') nextIdx += 1;
      else if (e.key === 'ArrowLeft') nextIdx -= 1;
      else if (e.key === 'ArrowDown') nextIdx += inSearch && state.tplGalleryFocusIdx < 0 ? 0 : cols;
      else if (e.key === 'ArrowUp') nextIdx -= cols;
      applyTemplateGalleryFocus(nextIdx);
    });
  }

  if ($('btnCloseBenchModal')) $('btnCloseBenchModal').onclick = () => $('benchModal').close();
  if ($('btnRunBenchSuite')) $('btnRunBenchSuite').onclick = guard(() => withBusy('btnRunBenchSuite', 'Benchmarking...', runBrowserBenchSuite));
  if ($('btnCopyBenchMd')) {
    $('btnCopyBenchMd').onclick = async () => {
      const rows = state.lastBenchRows;
      if (!rows?.length) return;
      const md = [
        '| Benchmark | Throughput | vs Vanilla 20 TPS | Elapsed |',
        '|---|---|---|---|',
        ...rows.map((r) => `| ${r.name} | ${r.rateText} | ${r.vsVanilla} | ${r.elapsedMs.toFixed(2)} ms |`),
      ].join('\n');
      try {
        await navigator.clipboard.writeText(md);
        toast('Copied benchmark Markdown table');
      } catch {
        toast('Clipboard unavailable in this context');
      }
    };
  }

  if ($('btnCloseQuickDrop')) $('btnCloseQuickDrop').onclick = () => { closeMcaRegionPicker(); $('quickDropModal').close(); };
  if ($('btnDropOpenFile')) $('btnDropOpenFile').onclick = () => { $('quickDropModal').close(); $('fileInput').click(); };
  if ($('btnDropMergeFile')) $('btnDropMergeFile').onclick = () => { $('quickDropModal').close(); $('mergeFileInput').click(); };
  if ($('btnDropLoadPack')) $('btnDropLoadPack').onclick = () => { $('quickDropModal').close(); $('packFileInput').click(); };
  if ($('btnDropOpenMca')) $('btnDropOpenMca').onclick = () => openMcaFileChooser();
  if ($('btnMcaCancel')) $('btnMcaCancel').onclick = () => closeMcaRegionPicker();
  if ($('btnMcaImportCrop')) $('btnMcaImportCrop').onclick = guard(() => importMcaCroppedRegion());
  for (const id of ['mcaMinX', 'mcaMaxX', 'mcaMinY', 'mcaMaxY', 'mcaMinZ', 'mcaMaxZ']) {
    if ($(id)) $(id).oninput = () => renderMcaChunkMap();
  }
  if ($('mcaChunkCanvas')) {
    $('mcaChunkCanvas').onclick = (e) => {
      const info = state.mcaPicker?.info;
      if (!info) return;
      const rect = e.currentTarget.getBoundingClientRect();
      const lx = Math.max(0, Math.min(31, Math.floor(((e.clientX - rect.left) / rect.width) * 32)));
      const lz = Math.max(0, Math.min(31, Math.floor(((e.clientY - rect.top) / rect.height) * 32)));
      const cx = info.rx * 32 + lx;
      const cz = info.rz * 32 + lz;
      const cur = readMcaCropInputs();
      writeMcaCropInputs({
        minX: cx * 16,
        maxX: cx * 16 + 15,
        minY: cur.minY,
        maxY: cur.maxY,
        minZ: cz * 16,
        maxZ: cz * 16 + 15,
      });
      renderMcaChunkMap();
    };
  }
  if ($('btnQuickPasteLoad')) $('btnQuickPasteLoad').onclick = guard(() => loadPastedBuildText($('quickPasteInput').value));

  if ($('btnCloseShortcuts')) $('btnCloseShortcuts').onclick = () => $('shortcutsModal').close();

  $('templateSelect').onchange = guard(() => {
    const val = $('templateSelect').value;
    if (!val) return;
    if (val === '__blank__') {
      const floor = [];
      for (let x = 0; x < 7; x++) for (let z = 0; z < 7; z++) floor.push({ pos: [x, 0, z], type: 'smooth_stone' });
      openFresh({ name: 'custom_circuit', blocks: floor, inputs: [], outputs: [] });
      setTool('place');
      toast('Blank 7×7 redstone platform ready. Press 1–9 to build, R to rotate.');
      return;
    }
    openFresh(state.engine.call('get_template', { name: val }), { templateId: val });
  });
  $('versionSelect').onchange = guard(() => {
    state.version = $('versionSelect').value;
    syncVersionUi();
    updateSlimeChunkOracleUI();
    if (state.circuit) openCircuit(state.circuit, { resetCamera: false });
    toast(`Using ${VERSION_LABELS[state.version] || state.version} rules`);
  });
  if ($('btnShareLink')) $('btnShareLink').onclick = guard(copyShareLink);

  $('importMenu').addEventListener('beforetoggle', (e) => {
    if (e.newState !== 'open') return;
    const r = $('btnOpenFile').getBoundingClientRect();
    $('importMenu').style.top = `${r.bottom + 6}px`;
    $('importMenu').style.left = `${Math.max(8, Math.min(r.left, window.innerWidth - 236))}px`;
  });
  for (const btn of $('importMenu').querySelectorAll('button')) {
    btn.onclick = () => {
      $('importMenu').hidePopover();
      if (btn.dataset.import === 'open') $('fileInput').click();
      else if (btn.dataset.import === 'merge') $('mergeFileInput').click();
      else if (btn.dataset.import === 'compare') $('compareFileInput')?.click();
      else if (btn.dataset.import === 'pack') $('packFileInput').click();
      else if (btn.dataset.import === 'paste') openQuickDropModal();
    };
  }
  $('fileInput').onchange = guard(async (e) => {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (file) await importSchematicFile(file, { merge: false });
  });
  $('mergeFileInput').onchange = guard(async (e) => {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (file) await importSchematicFile(file, { merge: true });
  });
  if ($('compareFileInput')) {
    $('compareFileInput').onchange = guard(async (e) => {
      const file = e.target.files?.[0];
      e.target.value = '';
      if (file) await compareSchematicFile(file);
    });
  }
  $('packFileInput').onchange = guard(async (e) => {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (file) await importPackFile(file);
  });
  $('exportMenu').addEventListener('beforetoggle', (e) => {
    if (e.newState !== 'open') return;
    syncWeOffsetInputs();
    const r = $('btnExport').getBoundingClientRect();
    $('exportMenu').style.top = `${r.bottom + 6}px`;
    $('exportMenu').style.left = `${Math.max(8, Math.min(r.left, window.innerWidth - 236))}px`;
  });
  for (const btn of $('exportMenu').querySelectorAll('button')) {
    btn.onclick = guard(async () => {
      $('exportMenu').hidePopover();
      if (btn.dataset.action === 'replace-block') {
        openBlockSwapModal({ regionOnly: false });
        return;
      }
      if (btn.dataset.export) await exportCurrentCircuit(btn.dataset.export);
    });
  }
  for (const id of ['weOffsetX', 'weOffsetY', 'weOffsetZ']) {
    if ($(id)) $(id).onchange = applyWeOffsetInputs;
  }
}

function wireViewport() {
  renderHotbar();

  // Quick-Drop + Instant Sim/Test HUD actions
  $('btnQuickDrop').onclick = () => openQuickDropModal();
  $('btnQuickSim').onclick = guard(togglePlayback);
  $('btnQuickTest').onclick = guard(async () => {
    setPanelVisible(true);
    selectTab($('tabbtn-trials'));
    await runParallelTrialsUI();
  });
  $('btnQuickCode').onclick = guard(() => {
    setPanelVisible(true);
    selectTab($('tabbtn-code'));
  });
  if ($('btnQuickDiff')) {
    $('btnQuickDiff').onclick = guard(async () => {
      setPanelVisible(true);
      selectTab($('tabbtn-ai'));
      await runVersionDiff();
    });
  }
  if ($('btnHudSignalLabels')) {
    $('btnHudSignalLabels').onclick = () => toggleSignalLabelsHud();
  }

  // 1,090-Block Searchable Creative Browser
  $('blockMenu').addEventListener('beforetoggle', (e) => {
    if (e.newState !== 'open') return;
    const r = $('btnMoreBlocks').getBoundingClientRect();
    const w = Math.min(512, window.innerWidth - 24);
    $('blockMenu').style.bottom = `${window.innerHeight - r.top + 8}px`;
    $('blockMenu').style.left = `${Math.max(12, Math.min(r.right - w, window.innerWidth - w - 12))}px`;
    renderBlockBrowser(true);
    if (!window.matchMedia('(pointer: coarse)').matches) {
      setTimeout(() => $('blockSearchInput')?.focus(), 20);
    }
  });
  let searchTimer = 0;
  $('blockSearchInput').oninput = (e) => {
    state.browserQuery = e.target.value || '';
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => renderBlockBrowser(true), 70);
  };
  for (const btn of $('blockCatTabs').querySelectorAll('button')) {
    btn.onclick = () => {
      state.browserCat = btn.dataset.cat;
      for (const b of $('blockCatTabs').querySelectorAll('button')) {
        b.setAttribute('aria-selected', String(b === btn));
      }
      renderBlockBrowser(true);
    };
  }
  $('blockBrowserGrid').addEventListener('scroll', (e) => {
    const g = e.currentTarget;
    if (g.scrollTop + g.clientHeight >= g.scrollHeight - 90) appendBrowserPage();
  });
  $('btnLoadPackFromBrowser').onclick = () => {
    $('blockMenu').hidePopover();
    $('packFileInput').click();
  };

  $('btnRotateBlock').onclick = () => rotatePlaceFacing();
  if ($('btnUndoBuild')) $('btnUndoBuild').onclick = guard(undoBuildEdit);
  if ($('btnRedoBuild')) $('btnRedoBuild').onclick = guard(redoBuildEdit);
  if ($('btnHistoryUndo')) $('btnHistoryUndo').onclick = guard(undoBuildEdit);
  if ($('btnHistoryRedo')) $('btnHistoryRedo').onclick = guard(redoBuildEdit);
  const histPop = $('historyPopover');
  if (histPop) {
    histPop.addEventListener('beforetoggle', (e) => {
      if (e.newState !== 'open') return;
      renderHistoryPopover();
      const pill = $('historyPill');
      if (pill) {
        const r = pill.getBoundingClientRect();
        histPop.style.top = `${r.bottom + 6}px`;
        histPop.style.left = `${Math.max(8, Math.min(r.right - 252, window.innerWidth - 260))}px`;
      }
    });
  }
  wireSliceHudUi();
  if ($('btnDiffHudClear')) $('btnDiffHudClear').onclick = () => clearSchematicDiff();
  for (const id of ['diffHudAdded', 'diffHudRemoved', 'diffHudModified']) {
    const btn = $(id);
    if (btn) btn.onclick = () => toggleDiffFilter(btn.dataset.diffFilter);
  }
  if ($('btnHeatmapBadges')) $('btnHeatmapBadges').onclick = () => toggleHeatmapBadges();
  if ($('btnHeatmapHotspot')) $('btnHeatmapHotspot').onclick = () => jumpToHeatmapHotspot();
  if ($('btnHeatmapOff')) $('btnHeatmapOff').onclick = () => setHeatmapMode('off');
  if ($('btnRegCopy')) $('btnRegCopy').onclick = guard(regionCopy);
  if ($('btnRegPaste')) $('btnRegPaste').onclick = guard(regionPaste);
  if ($('btnRegRotY')) $('btnRegRotY').onclick = guard(regionRotateY);
  if ($('btnRegMirrorX')) $('btnRegMirrorX').onclick = guard(() => regionMirror('x'));
  if ($('btnRegMirrorZ')) $('btnRegMirrorZ').onclick = guard(() => regionMirror('z'));
  if ($('btnRegFill')) $('btnRegFill').onclick = guard(regionFill);
  if ($('btnRegReplace')) $('btnRegReplace').onclick = () => openBlockSwapModal({ regionOnly: null });
  if ($('btnRegClear')) $('btnRegClear').onclick = guard(regionClear);
  if ($('btnRegCrop')) $('btnRegCrop').onclick = guard(regionCrop);
  if ($('btnRegExport')) {
    $('btnRegExport').onclick = guard(async () => {
      const fmt = $('regExportFmt')?.value || 'litematic';
      await exportRegionSchematic(fmt, { download: true });
    });
  }
  if ($('btnRegClose')) $('btnRegClose').onclick = () => clearRegionSelection();
  if ($('btnCloseBlockSwap')) $('btnCloseBlockSwap').onclick = () => $('blockSwapModal')?.close();
  if ($('btnBlockSwapCancel')) $('btnBlockSwapCancel').onclick = () => $('blockSwapModal')?.close();
  if ($('btnBlockSwapApply')) {
    $('btnBlockSwapApply').onclick = guard(() => {
      const dlg = $('blockSwapModal');
      const fromId = $('blockSwapFrom')?.value || '';
      const toId = $('blockSwapTo')?.value || '';
      const preserveProps = !!$('blockSwapPreserveProps')?.checked;
      const regionOnly = dlg?.dataset.regionOnly === '1';
      const res = replaceBlocksInCircuit(fromId, toId, { regionOnly, preserveProps });
      if (res.replaced > 0 && dlg?.open) dlg.close();
    });
  }
  if ($('regionActions')) {
    for (const btn of $('regionActions').querySelectorAll('[data-nudge]')) {
      const [dx, dy, dz] = btn.dataset.nudge.split(',').map(Number);
      btn.onclick = guard(() => regionNudge(dx, dy, dz));
    }
  }
  if ($('btnSelPillFlip')) {
    $('btnSelPillFlip').onclick = guard(() => {
      if (!state.selectedPos) return;
      const blk = state.blockByPos.get(posStr(state.selectedPos));
      if (!blk) return;
      const t = String(blk.type || '').toLowerCase();
      if (t === 'lever' || t === 'button' || t.endsWith('_button')) {
        toggleInteractiveBlock(blk);
      } else if (t === 'trapdoor' || t.endsWith('_trapdoor') || t === 'iron_door' || t === 'oak_door' || t.endsWith('_door') || t === 'oak_fence_gate' || t.endsWith('_fence_gate')) {
        toggleOpenableBlock(blk);
      } else if (t === 'daylight_detector') {
        const nextInv = !isDaylightInverted(blk);
        applyBatchBlockChanges([{ pos: blk.pos, prev: structuredClone(blk), next: { ...structuredClone(blk), ...daylightPatch(blk, nextInv) } }], 'Toggle daylight detector');
        toast(`Daylight Detector: ${nextInv ? 'Night' : 'Day'}`);
      } else {
        const nextLit = !(blk.lit === true || blk.props?.lit === 'true');
        const nextBlk = { ...structuredClone(blk), lit: nextLit, props: { ...(blk.props || {}), lit: nextLit ? 'true' : 'false' } };
        applyBatchBlockChanges([{ pos: blk.pos, prev: structuredClone(blk), next: nextBlk }], 'Toggle lit');
        toast(`${getBlockLabel(blk.type)}: ${nextLit ? 'LIT' : 'OFF'}`);
      }
      updateSelectionPill(state.selectedPos);
    });
  }
  if ($('btnSelPillDelay')) {
    $('btnSelPillDelay').onclick = guard(() => {
      if (!state.selectedPos) return;
      const blk = state.blockByPos.get(posStr(state.selectedPos));
      if (!blk || blk.type !== 'repeater') return;
      const nextDelay = ((blk.delay || 1) % 4) + 1;
      applyBatchBlockChanges([{ pos: blk.pos, prev: structuredClone(blk), next: { ...structuredClone(blk), delay: nextDelay } }], `Repeater ${nextDelay}t`);
      toast(`Repeater delay: ${nextDelay}t`);
      updateSelectionPill(state.selectedPos);
    });
  }
  if ($('btnSelPillMode')) {
    $('btnSelPillMode').onclick = guard(() => {
      if (!state.selectedPos) return;
      const blk = state.blockByPos.get(posStr(state.selectedPos));
      if (!blk || blk.type !== 'comparator') return;
      const nextMode = blk.mode === 'subtract' ? 'compare' : 'subtract';
      applyBatchBlockChanges([{ pos: blk.pos, prev: structuredClone(blk), next: { ...structuredClone(blk), mode: nextMode } }], `Comparator ${nextMode}`);
      toast(`Comparator: ${nextMode === 'subtract' ? 'Subtract' : 'Compare'}`);
      updateSelectionPill(state.selectedPos);
    });
  }
  if ($('btnSelPillRot')) {
    $('btnSelPillRot').onclick = guard(() => {
      if (!state.selectedPos) return;
      const blk = state.blockByPos.get(posStr(state.selectedPos));
      if (!blk) return;
      const nextBlk = transformBlockOrientation(blk, 'rotY');
      applyBatchBlockChanges([{ pos: blk.pos, prev: structuredClone(blk), next: nextBlk }], `Rotate ${getBlockLabel(blk.type)} 90 CW`);
      toast(`Rotated ${getBlockLabel(blk.type)} 90 deg CW`);
      updateSelectionPill(state.selectedPos);
    });
  }
  if ($('btnSelPillInspect')) {
    $('btnSelPillInspect').onclick = () => {
      setPanelVisible(true);
      selectTab($('tabbtn-inspector'));
      if (state.selectedPos) updateInspector(state.selectedPos, true);
    };
  }
  if ($('btnSelPillTrace')) {
    $('btnSelPillTrace').onclick = guard(() => {
      if (state.selectedPos) traceCausalAt(state.selectedPos);
    });
  }
  if ($('btnSelPillPick')) {
    $('btnSelPillPick').onclick = () => {
      if (!state.selectedPos) return;
      const blk = state.blockByPos.get(posStr(state.selectedPos));
      if (blk) onPickBlock3D(blk);
    };
  }
  if ($('btnSelPillClose')) $('btnSelPillClose').onclick = () => hideSelectionPill();
  buildCompass();

  // Files (builds OR Minecraft resource packs .zip/.jar) can be quick-dropped anywhere in the window
  const overlay = $('dropOverlay');
  const hasFiles = (e) => !!e.dataTransfer?.types.includes('Files');
  window.addEventListener('dragover', (e) => {
    if (!hasFiles(e)) return;
    e.preventDefault();
    $('dropTitle').textContent = e.shiftKey ? 'Drop to merge into current world' : 'Drop build to open & test';
    overlay.classList.add('visible');
  });
  window.addEventListener('dragleave', (e) => { if (!e.relatedTarget) overlay.classList.remove('visible'); });
  const importDropped = guard(importSchematicFile);
  window.addEventListener('drop', (e) => {
    overlay.classList.remove('visible');
    if (!hasFiles(e)) return;
    e.preventDefault();
    const files = Array.from(e.dataTransfer.files || []);
    if (!files.length) return;
    if (files.length === 1) {
      importDropped(files[0], { merge: e.shiftKey });
    } else {
      // Multi-file drop: open first build, merge additional builds (and load any .zip/.jar pack!)
      (async () => {
        let openedFirst = false;
        for (const f of files) {
          const isPack = /\.(zip|jar)$/i.test(f.name);
          await importDropped(f, { merge: !isPack && (e.shiftKey || openedFirst) });
          if (!isPack) openedFirst = true;
        }
      })();
    }
  });
}

function wireTimeline() {
  $('btnReset').onclick = guard(() => { stopPlayback(); seekTimeline(0); });
  $('btnStepBack').onclick = guard(() => stepBy(-1));
  $('btnStepFwd').onclick = guard(() => stepBy(1));
  if ($('btnStepSubtick')) $('btnStepSubtick').onclick = guard(stepSubtick);
  $('btnStep10').onclick = guard(() => stepBy(10));
  if ($('btnStep100')) $('btnStep100').onclick = guard(() => stepBy(100));
  if ($('playSpeed')) {
    $('playSpeed').onchange = () => {
      if ($('mobileSpeedLabel')) $('mobileSpeedLabel').textContent = `${$('playSpeed').value} tps`;
    };
  }
  $('btnPlay').onclick = guard(togglePlayback);
  let scrubRaf = 0;
  let pendingScrubGt = null;
  const runScrub = guard(() => {
    scrubRaf = 0;
    const gt = pendingScrubGt;
    pendingScrubGt = null;
    if (gt !== null && gt !== state.tlState?.gt) seekTimeline(gt);
  });
  $('tlScrubber').oninput = (e) => {
    stopPlayback();
    pendingScrubGt = Number(e.target.value);
    if (!scrubRaf) scrubRaf = requestAnimationFrame(runScrub);
  };
  $('branchSelect').onchange = guard((e) => {
    stopPlayback();
    state.tlState = state.engine.call('timeline_switch_branch', {
      timeline_id: state.timelineId,
      branch_id: Number(e.target.value),
    });
    rebuildBlockIndex(state.tlState?.blocks);
    ruler.reset();
    waveform.reset(false);
    renderTimelineState(false);
  });
  if ($('btnForkBranch')) $('btnForkBranch').onclick = guard(forkTimelineAtCurrentGt);
  if ($('btnPinTickDiff')) {
    $('btnPinTickDiff').onclick = guard(() => {
      if (state.tickDiffPin) clearTickDiff();
      else pinTickDiff();
    });
  }
  $('btnClearCausal').onclick = guard(() => {
    showCausalEdges([]);
    clearRedstoneNet(true);
  });
  const bmPop = $('bookmarkPopover');
  if (bmPop) {
    bmPop.addEventListener('beforetoggle', (e) => {
      if (e.newState !== 'open') return;
      renderBookmarksUi();
      const btn = $('btnBookmarks');
      if (btn) {
        const r = btn.getBoundingClientRect();
        bmPop.style.bottom = `${Math.max(8, window.innerHeight - r.top + 6)}px`;
        bmPop.style.top = 'auto';
        bmPop.style.left = `${Math.max(8, Math.min(r.right - 290, window.innerWidth - 308))}px`;
      }
    });
  }
  if ($('btnBmPin')) {
    $('btnBmPin').onclick = guard(() => {
      const inp = $('bmLabelInput');
      const txt = inp ? inp.value.trim() : '';
      pinOrToggleBookmark(txt || null, { toggleIfSame: !txt });
      if (inp) inp.value = '';
    });
  }
  if ($('bmLabelInput')) {
    $('bmLabelInput').onkeydown = (e) => {
      if (e.key === 'Enter') {
        e.preventDefault();
        $('btnBmPin')?.click();
      }
    };
  }
  if ($('btnBmPrev')) $('btnBmPrev').onclick = guard(() => jumpBookmark(-1));
  if ($('btnBmNext')) $('btnBmNext').onclick = guard(() => jumpBookmark(1));
  if ($('subtickPhaseGroup')) {
    for (const btn of $('subtickPhaseGroup').querySelectorAll('[data-ev-phase]')) {
      btn.onclick = () => {
        const ph = Number(btn.dataset.evPhase);
        if (!Number.isFinite(ph) || ph < 0 || ph > 5) return;
        state.subtickFilter.phases[ph] = !state.subtickFilter.phases[ph];
        btn.setAttribute('aria-pressed', String(state.subtickFilter.phases[ph]));
        state.subtickFilter.matchIdx = -1;
        renderSubtickEvents();
      };
    }
  }
  if ($('subtickFilterInput')) {
    $('subtickFilterInput').oninput = (e) => {
      state.subtickFilter.query = e.target.value;
      state.subtickFilter.matchIdx = -1;
      renderSubtickEvents();
    };
    $('subtickFilterInput').onkeydown = (e) => {
      if (e.key === 'Enter') {
        e.preventDefault();
        stepSubtickFilterMatch(e.shiftKey ? -1 : 1);
      }
    };
  }
  if ($('btnSubtickPrev')) $('btnSubtickPrev').onclick = guard(() => stepSubtickFilterMatch(-1));
  if ($('btnSubtickNext')) $('btnSubtickNext').onclick = guard(() => stepSubtickFilterMatch(1));
  if ($('btnSubtickCsv')) $('btnSubtickCsv').onclick = () => exportSubtickEvents('csv');
  if ($('btnSubtickJson')) $('btnSubtickJson').onclick = () => exportSubtickEvents('json');
  $('subtickStrip').addEventListener('wheel', (e) => {
    if (!e.deltaY || e.shiftKey) return;
    e.preventDefault();
    $('subtickStrip').scrollLeft += e.deltaY;
  }, { passive: false });
  ruler.wire();
  waveform.wire();
}

function wireInspector() {
  const tabs = [...document.querySelectorAll('.tab-btn')];
  tabs.forEach((btn, i) => {
    btn.onclick = () => selectTab(btn);
    btn.onkeydown = (e) => {
      const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
      if (!step) return;
      const next = tabs[(i + step + tabs.length) % tabs.length];
      selectTab(next);
      next.focus();
    };
  });

  if ($('btnPinWave')) {
    $('btnPinWave').onclick = () => waveform.togglePin(state.selectedPos);
  }
  if ($('btnTraceNet')) {
    $('btnTraceNet').onclick = guard(() => {
      if (state.redstoneNetActive && !state.selectedPos) clearRedstoneNet();
      else traceRedstoneNet(state.selectedPos);
    });
  }
  $('btnTraceSelected').onclick = guard(() => {
    if (!state.selectedPos) return toast('Select a block first.');
    traceCausalAt(state.selectedPos);
  });
  $('btnInsertItem').onclick = guard(() => {
    if (!state.selectedPos) return toast('Select a container first.');
    const item = String($('insertItemType').value || 'diamond').trim().toLowerCase().replace(/^minecraft:/, '') || 'diamond';
    const count = Math.max(1, Math.min(64, Number($('insertItemCount').value || 1) | 0));
    applyTimelineAction({ type: 'insert_item', pos: state.selectedPos, item, count });
    toast(`Inserted ${count} ${item} at ${fmtPos(state.selectedPos)}`);
  });
  if ($('btnInvAutoFill')) {
    $('btnInvAutoFill').onclick = guard(() => {
      autoFillSelectedContainerForSS(Number($('invAutoFillSs')?.value ?? 8));
    });
  }
  const WOOL_COLORS = DYE_ORDER;
  const AGEABLE_MOBS = new Set([
    'sheep', 'chicken', 'zombie', 'zombie_villager', 'cow', 'pig', 'villager', 'bee',
    'cat', 'wolf', 'fox', 'turtle', 'axolotl', 'strider', 'mooshroom', 'hoglin',
    'piglin', 'zombified_piglin', 'drowned', 'husk', 'armadillo', 'rabbit',
    'horse', 'donkey', 'mule', 'camel', 'goat', 'ocelot', 'llama', 'trader_llama', 'sniffer',
  ]);
  const COLOR_MOBS = {
    sheep: { label: 'Wool Color', opts: WOOL_COLORS },
    shulker: { label: 'Shell Color', opts: ['default', ...WOOL_COLORS] },
    wolf: { label: 'Wolf Coat', opts: ['pale', 'woods', 'ashen', 'black', 'chestnut', 'rusty', 'snowy', 'spotted', 'striped'] },
    frog: { label: 'Frog Variant', opts: ['temperate', 'warm', 'cold'] },
    fox: { label: 'Fox Variant', opts: ['red', 'snow'] },
    axolotl: { label: 'Axolotl Variant', opts: ['lucy', 'wild', 'gold', 'cyan', 'blue'] },
    parrot: { label: 'Parrot Variant', opts: ['red_blue', 'blue', 'green', 'yellow_blue', 'gray'] },
    rabbit: { label: 'Rabbit Coat', opts: ['brown', 'white', 'black', 'white_splotched', 'gold', 'salt', 'evil'] },
    horse: { label: 'Horse Coat', opts: HORSE_COATS },
    llama: { label: 'Llama Coat', opts: LLAMA_COATS },
    trader_llama: { label: 'Llama Coat', opts: LLAMA_COATS },
    cat: { label: 'Cat Variant', opts: ['tabby', 'black', 'red', 'siamese', 'british_shorthair', 'calico', 'persian', 'ragdoll', 'white', 'jellie', 'all_black'] },
  };
  const syncSpawnMetaUi = () => {
    const rawVal = $('dropItemType')?.value || '';
    const details = $('spawnMetaDetails');
    if (!details) return;
    if (!rawVal.startsWith('entity:')) {
      details.hidden = true;
      return;
    }
    const et = rawVal.slice('entity:'.length);
    const hasSlime = et === 'slime' || et === 'magma_cube';
    const hasProf = et === 'villager' || et === 'zombie_villager';
    const colorCfg = COLOR_MOBS[et] || null;
    const hasPotion = et === 'splash_potion' || et === 'lingering_potion' || et === 'arrow';
    const hasCharged = et === 'creeper';
    const hasBaby = AGEABLE_MOBS.has(et);
    const hasAny = hasSlime || hasProf || !!colorCfg || hasPotion || hasCharged || hasBaby;
    details.hidden = !hasAny;
    if ($('metaSlimeSizeWrap')) $('metaSlimeSizeWrap').hidden = !hasSlime;
    if ($('metaProfessionWrap')) $('metaProfessionWrap').hidden = !hasProf;
    if ($('metaColorWrap')) {
      $('metaColorWrap').hidden = !colorCfg;
      if (colorCfg) {
        if ($('metaColorLabel')) $('metaColorLabel').textContent = colorCfg.label;
        const sel = $('spawnMetaColor');
        if (sel && sel.dataset.forMob !== et) {
          sel.dataset.forMob = et;
          sel.replaceChildren(...colorCfg.opts.map((o) => h('option', { value: o }, o.replace(/_/g, ' '))));
        }
      }
    }
    if ($('metaMarkingsWrap')) $('metaMarkingsWrap').hidden = et !== 'horse';
    if ($('metaPotionWrap')) $('metaPotionWrap').hidden = !hasPotion;
    if ($('metaChargedWrap')) $('metaChargedWrap').hidden = !hasCharged;
    if ($('metaBabyWrap')) $('metaBabyWrap').hidden = !hasBaby;
    if ($('metaChecksWrap')) $('metaChecksWrap').hidden = !(hasCharged || hasBaby);
    if ($('spawnMetaTag')) $('spawnMetaTag').textContent = hasAny ? et.replace(/_/g, ' ') : '';
  };
  if ($('dropItemType')) {
    $('dropItemType').onchange = syncSpawnMetaUi;
    syncSpawnMetaUi();
  }
  $('btnDropItem').onclick = guard(() => {
    const rawVal = $('dropItemType').value;
    const blocks = getBlocksArray();
    if (rawVal.startsWith('entity:')) {
      const et = rawVal.slice('entity:'.length);
      const isCart = et.includes('minecart');
      const rails = blocks.filter((b) => b.type === 'rail');
      const targetPos = state.selectedPos || (isCart && rails[0]?.pos) || blocks[0]?.pos || [1, 1, 1];
      let spawnPos = isCart && rails.some((r) => samePos(r.pos, targetPos))
        ? [targetPos[0] + 0.5, targetPos[1] + 0.0625, targetPos[2] + 0.5]
        : [targetPos[0] + 0.5, targetPos[1] + 1.05, targetPos[2] + 0.5];
      let vel = [0, 0, 0];
      const look = state.renderer?.getHorizontalLookFacing() || 'east';
      const fwdDir = { east: [1, 0, 0], west: [-1, 0, 0], south: [0, 0, 1], north: [0, 0, -1] }[look] || [1, 0, 0];
      if (et === 'wind_charge' || et === 'wither_skull' || et === 'large_fireball' || et === 'shulker_bullet') {
        vel = [fwdDir[0] * 0.8, 0, fwdDir[2] * 0.8];
        spawnPos = [targetPos[0] + 0.5, targetPos[1] + 1.4, targetPos[2] + 0.5];
      } else if (et === 'arrow' || et === 'trident') {
        vel = [fwdDir[0] * 1.1, 0.08, fwdDir[2] * 1.1];
        spawnPos = [targetPos[0] + 0.5, targetPos[1] + 1.45, targetPos[2] + 0.5];
      } else if (et === 'splash_potion' || et === 'lingering_potion' || et === 'experience_bottle' || et === 'fishing_bobber') {
        vel = [fwdDir[0] * 0.45, 0.22, fwdDir[2] * 0.45];
        spawnPos = [targetPos[0] + 0.5, targetPos[1] + 1.4, targetPos[2] + 0.5];
      } else if (et === 'firework_rocket') {
        vel = [0, 0.45, 0];
        spawnPos = [targetPos[0] + 0.5, targetPos[1] + 1.1, targetPos[2] + 0.5];
      } else if (et === 'ender_pearl') {
        spawnPos = [targetPos[0] + 0.5, targetPos[1] + 0.85, targetPos[2] + 0.5];
        vel = [0, 0.04, 0];
      }
      const entObj = { type: et, pos: spawnPos, vel };
      if (et === 'chest_minecart' || et === 'chest_boat') {
        entObj.items = [{ item: 'iron_ingot', count: 8 }];
      } else if (et === 'item_frame' || et === 'glow_item_frame') {
        entObj.facing = look;
        entObj.has_item = true;
        entObj.rotation = 0;
      }
      // Attach context-sensitive Spawn Meta fields
      if ((et === 'slime' || et === 'magma_cube') && $('spawnMetaSlimeSize')) {
        entObj.slime_size = Number($('spawnMetaSlimeSize').value || 4) | 0;
        entObj.size = entObj.slime_size;
      }
      if ((et === 'villager' || et === 'zombie_villager') && $('spawnMetaProfession')) {
        const prof = $('spawnMetaProfession').value;
        if (prof && prof !== 'none') {
          entObj.profession = prof;
          entObj.villager_profession = prof;
        }
      }
      if (COLOR_MOBS[et] && $('spawnMetaColor')) {
        const cv = $('spawnMetaColor').value;
        if (cv && cv !== 'none' && cv !== 'default') {
          if (et === 'sheep' || et === 'shulker') {
            entObj.color = cv;
            if (et === 'sheep') entObj.sheep_color = DYE_ORDER.indexOf(cv);
          } else if (et === 'horse') {
            entObj.horse_variant = HORSE_COATS.indexOf(cv) | (HORSE_MARKINGS.indexOf($('spawnMetaMarkings')?.value || 'none') << 8);
          } else if (isLlama(et)) {
            entObj.llama_variant = LLAMA_COATS.indexOf(cv);
          } else if (et === 'frog') {
            entObj.variant = cv;
            entObj.frog_variant = FROG_VARIANTS.indexOf(cv);
          }
          else if (et === 'axolotl') {
            const axIdx = ['lucy', 'wild', 'gold', 'cyan', 'blue'].indexOf(cv);
            entObj.variant = cv;
            if (axIdx >= 0) entObj.axolotl_variant = axIdx;
          } else if (et === 'parrot') {
            const pIdx = ['red_blue', 'blue', 'green', 'yellow_blue', 'gray'].indexOf(cv);
            entObj.variant = cv;
            if (pIdx >= 0) entObj.parrot_variant = pIdx;
          } else if (et === 'rabbit') {
            const rMap = { brown: 0, white: 1, black: 2, white_splotched: 3, gold: 4, salt: 5, evil: 99 };
            entObj.variant = cv;
            if (cv in rMap) entObj.rabbit_variant = rMap[cv];
          } else {
            entObj.variant = cv;
          }
        }
      }
      if ((et === 'splash_potion' || et === 'lingering_potion' || et === 'arrow') && $('spawnMetaPotion')) {
        const pv = $('spawnMetaPotion').value;
        if (pv) {
          entObj.potion = pv;
          entObj.effect = pv;
        }
      }
      if (et === 'creeper' && $('spawnMetaCharged')?.checked) {
        entObj.charged = true;
        entObj.powered = true;
      }
      if (AGEABLE_MOBS.has(et) && $('spawnMetaBaby')?.checked) {
        entObj.baby = true;
      }
      try {
        applyTimelineAction({ type: 'spawn_entity', entity: entObj });
      } catch (err) {
        if (!/unknown entity type/i.test(String(err?.message))) throw err;
        return toast(`Spawning a ${et.replace(/_/g, ' ')} needs a newer engine build.`, 3200);
      }
      toast(`Spawned ${et.replace(/_/g, ' ')} at ${fmtPos(targetPos)}`);
      return;
    }
    const hoppers = blocks.filter((b) => b.type === 'hopper');
    hoppers.sort((a, b) => b.pos[1] - a.pos[1]);
    const targetPos = state.selectedPos || hoppers[0]?.pos || [1, 3, 0];
    const item = rawVal;
    const count = Number($('dropItemCount').value || 1);
    applyTimelineAction({
      type: 'spawn_item',
      pos: [targetPos[0] + 0.5, targetPos[1] + 1.25, targetPos[2] + 0.5],
      item,
      count,
    });
    toast(`Dropped ${count} ${item} above ${fmtPos(targetPos)}`);
  });

  // Build-to-Code controls
  const codeLangBtns = $('codeLangGroup').querySelectorAll('button');
  for (const btn of codeLangBtns) {
    btn.onclick = () => {
      state.codeLang = btn.dataset.lang;
      setPressed(codeLangBtns, (b) => b === btn);
      renderCodeView();
    };
  }
  $('btnCopyCode').onclick = async () => {
    const src = state.decompileReport?.code?.[state.codeLang] || '';
    if (!src) return;
    try {
      await navigator.clipboard.writeText(src);
      toast(`Copied ${state.codeLang} code to clipboard`);
    } catch {
      toast('Clipboard unavailable — select and copy directly from the code box.');
    }
  };
  $('btnDownloadCode').onclick = () => {
    const src = state.decompileReport?.code?.[state.codeLang] || '';
    if (!src) return;
    const ext = CODE_EXTENSIONS[state.codeLang] || 'txt';
    const filename = `${fileBase(state.circuit?.name)}.${ext}`;
    downloadBlob(new Blob([src], { type: 'text/plain;charset=utf-8' }), filename);
    toast(`Saved ${filename}`);
  };

  // JIT
  $('btnJitCompile').onclick = guard(() => withBusy('btnJitCompile', 'Compiling', compileAndBenchJit));
  for (const [id, ticks] of Object.entries(JIT_STEP_BUTTONS)) $(id).onclick = guard(() => jitBurstStep(ticks));

  // Trials
  $('btnTrialModeBlocks').onclick = () => setTrialMode('blocks');
  $('btnTrialModeCode').onclick = () => setTrialMode('code');
  $('btnPresetTrials').onclick = guard(generatePresetTrials);
  $('btnAddActionBlock').onclick = guard(() => {
    const port = state.circuit?.inputs?.[0]?.name || 'A';
    state.visualTrials[0].actions.push({ gt: 0, type: 'set_input', port, value: 1 });
    syncTrialJson();
    renderVisualTrialBlocks();
  });
  $('btnAddAssertBlock').onclick = guard(() => {
    const port = state.circuit?.outputs?.[0]?.name || 'Y';
    state.visualTrials[0].assertions.push({ at_gt: 40, type: 'output_equals', port, expected: 1 });
    syncTrialJson();
    renderVisualTrialBlocks();
  });
  if ($('btnPlayTrialLive')) $('btnPlayTrialLive').onclick = guard(playTrialLiveIn3D);
  $('btnRunTrials').onclick = guard(runParallelTrialsUI);
  if ($('btnSeedSweep')) $('btnSeedSweep').onclick = guard(runSeedSweepUI);

  // Verify, world-logic, compactor and headed Minecraft
  $('btnVerifyTT').onclick = guard(() => runFormalCheck('tt'));
  $('btnVerifySat').onclick = guard(() => runFormalCheck('sat'));
  $('btnVerifyHazards').onclick = guard(() => runFormalCheck('hazards'));
  $('btnVerifyTile').onclick = guard(() => runFormalCheck('tile'));
  if ($('btnVerifyDelayMatrix')) {
    $('btnVerifyDelayMatrix').onclick = guard(() => withBusy('btnVerifyDelayMatrix', 'Simulating...', () => runDelayMatrix()));
  }
  if ($('btnDiffVersions')) $('btnDiffVersions').onclick = guard(() => runVersionDiff());
  if ($('diffScopeGroup')) {
    const scopeBtns = $('diffScopeGroup').querySelectorAll('button');
    for (const btn of scopeBtns) {
      btn.onclick = () => {
        state.diffScope = btn.dataset.scope === 'all' ? 'all' : 'core';
        setPressed(scopeBtns, (b) => b === btn);
      };
    }
  }
  $('btnCrossVersion').onclick = guard(() => runFormalCheck('cross'));
  if ($('btnToggleLightOverlayCard')) $('btnToggleLightOverlayCard').onclick = guard(toggleLightOverlayUI);
  if ($('btnAnalyzeWorldLogic')) {
    $('btnAnalyzeWorldLogic').onclick = guard(() => withBusy('btnAnalyzeWorldLogic', 'Analyzing...', () => refreshWorldLogic({ updateOverlay: state.lightOverlayActive, silent: false })));
  }
  if ($('btnSpawnProof')) $('btnSpawnProof').onclick = guard(runSpawnProofUI);
  if ($('worldLogicObjective')) {
    $('worldLogicObjective').onchange = () => syncWorldLogicObjectiveUi();
    syncWorldLogicObjectiveUi();
  }
  if ($('btnOptimizeCannon')) $('btnOptimizeCannon').onclick = guard(runTntCannonOptUI);
  if ($('btnPreviewCannon3d')) $('btnPreviewCannon3d').onclick = guard(toggleCannonPreview3dUI);
  if ($('btnApplyCannon')) $('btnApplyCannon').onclick = guard(applyCannonChangesUI);

  if ($('macePresetGroup')) {
    const presetBtns = $('macePresetGroup').querySelectorAll('button[data-mace-preset]');
    for (const btn of presetBtns) {
      btn.onclick = guard(() => {
        const p = MACE_PRESETS[btn.dataset.macePreset];
        if (!p) return;
        if ($('maceTargetHealth')) $('maceTargetHealth').value = String(p.target_health);
        if ($('maceArmor')) $('maceArmor').value = String(p.armor);
        if ($('maceToughness')) $('maceToughness').value = String(p.toughness);
        if ($('maceProtection')) $('maceProtection').value = String(p.protection);
        if ($('maceMaxHeight')) $('maceMaxHeight').value = String(p.max_height);
        if ($('maceAllowCrit')) $('maceAllowCrit').checked = !!p.allow_crit;
        setPressed(presetBtns, (b) => b === btn);
        runMaceCalcUI();
      });
    }
  }
  for (const id of ['maceTargetHealth', 'maceArmor', 'maceToughness', 'maceProtection', 'maceMaxHeight', 'maceAllowCrit']) {
    const el = $(id);
    if (!el) continue;
    const onChange = () => {
      if ($('macePresetGroup')) setPressed($('macePresetGroup').querySelectorAll('button'), () => false);
      scheduleMaceCalcUI();
    };
    el.addEventListener('input', onChange);
    el.addEventListener('change', onChange);
  }
  if ($('maceCalcCard')) {
    $('maceCalcCard').addEventListener('toggle', () => {
      if ($('maceCalcCard').open && !state.lastMaceReport) {
        runMaceCalcUI();
      }
    });
  }

  wireFishingAndWorkshopUi();

  const getLaunchBasis = () => {
    const blocks = getBlocksArray();
    const targetPos = state.selectedPos || blocks[0]?.pos || [1, 1, 1];
    const look = state.renderer?.getHorizontalLookFacing() || 'east';
    const dir = { east: [1, 0, 0], west: [-1, 0, 0], south: [0, 0, 1], north: [0, 0, -1] }[look] || [1, 0, 0];
    const pos = [targetPos[0] + 0.5, targetPos[1] + 1.5, targetPos[2] + 0.5];
    return { pos, dir, look };
  };
  if ($('btnLaunchTrident')) {
    $('btnLaunchTrident').onclick = guard(() => {
      const { pos, dir, look } = getLaunchBasis();
      callTimelineTriggerRpc('timeline_launch_trident', {
        pos,
        vel: [dir[0] * 1.4, 0.12, dir[2] * 1.4],
        impaling: 5,
        loyalty: 3,
        channeling: true,
        owner_pos: pos,
      }, `Launched Loyalty III Trident facing ${look}`);
    });
  }
  if ($('btnShootCrossbow')) {
    $('btnShootCrossbow').onclick = guard(() => {
      const { pos, dir, look } = getLaunchBasis();
      callTimelineTriggerRpc('timeline_shoot_crossbow', {
        pos,
        vel: [dir[0] * 1.6, 0.08, dir[2] * 1.6],
        piercing: 4,
        spectral: true,
        on_fire: false,
      }, `Shot Spectral Crossbow facing ${look}`);
    });
  }

  for (const id of ['envTimeOfDay', 'envWeather', 'envDimension', 'envBiome', 'envMoonPhase', 'envRandomTickSpeed', 'envMovableBE', 'envSlimeChunk', 'envNetherFortress', 'envOceanMonument', 'envWitchHut', 'envPillagerOutpost']) {
    if ($(id)) $(id).onchange = guard(() => {
      applyWorldEnvironmentChange(id);
      updateSlimeChunkOracleUI();
    });
  }
  const onSeedInputChange = guard((e) => {
    const parsed = setWorldSeedInputs(e.target.value);
    if (state.circuit) {
      state.circuit.environment = getSelectedWorldEnvironment();
      openCircuit(state.circuit, { resetCamera: false, preserveLightOverlay: state.lightOverlayActive, seed: parsed.timelineSeed });
    }
    const desc = parsed.isText ? `"${parsed.rawText}" -> ${parsed.seed64.toString()}` : parsed.seed64.toString();
    toast(parsed.seed64 !== 0n ? `World seed set to ${desc}` : 'World seed set to 0');
  });
  if ($('envWorldSeed')) {
    $('envWorldSeed').onchange = onSeedInputChange;
    $('envWorldSeed').oninput = (e) => {
      const parsed = parseWorldSeedInput(e.target.value);
      state.worldSeed64 = parsed.seed64;
      state.worldSeedRaw = parsed.rawText;
      updateSlimeChunkOracleUI();
    };
  }
  if ($('trialWorldSeed')) $('trialWorldSeed').onchange = onSeedInputChange;
  if ($('btnFindSlimeSeed')) $('btnFindSlimeSeed').onclick = guard(findNextSlimeSeed);
  if ($('chkChunkBorders')) $('chkChunkBorders').onchange = (e) => setChunkBordersVisible(e.target.checked);
  if ($('btnMeasureClear')) $('btnMeasureClear').onclick = () => clearMeasure();
  if ($('btnPillLayerPrev')) $('btnPillLayerPrev').onclick = () => stepLayerGuide(-1);
  if ($('btnPillLayerNext')) $('btnPillLayerNext').onclick = () => stepLayerGuide(1);
  if ($('btnPillLayerExit')) $('btnPillLayerExit').onclick = () => setLayerGuideActive(false);
  if ($('btnDiffSnapshot')) $('btnDiffSnapshot').onclick = guard(snapshotDiffBaseline);
  if ($('btnDiffCompareFile')) $('btnDiffCompareFile').onclick = () => $('compareFileInput')?.click();
  if ($('btnAbSwap')) $('btnAbSwap').onclick = guard(swapAbCompare);
  if ($('btnAbToggle3d')) $('btnAbToggle3d').onclick = guard(toggleAbDiff3d);
  if ($('btnAbExportPatch')) $('btnAbExportPatch').onclick = guard(exportAbDiffPatchMcfunction);
  if ($('btnDiffRecompute')) {
    $('btnDiffRecompute').onclick = guard(() => {
      if (!state.diffBaseline && !state.abCompare.circuitA) return toast('Snapshot Build A first.');
      const baseA = state.abCompare.circuitA || state.diffBaseline;
      const live = getCurrentLiveCircuit();
      const diff = applySchematicDiff(baseA, live, 'A vs B');
      toast(`Diff refreshed: +${diff.added.length} -${diff.removed.length} ~${diff.modified.length}`);
    });
  }
  if ($('btnDiffClear')) $('btnDiffClear').onclick = () => clearSchematicDiff();
  $('btnHillClimb').onclick = guard(runHillClimbUI);
  $('btnToggleBeforeAfter').onclick = guard(() => showBeforeAfter(!state.showingBefore));
  if ($('btnToggleSpawnProofBefore')) {
    $('btnToggleSpawnProofBefore').onclick = guard(() => showBeforeAfter(!state.showingBefore));
  }
  $('btnMcStatus').onclick = guard(checkMcStatus);
  $('btnMcDeploy').onclick = guard(deployToMc);
  $('btnMcVerify').onclick = guard(verifyInHeadedMc);
}

function wireCamera() {
  if ($('camPresetStrip')) {
    for (const btn of $('camPresetStrip').querySelectorAll('[data-campreset]')) {
      btn.onclick = () => setCameraPreset(btn.dataset.campreset);
    }
  }
  if ($('btnSaveViewpoint')) {
    $('btnSaveViewpoint').onclick = () => saveCameraViewpoint();
  }
  if ($('viewpointNameInput')) {
    $('viewpointNameInput').onkeydown = (e) => {
      if (e.key === 'Enter') {
        e.preventDefault();
        saveCameraViewpoint();
      }
    };
  }
  renderCameraViewpointsUi();

  let xrayRaf = 0;
  let lastCutEdited = null;
  const syncXray = () => {
    xrayRaf = 0;
    let minY = Number($('cutMinY').value);
    let maxY = Number($('cutMaxY').value);
    if (minY > maxY) {
      if (lastCutEdited === 'cutMinY') {
        maxY = minY;
        $('cutMaxY').value = String(maxY);
      } else {
        minY = maxY;
        $('cutMinY').value = String(minY);
      }
    }
    const isAllMin = minY === Number($('cutMinY').min);
    const isAllMax = maxY === Number($('cutMaxY').max);
    const opacity = (id) => {
      const pct = Number($(id).value);
      $(`${id}Val`).textContent = `${pct}%`;
      return pct / 100;
    };
    $('cutMinYVal').textContent = minY;
    $('cutMaxYVal').textContent = isAllMax ? 'All' : maxY;
    state.renderer?.setXray({
      minY: isAllMin ? -Infinity : minY,
      maxY: isAllMax ? Infinity : maxY,
      solidOpacity: opacity('opSolid'),
      containerOpacity: opacity('opContainer'),
      redstoneOpacity: opacity('opRedstone'),
      showSignalLabels: $('chkSignalLabels').checked,
    });
  };
  const scheduleXray = (e) => {
    if (e?.target?.id === 'cutMinY' || e?.target?.id === 'cutMaxY') lastCutEdited = e.target.id;
    if (!xrayRaf) xrayRaf = requestAnimationFrame(syncXray);
  };
  for (const id of ['cutMinY', 'cutMaxY', 'opSolid', 'opContainer', 'opRedstone']) {
    $(id).oninput = scheduleXray;
  }
  $('chkSignalLabels').onchange = (e) => {
    syncSignalLabelsUi();
    scheduleXray(e);
  };
  if ($('btnQuickXrayCard')) $('btnQuickXrayCard').onclick = guard(toggleQuickXray);
  if ($('heatmapModeGroup')) {
    for (const btn of $('heatmapModeGroup').querySelectorAll('button')) {
      btn.onclick = guard(() => setHeatmapMode(btn.dataset.hmode));
    }
  }
  if ($('btnHeatmapReset')) $('btnHeatmapReset').onclick = guard(resetHeatmapActivity);
  if ($('btnHeatmapCardBadges')) $('btnHeatmapCardBadges').onclick = () => toggleHeatmapBadges();
  if ($('btnHeatmapCardHotspot')) $('btnHeatmapCardHotspot').onclick = () => jumpToHeatmapHotspot();
  if ($('chkSubtickOverlay')) {
    $('chkSubtickOverlay').onchange = guard(() => setSubtickOverlayActive($('chkSubtickOverlay').checked));
  }
  $('btnResetXray').onclick = () => {
    if (xrayRaf) { cancelAnimationFrame(xrayRaf); xrayRaf = 0; }
    state.quickXrayActive = false;
    syncQuickXrayUi();
    state.layerGuide.active = false;
    state.bomHighlightKey = null;
    state.renderer?.setBomHighlights([]);
    $('cutMinY').value = $('cutMinY').min;
    $('cutMaxY').value = $('cutMaxY').max;
    for (const id of ['opSolid', 'opContainer', 'opRedstone']) $(id).value = 100;
    $('chkSignalLabels').checked = false;
    syncSignalLabelsUi();
    state.sliceHud.cut = { x: null, y: null, z: null };
    state.sliceHud.flip = { x: false, y: false, z: false };
    state.renderer.xray.minX = -Infinity;
    state.renderer.xray.maxX = Infinity;
    state.renderer.xray.minZ = -Infinity;
    state.renderer.xray.maxZ = Infinity;
    state.renderer.xray.ghostY = null;
    state.renderer.setSlicePlanePreview?.({ visible: false });
    syncSliceHudUi();
    syncLayerGuideUi();
    syncXray();
    renderMaterialListBom();
  };
  if ($('chkChunkBordersCam')) $('chkChunkBordersCam').onchange = (e) => setChunkBordersVisible(e.target.checked);
  if ($('btnLayerGuideToggle')) {
    $('btnLayerGuideToggle').onclick = () => setLayerGuideActive(!state.layerGuide.active);
  }
  if ($('btnLayerPrev')) $('btnLayerPrev').onclick = () => stepLayerGuide(-1);
  if ($('btnLayerNext')) $('btnLayerNext').onclick = () => stepLayerGuide(1);
  if ($('chkGhostPrevLayer')) {
    $('chkGhostPrevLayer').onchange = (e) => {
      state.layerGuide.ghostPrev = !!e.target.checked;
      if (state.layerGuide.active) setLayerGuideActive(true, state.layerGuide.y);
    };
  }
  if ($('bomScopeGroup')) {
    const scopeBtns = $('bomScopeGroup').querySelectorAll('button');
    for (const btn of scopeBtns) {
      btn.onclick = () => {
        state.bomScope = btn.dataset.scope === 'layer' ? 'layer' : 'total';
        if (state.bomScope === 'total') {
          state.bomLayerY = 'all';
          if ($('bomLayerFilter')) $('bomLayerFilter').value = 'all';
        }
        setPressed(scopeBtns, (b) => b === btn);
        renderMaterialListBom();
      };
    }
  }
  if ($('bomLayerFilter')) {
    $('bomLayerFilter').onchange = (e) => {
      state.bomLayerY = e.target.value || 'all';
      renderMaterialListBom();
    };
  }
  if ($('btnSnapChunkOrigin')) {
    $('btnSnapChunkOrigin').onclick = guard(() => snapToChunkOrigin());
  }
  for (const nb of document.querySelectorAll('[data-chunk-nudge]')) {
    nb.onclick = guard(() => {
      const [dx, dz] = String(nb.dataset.chunkNudge || '0,0').split(',').map(Number);
      nudgeBuildFootprint(dx, dz);
    });
  }
  if ($('btnCopyBomMd')) $('btnCopyBomMd').onclick = () => copyBomMarkdown();

  const renderKfList = () => {
    const kfs = state.renderer?.keyframes || [];
    $('kfCount').textContent = plural(kfs.length, 'keyframe');
    $('kfList').replaceChildren(...(kfs.length
      ? kfs.map((k, i) => h('div', { class: 'list-item' },
        h('span', { class: 'gt' }, `Key ${i + 1}`),
        h('span', { class: 'main' }, [k.pos.x, k.pos.y, k.pos.z].map((v) => v.toFixed(1)).join(', '))))
      : [hint('Move the camera and add keyframes, or use Orbit for a full turn.')]));
  };
  $('btnAddKeyframe').onclick = guard(() => { state.renderer.addKeyframe(); renderKfList(); });
  $('btnOrbitPreset').onclick = guard(() => { state.renderer.setOrbitPreset(); renderKfList(); });
  $('btnClearKf').onclick = guard(() => { state.renderer.clearKeyframes(); renderKfList(); });

  const duration = () => Number($('videoDuration').value || 6);
  const simStep = () => ($('chkSimDuringRec').checked ? () => stepTimeline(1) : null);
  $('btnPreviewSpline').onclick = guard(() => {
    state.renderer.playSpline(duration(), simStep());
    renderKfList(); // the renderer adds an orbit when there are fewer than two keyframes
  });
  $('btnRecordVideo').onclick = guard(() => withBusy('btnRecordVideo', 'Recording', async () => {
    try {
      const recording = state.renderer.recordWebM(duration(), simStep());
      renderKfList();
      const blob = await recording;
      const filename = `${fileBase(state.circuit?.name)}_cutaway.webm`;
      downloadBlob(blob, filename);
      toast(`Saved ${filename} (${(blob.size / 1024).toFixed(0)} KB)`);
    } catch (err) {
      toast(`Recording failed: ${err.message}`, 4000);
    }
  }));
  renderKfList();
}

/**
 * Space play/pause, arrows step 1 GT, 1-9 hotbar, Escape back to Interact.
 * Listens in the capture phase so Space never reaches the renderer's fly controls.
 */
function wireKeyboard() {
  const step = guard(stepBy);
  const togglePlay = guard(togglePlayback);
  let usedPointer = false;

  window.addEventListener('keydown', (e) => {
    usedPointer = false;
    const el = document.activeElement;
    const inField = !!el?.matches('textarea, select, input[type="text"], input[type="number"]');
    const openDialog = document.querySelector('dialog[open]');

    if ((e.ctrlKey || e.metaKey) && !e.altKey) {
      const k = e.key.toLowerCase();
      if (k === 'p' && e.shiftKey) {
        e.preventDefault();
        openCommandPalette();
        return;
      }
      if (k === 'k') {
        e.preventDefault();
        openTemplateGallery();
        return;
      }
      if (k === 'f') {
        e.preventDefault();
        openFinderModal();
        return;
      }
      if (k === 's') {
        e.preventDefault();
        guard(quickSaveActiveProject)();
        return;
      }
      if (!inField && !openDialog) {
        if (k === 'z' && !e.shiftKey) {
          e.preventDefault();
          guard(undoBuildEdit)();
          return;
        }
        if (k === 'y' || (k === 'z' && e.shiftKey)) {
          e.preventDefault();
          guard(redoBuildEdit)();
          return;
        }
        if (k === 'c' && state.region.a && state.region.b) {
          e.preventDefault();
          guard(regionCopy)();
          return;
        }
        if (k === 'v' && state.region.clipboard?.blocks?.length) {
          e.preventDefault();
          guard(regionPaste)();
          return;
        }
      }
    }
    if (e.altKey && !e.ctrlKey && !e.metaKey && !inField && !openDialog) {
      const altPresetMap = {
        Digit1: 'ne', Numpad1: 'ne',
        Digit2: 'nw', Numpad2: 'nw',
        Digit3: 'sw', Numpad3: 'sw',
        Digit4: 'se', Numpad4: 'se',
        Digit5: 'top', Numpad5: 'top',
        Digit6: 'front', Numpad6: 'front',
      };
      const preset = altPresetMap[e.code];
      if (preset) {
        e.preventDefault();
        setCameraPreset(preset);
        return;
      }
    }
    if (e.ctrlKey || e.altKey || e.metaKey) return;

    if (e.key === 'F3') {
      e.preventDefault();
      if (state.finder.matches.length) {
        stepFinderMatch(e.shiftKey ? -1 : 1);
      } else {
        openFinderModal();
      }
      return;
    }

    if (e.key === 'Escape') {
      if (openDialog || document.querySelector(':popover-open')) return; // the browser closes it
      if (inField) {
        el.blur();
      } else {
        clearMeasure(true);
        clearRegionSelection(true);
        clearSelection();
        setTool('interact');
      }
      return;
    }
    if (inField || openDialog) return;

    if (e.key === '?') {
      e.preventDefault();
      openShortcutsModal();
    } else if (e.key === '[') {
      e.preventDefault();
      if (state.layerGuide.active) stepLayerGuide(-1);
      else if (state.bookmarks.length > 0) guard(() => jumpBookmark(-1))();
      else stepLayerGuide(-1);
    } else if (e.key === ']') {
      e.preventDefault();
      if (state.layerGuide.active) stepLayerGuide(1);
      else if (state.bookmarks.length > 0) guard(() => jumpBookmark(1))();
      else stepLayerGuide(1);
    } else if (e.code === 'KeyK') {
      e.preventDefault();
      guard(() => pinOrToggleBookmark())();
    } else if (e.code === 'Space') {
      if (el?.matches('button, input[type="checkbox"]')) return; // keyboard focus: Space presses the control
      e.preventDefault();
      e.stopPropagation();
      if (!e.repeat) togglePlay();
    } else if (e.code === 'ArrowLeft' || e.code === 'ArrowRight') {
      if (el?.matches('input[type="range"], [role="tab"]')) return; // these use the arrows themselves
      e.preventDefault();
      if (e.code === 'ArrowRight' && e.shiftKey) guard(stepSubtick)();
      else step(e.code === 'ArrowLeft' ? -1 : 1);
    } else if (e.code === 'Period') {
      e.preventDefault();
      guard(stepSubtick)();
    } else if (e.code === 'KeyI') {
      e.preventDefault();
      setTool('interact');
    } else if (e.code === 'KeyT') {
      e.preventDefault();
      setTool('causal');
    } else if (e.code === 'KeyP') {
      e.preventDefault();
      setTool('place');
    } else if (e.code === 'KeyX') {
      e.preventDefault();
      if (e.shiftKey) setTool('erase');
      else toggleSliceHud();
    } else if (e.code === 'KeyS') {
      e.preventDefault();
      e.stopPropagation();
      state.renderer?.keysDown?.delete('KeyS');
      if (e.shiftKey) {
        toggleSignalLabelsHud();
      } else {
        setTool('select');
        toast('Region Select: click Corner A then Corner B', 1800);
      }
    } else if (e.code === 'KeyV') {
      e.preventDefault();
      guard(toggleQuickXray)();
    } else if (e.code === 'KeyM') {
      e.preventDefault();
      setTool('measure');
      toast('Measure tool: click Point A then Point B', 1800);
    } else if (e.code === 'KeyH') {
      e.preventDefault();
      if (e.shiftKey) {
        guard(cycleHeatmapMode)();
      } else {
        const hidden = $('appShell').classList.toggle('hud-hidden');
        toast(hidden ? 'HUD hidden (press H to restore)' : 'HUD visible', 1800);
      }
    } else if (e.code === 'KeyF') {
      e.preventDefault();
      state.renderer?.frameCircuit(getBlocksArray());
    } else if (e.code === 'KeyL') {
      e.preventDefault();
      guard(toggleLightOverlayUI)();
    } else if (e.code === 'KeyO') {
      e.preventDefault();
      guard(toggleSubtickOverlayUI)();
    } else if (e.code === 'KeyG') {
      e.preventDefault();
      toggleWaveformUI();
    } else if (e.code === 'KeyR' && state.tool === 'place') {
      e.preventDefault();
      rotatePlaceFacing();
    } else if (e.code === 'KeyB') {
      e.preventDefault();
      $('blockMenu').togglePopover();
    } else if (e.code === 'KeyC') {
      e.preventDefault();
      if (!state.renderer?.pickHoveredBlock() && state.selectedPos) {
        const blk = state.blockByPos.get(posStr(state.selectedPos));
        if (blk) onPickBlock3D(blk);
      }
    } else {
      const digit = /^(?:Digit|Numpad)([1-9])$/.exec(e.code);
      if (digit) selectSlot(Number(digit[1]) - 1);
    }
  }, true);

  // Controls used with the pointer give focus back, so the shortcuts keep working afterwards
  window.addEventListener('pointerdown', () => { usedPointer = true; }, true);
  const release = (selector) => () => {
    const el = document.activeElement;
    if (usedPointer && el?.matches(selector)) el.blur();
  };
  document.addEventListener('click', release('button, input[type="checkbox"], input[type="range"]'));
  document.addEventListener('change', release('select, input[type="range"]'));
}

function syncSignalLabelsUi() {
  const on = !!$('chkSignalLabels')?.checked;
  if ($('btnHudSignalLabels')) $('btnHudSignalLabels').setAttribute('aria-pressed', String(on));
  return on;
}

function toggleSignalLabelsHud(force) {
  const chk = $('chkSignalLabels');
  const next = typeof force === 'boolean' ? force : !(chk ? chk.checked : !!state.renderer?.xray?.showSignalLabels);
  if (chk) chk.checked = next;
  syncSignalLabelsUi();
  state.renderer?.setXray({ showSignalLabels: next });
  toast(next ? '3D Signal Strength & Block Badges: ON' : '3D Signal Strength & Block Badges: OFF', 1800);
  return next;
}

function wireUI() {
  loadTemplateFavorites();
  try {
    const savedTheme = localStorage.getItem('rsenginemc_theme');
    if (savedTheme === 'light' || savedTheme === 'dark') applyUiTheme(savedTheme, false);
  } catch {}
  wireTopbar();
  wireViewport();
  wireTimeline();
  wireInspector();
  wireCamera();
  wireKeyboard();
  syncSignalLabelsUi();
  syncUndoRedoButtons();
  if (window.innerWidth <= 768 || window.matchMedia('(max-width: 900px)').matches) setPanelVisible(false);
}

async function boot() {
  try {
    wireUI();
    state.renderer = new RedstoneRenderer3D($('viewport3d'), {
      onBlockClick: guard(onBlockClick3D),
      onFloorPlace: guard(onFloorPlace3D),
      onPickBlock: guard(onPickBlock3D),
      onLongPress: guard(onLongPressBlock3D),
      onCameraChange: (q) => {
        updateCompass(q);
        if (state.tool === 'place' && !state.manualFacing) updateBuildBanner();
      },
    });
    window.addEventListener('pagehide', onPageHide);
    window.__rsStudio = {
      state,
      getBlocksArray,
      traceCausalAt,
      stepSubtick,
      openTemplateGallery,
      openBenchModal,
      runBrowserBenchSuite,
      openQuickDropModal,
      openShortcutsModal,
      toggleUiTheme,
      toggleSubtickOverlayUI,
      toggleWaveformUI,
      runSeedSweepUI,
      runVersionDiff,
      forkTimelineAtCurrentGt,
      undoBuildEdit,
      redoBuildEdit,
      updateDynamicUiCounts,
      updateSelectionPill,
      waveform,
      isJavaSlimeChunk,
      isBedrockSlimeChunk,
      parseWorldSeedInput,
      setLayerGuideActive,
      stepLayerGuide,
      clearMeasure,
      renderMaterialListBom,
      setChunkBordersVisible,
      toggleQuickXray,
      setHeatmapMode,
      cycleHeatmapMode,
      toggleHeatmapBadges,
      jumpToHeatmapHotspot,
      refreshHeatmapOverlay,
      snapshotDiffBaseline,
      applySchematicDiff,
      toggleDiffFilter,
      clearSchematicDiff,
      pinOrToggleBookmark,
      jumpBookmark,
      stepSubtickFilterMatch,
      exportSubtickEvents,
      clearRegionSelection,
      regionCopy,
      regionPaste,
      regionRotateY,
      regionMirror,
      regionNudge,
      regionFill,
      regionClear,
      regionCrop,
      autoFillSelectedContainerForSS,
      applyBatchBlockChanges,
      openProjectsModal,
      quickSaveActiveProject,
      refreshSimProfilerUi,
      refreshSsCalcUi,
      swapAbCompare,
      toggleAbDiff3d,
      exportAbDiffPatchMcfunction,
      openCommandPalette,
      toggleSliceHud,
      buildOfflineHtmlReport,
      jumpHistoryTo,
      callTimelineTriggerRpc,
      runDelayMatrix,
      replaceBlocksInCircuit,
      exportRegionSchematic,
      openBlockSwapModal,
      setCameraPreset,
      saveCameraViewpoint,
      jumpCameraViewpoint,
      buildShareUrl,
      traceRedstoneNet,
      clearRedstoneNet,
      pinTickDiff,
      clearTickDiff,
      getChunkFootprint,
      snapToChunkOrigin,
      nudgeBuildFootprint,
      buildWaveformVcdText,
      parseVcdText,
      exportDatapackZipBytes,
      inspectRegionMcaBytes,
      parseRegionMcaBytes,
      openMcaRegionPicker,
      cropCircuitToNonAirBounds,
      rotateCircuit90CW,
      mirrorCircuitAxis,
      launchLingeringRpc,
      interactCauldronRpc,
      harvestBeehiveRpc,
      interactBookshelfRpc,
      triggerMobCombatRpc,
      parseDatapackZipBytes,
      isDatapackZipBytes,
      splitMcfunction,
      buildWaterloggedSet,
      toggleSignalLabelsHud,
      exportCurrentCircuit,
      openFresh,
      renderTemplateGallery,
      classifyTemplateTags,
      toggleTemplateFavorite,
      syncSliceHudUi,
    };
    state.renderer.resize();

    // Load full Minecraft catalog + compile rsforge.wasm in parallel!
    onAssetsUpdated(() => {
      refreshVisibleIcons();
      updateDynamicUiCounts();
      populateItemDatalist();
      if (state.selectedPos) updateInspector(state.selectedPos, true);
    });
    const [, engine] = await Promise.all([
      initMinecraftAssets(),
      WasmEngine.load('./rsforge.wasm'),
    ]);
    state.engine = engine;
    refreshVisibleIcons();
    updateDynamicUiCounts();
    populateItemDatalist();

    // Detect optional native bridge non-blocking so initial circuit render is never delayed
    $('backendBadge').hidden = true;
    state.engine.detectNativeBridge().then((bridge) => {
      if (bridge) {
        $('backendBadge').hidden = false;
        setStatus('backendBadge', bridge.cpu_cores ? `Native ${bridge.cpu_cores}T` : 'Native bridge', 'pass');
        guard(checkMcStatus)();
      }
    }).catch(() => {});

    // Populate all 12 Minecraft versions with human-readable labels
    const versions = state.engine.call('list_versions');
    state.allVersions = versions;
    for (const v of versions) {
      if (v.display_name) VERSION_LABELS[v.version] = v.display_name;
    }
    if (!versions.some((v) => v.version === state.version) && versions.length) {
      state.version = versions[versions.length - 1].version;
    }
    $('versionSelect').replaceChildren(...versions.map((v) =>
      h('option', { value: v.version, selected: v.version === state.version }, v.display_name || VERSION_LABELS[v.version] || v.version)));
    syncVersionUi();

    // Populate templates with clean readable Minecraft names (Technical Benchmarks & Contraptions first!)
    const tpls = state.engine.call('list_templates');
    state.allTemplates = tpls;
    updateDynamicUiCounts();
    const featured = [
      'diagonal_piston_bolt_segment',
      'minecraft_piston_door',
      'analog_redcoder_16ch',
      'instant_vertical_droppervator',
      'flush_2x2_jeb_door',
      '3x3_spiral_piston_door',
      'shulker_box_unloader_1wide',
      'calibrated_sculk_freq_decoder',
      'zero_tick_update_order',
      'double_piston_extender',
      'instant_repeater_wire',
      'piston_feed_tape',
      'qc_tree_farm_utf',
      'slimestone_mbe_flying_machine',
      'flying_machine_2way',
      'slimestone_interleaved_quarry',
      'java_tnt_duper',
      'sticky_piston_tff',
      'impulsesv_item_sorter',
      'shulker_loader_slice',
      'cpu_pipeline_32',
      'tnt_cannon',
      'copper_bulb_tff',
      'unstackable_sorter',
      'xor_gate',
      'xor_bulky',
    ];
    const storageTransport = [
      'villager_rail_iceboat_cauldron_lab',
      'allay_nonstackable_sorter',
      'auto_brewing_station',
      'multi_item_sorter_mis_1wide',
      'hopper_minecart_super_smelter',
      'auto_crafter_honey_recycler',
      'minecart_unloader_station',
      'chest_boat_4hopper_unloader',
      'dropper_item_elevator',
      'blue_ice_item_highway',
      'minecart_station',
    ];
    const worldLogic26 = [
      'equid_camel_tadpole_trader_lab',
      'open_water_fishing_conduit_bell_rig',
      'anvil_grindstone_composter_cauldron_workshop',
      'jukebox_allay_parrot_duplicator',
      'axolotl_guardian_trident_arena',
      'swamp_husk_snowgolem_biome_lab',
      'lingering_creeper_evoker_arena',
      'bedrock_cauldron_bookshelf_pufferfish_lab',
      'witch_shulker_spider_combat_lab',
      'milestone_100_aquatic_sniffer_tnt_park',
      'spawner_disc_silverfish_arena',
      'frost_dripstone_copper_jukebox_lab',
      'nether_piglin_armadillo_ghast_arena',
      'auto_melon_moss_campfire_farm',
      'end_portal_stronghold_trading_hall',
      'frost_honey_flaming_tripwire_lab',
      'nether_portal_fire_anvil_lab',
      'enchanting_turtle_enderman_lab',
      'slime_fox_guardian_crystal_lab',
      'pale_garden_warden_chorus_lab',
      'wither_tnt_blast_chamber_lab',
      'villager_trading_raid_trial_lab',
      'nether_blast_chamber_lab',
      'trial_potion_breeze_golem_lab',
      'lightning_rod_storm_lab',
      'sponge_kelp_bud_lab',
      'creeper_trapdoor_farm',
      'ender_pearl_stasis_chamber',
      'copper_age_wind_shelf_sorter',
      'mace_wind_cramming_trap',
      'instant_wallstone_leafstone',
      'dripstone_lava_basalt_farm',
      'beehive_froglight_smelter',
      'cobblestone_generator',
      'daylight_sensor_lamp',
      'cactus_auto_farm',
      'portal_chunk_loader_rollercoaster',
    ];
    const farms = [
      'bee_goat_ravager_village_ranch',
      'nether_gold_blaze_strider_farm',
      'slime_chunk_farm_lcg',
      'enderman_xp_farm_endermite',
      'auto_wool_farm',
      'iron_golem_farm_killchamber',
      'villager_iron_farm',
      'piglin_bartering_farm',
      'bonemeal_bamboo_farm',
      'auto_crafter_iron_blocks',
    ];
    const worldLogicList = worldLogic26.map((name) => tpls.find((t) => t.name === name)).filter(Boolean);
    const storageList = storageTransport.map((name) => tpls.find((t) => t.name === name)).filter(Boolean);
    const farmList = farms.map((name) => tpls.find((t) => t.name === name)).filter(Boolean);
    const featuredList = featured.map((name) => tpls.find((t) => t.name === name)).filter(Boolean);
    const grouped = new Set([...worldLogic26, ...storageTransport, ...farms, ...featured]);
    const otherList = tpls.filter((t) => !grouped.has(t.name)).sort((a, b) => formatTemplateName(a.name).localeCompare(formatTemplateName(b.name)));
    const optGroups = [
      h('optgroup', { label: 'Pistons & Contraptions' }, ...featuredList.map((t) => h('option', { value: t.name }, formatTemplateName(t.name)))),
      ...(storageList.length ? [h('optgroup', { label: 'Storage & Transport' }, ...storageList.map((t) => h('option', { value: t.name }, formatTemplateName(t.name))))] : []),
      h('optgroup', { label: 'World Logic & Latest 26.1' }, ...worldLogicList.map((t) => h('option', { value: t.name }, formatTemplateName(t.name)))),
      h('optgroup', { label: 'Farms & Entities' }, ...farmList.map((t) => h('option', { value: t.name }, formatTemplateName(t.name)))),
      h('optgroup', { label: 'Create' }, h('option', { value: '__blank__' }, TEMPLATE_LABELS.__blank__)),
      h('optgroup', { label: 'Logic Gates & Primitives' }, ...otherList.map((t) => h('option', { value: t.name }, formatTemplateName(t.name)))),
    ];
    $('templateSelect').replaceChildren(...optGroups);

    // Hydrate shareable URL permalink (#c=<deflate-raw-base64url> or ?tpl=<id>&v=<ver>&seed=<seed>) if present!
    const urlParams = new URLSearchParams(window.location.search);
    const reqVer = urlParams.get('v');
    const reqSeed = urlParams.get('seed');
    if (reqVer && versions.some((v) => v.version === reqVer)) {
      state.version = reqVer;
      syncVersionUi();
    }
    const rawHash = window.location.hash || '';
    const hashMatch = /^#c=([A-Za-z0-9_:-]+)$/.exec(rawHash);
    let hydrated = false;
    if (hashMatch) {
      try {
        const decoded = await decompressCircuitFromHash(hashMatch[1]);
        const sharedCirc = decoded?.c || decoded;
        if (sharedCirc && Array.isArray(sharedCirc.blocks)) {
          if (decoded?.v && versions.some((v) => v.version === decoded.v)) {
            state.version = decoded.v;
            syncVersionUi();
          }
          const effSeedStr = reqSeed || decoded?.seed || null;
          if (effSeedStr) {
            const p = parseWorldSeedInput(effSeedStr);
            sharedCirc.environment = { ...(sharedCirc.environment || {}), world_seed: p.numSeed };
          }
          const urlBookmarks = parseUrlBookmarksParam(urlParams, decoded);
          const urlViewpoints = parseUrlViewpointsParam(urlParams, decoded);
          openFresh(sharedCirc, { templateId: null, bookmarks: urlBookmarks, viewpoints: urlViewpoints });
          if (effSeedStr) setWorldSeedInputs(effSeedStr);
          const sel = $('templateSelect');
          sel.querySelector('option[value=""]')?.remove();
          sel.prepend(h('option', { value: '', hidden: true }, formatTemplateName(sharedCirc.name || 'shared_circuit')));
          sel.value = '';
          toast(`Loaded shared link (${plural(sharedCirc.blocks.length, 'block')})`, 3400);
          hydrated = true;
        }
      } catch (shareErr) {
        console.warn('Could not decode shared URL hash:', shareErr);
        toast('Could not decode shared link — loading default template', 3600);
      }
    }
    if (!hydrated) {
      const reqTpl = urlParams.get('tpl');
      const urlBookmarks = parseUrlBookmarksParam(urlParams, null);
      const urlViewpoints = parseUrlViewpointsParam(urlParams, null);
      if (reqTpl === '__blank__') {
        $('templateSelect').value = '__blank__';
        $('templateSelect').dispatchEvent(new Event('change'));
        if (urlBookmarks.length) {
          state.bookmarks = urlBookmarks;
          renderBookmarksUi();
        }
        if (urlViewpoints.length) {
          state.cameraViewpoints = urlViewpoints;
          renderCameraViewpointsUi();
        }
        if (reqSeed) setWorldSeedInputs(reqSeed);
        hydrated = true;
      } else if (reqTpl && tpls.some((t) => t.name === reqTpl)) {
        $('templateSelect').value = reqTpl;
        const tplCirc = state.engine.call('get_template', { name: reqTpl });
        if (reqSeed) {
          const p = parseWorldSeedInput(reqSeed);
          tplCirc.environment = { ...(tplCirc.environment || {}), world_seed: p.numSeed };
        }
        openFresh(tplCirc, { templateId: reqTpl, bookmarks: urlBookmarks, viewpoints: urlViewpoints });
        if (reqSeed) setWorldSeedInputs(reqSeed);
        hydrated = true;
      }
    }
    if (!hydrated) {
      // Open the flagship multi-block Minecraft 2x2 Piston Gatehouse (or xor_gate fallback)
      const initialTpl = tpls.some((t) => t.name === 'minecraft_piston_door') ? 'minecraft_piston_door' : 'xor_gate';
      $('templateSelect').value = initialTpl;
      openFresh(state.engine.call('get_template', { name: initialTpl }), { templateId: initialTpl });
    }
    checkDraftRestoreBanner();
    refreshSimProfilerUi(true);
    refreshSsCalcUi();
  } catch (err) {
    $('backendBadge').hidden = false;
    setStatus('backendBadge', 'Engine load failed', 'fail');
    toast(`Startup error: ${err.message}`, 6000);
    console.error(err);
  }
}

// --- Conditional Simulation Breakpoints (Port / Block / Container) ---
function hasArmedBreakpoints() {
  return state.breakpoints.some((bp) => bp.armed);
}

function bpBlockSig(blk) {
  if (!blk) return 'air';
  const p = blk.props ? Object.keys(blk.props).sort().map((k) => `${k}=${blk.props[k]}`).join(',') : '';
  return `${blk.type}|${blk.powered ? 1 : 0}|${blk.power ?? ''}|${blk.lit ? 1 : 0}|${blk.output ?? ''}|${blk.extended ? 1 : 0}|${blk.open ? 1 : 0}|${blk.signal ?? ''}|${blk.locked ? 1 : 0}|${blk.mode ?? ''}|${blk.delay ?? ''}|${blk.occupied_slots ?? ''}|${blk.has_book ? 1 : 0}|${p}`;
}

function parsePosInput(raw) {
  const parts = String(raw || '').trim().split(/[\s,]+/).filter(Boolean).map(Number);
  if (parts.length !== 3 || parts.some((n) => !Number.isFinite(n))) return null;
  return [Math.trunc(parts[0]), Math.trunc(parts[1]), Math.trunc(parts[2])];
}

function compareBpOp(actual, op, target) {
  if (op === '==') return actual === target;
  if (op === '!=') return actual !== target;
  if (op === '>=') return actual >= target;
  if (op === '<=') return actual <= target;
  return false;
}

function getContainerTotalItemsAt(pos) {
  const invs = state.tlState?.inventories || state.circuit?.inventories || [];
  for (let i = 0; i < invs.length; i++) {
    const inv = invs[i];
    if (inv?.pos && samePos(inv.pos, pos)) {
      if (typeof inv.total_items === 'number') return inv.total_items;
      if (Array.isArray(inv.slots)) {
        return inv.slots.reduce((acc, s) => acc + (Number(s?.count) || 0), 0);
      }
    }
  }
  const blk = state.blockByPos.get(posStr(pos));
  return Number(blk?.items ?? 0);
}

function formatBreakpointLabel(bp) {
  if (bp.type === 'port') return `Port ${bp.port} ${bp.op} ${bp.value}`;
  if (bp.type === 'block') return `Block (${fmtPos(bp.pos)}) changes`;
  if (bp.type === 'container') return `Items (${fmtPos(bp.pos)}) ${bp.op} ${bp.target}`;
  return 'Breakpoint';
}

function evaluateBreakpoints() {
  if (!state.tlState || !state.breakpoints.length) return null;
  const gt = state.tlState.gt | 0;
  for (let i = 0; i < state.breakpoints.length; i++) {
    const bp = state.breakpoints[i];
    if (!bp.armed) continue;
    if (bp.type === 'port') {
      const actual = Number(state.tlState.outputs?.[bp.port] ?? 0);
      if (compareBpOp(actual, bp.op, bp.value)) {
        const portDef = (state.circuit?.outputs || []).find((p) => p.name === bp.port);
        return { bp, gt, pos: portDef?.pos || null, actualText: `${bp.port} = ${actual}` };
      }
    } else if (bp.type === 'block') {
      const blk = state.blockByPos.get(posStr(bp.pos));
      const curSig = bpBlockSig(blk);
      if (curSig !== bp.initialSig) {
        return { bp, gt, pos: bp.pos, actualText: `${getBlockLabel(blk?.type || 'air')} changed` };
      }
    } else if (bp.type === 'container') {
      const total = getContainerTotalItemsAt(bp.pos);
      if (compareBpOp(total, bp.op, bp.target)) {
        return { bp, gt, pos: bp.pos, actualText: `total_items = ${total}` };
      }
    }
  }
  return null;
}

function hideBreakpointHitBanner() {
  const banner = $('bpHitBanner');
  if (banner) banner.hidden = true;
}

function handleBreakpointHit(hit) {
  stopPlayback();
  state.lastBreakpointHit = hit;
  hit.bp.lastHitGt = hit.gt;
  if (hit.bp.type === 'block') {
    hit.bp.initialSig = bpBlockSig(state.blockByPos.get(posStr(hit.bp.pos)));
  }

  refreshSubticks(hit.gt, true);
  if (state.subtickOverlayActive) syncSubtickOverlay();

  if (hit.pos) {
    state.selectedPos = [...hit.pos];
    state.renderer?.focusBlock(hit.pos);
    updateInspector(hit.pos, true);
  }

  const evs = state.lastSubtickEvents || [];
  const phaseCounts = new Map();
  for (let i = 0; i < evs.length; i++) {
    const p = evs[i]?.phase ?? 0;
    phaseCounts.set(p, (phaseCounts.get(p) || 0) + 1);
  }
  const phaseSummary = phaseCounts.size
    ? [...phaseCounts.entries()]
        .sort((a, b) => a[0] - b[0])
        .map(([p, cnt]) => `P${p} ${PHASE_NAMES[p] || 'Phase'}: ${cnt}`)
        .join(' · ')
    : `${evs.length} sub-tick events`;

  setPanelVisible(true);
  selectTab($('tabbtn-inspector'));
  const card = $('breakpointsCard');
  if (card) card.open = true;

  const banner = $('bpHitBanner');
  if (banner) {
    $('bpHitTitle').textContent = `Breakpoint hit at GT ${hit.gt}`;
    $('bpHitDetail').textContent = `${formatBreakpointLabel(hit.bp)} (${hit.actualText})`;
    $('bpHitPhase').textContent = phaseSummary;
    const btnTrace = $('btnBpTraceCause');
    if (btnTrace) btnTrace.disabled = !hit.pos;
    banner.hidden = false;
  }

  renderBreakpointsList();
  toast(`Breakpoint hit at GT ${hit.gt}: ${formatBreakpointLabel(hit.bp)}`, 3600);
}

function refreshBreakpointPortSelect() {
  const sel = $('bpPortSelect');
  if (!sel) return;
  const outputs = state.circuit?.outputs || [];
  const prev = sel.value;
  if (!outputs.length) {
    sel.replaceChildren(h('option', { value: '' }, '(No output ports)'));
    return;
  }
  sel.replaceChildren(...outputs.map((p) => h('option', { value: p.name }, `${p.name} (${formatPortLabel(p.name)})`)));
  if (outputs.some((p) => p.name === prev)) sel.value = prev;
}

function syncBreakpointBadge() {
  const armed = state.breakpoints.filter((bp) => bp.armed).length;
  const badge = $('bpBadge');
  const btn = $('btnBreakpoints');
  const meta = $('bpCountMeta');
  const clr = $('btnClearBreakpoints');
  if (badge) {
    badge.textContent = String(armed);
    badge.hidden = armed === 0;
  }
  if (btn) btn.setAttribute('aria-pressed', String(armed > 0));
  if (meta) meta.textContent = `${armed} armed`;
  if (clr) clr.hidden = state.breakpoints.length === 0;
}

function renderBreakpointsList() {
  syncBreakpointBadge();
  const list = $('bpList');
  if (!list) return;
  if (!state.breakpoints.length) {
    list.replaceChildren(hint('Arm a condition to step 1 GT at a time and pause on the exact tick it triggers.'));
    return;
  }
  const hitId = state.lastBreakpointHit?.bp?.id ?? null;
  list.replaceChildren(...state.breakpoints.map((bp) => {
    const chk = h('input', {
      type: 'checkbox',
      checked: bp.armed,
      'aria-label': `Arm ${formatBreakpointLabel(bp)}`,
      onchange: () => {
        bp.armed = chk.checked;
        if (bp.armed && bp.type === 'block') {
          bp.initialSig = bpBlockSig(state.blockByPos.get(posStr(bp.pos)));
        }
        syncBreakpointBadge();
      },
    });
    const labelText = formatBreakpointLabel(bp) + (bp.lastHitGt !== undefined ? ` [GT ${bp.lastHitGt}]` : '');
    return h('div', { class: `bp-item${bp.id === hitId ? ' hit' : ''}` },
      h('label', { class: 'bp-item-left' },
        chk,
        h('span', { class: 'bp-item-label mono', title: labelText }, labelText)),
      h('button', {
        type: 'button',
        class: 'ghost icon-only sm',
        title: 'Delete breakpoint',
        'aria-label': 'Delete breakpoint',
        onclick: () => {
          state.breakpoints = state.breakpoints.filter((x) => x.id !== bp.id);
          if (state.lastBreakpointHit?.bp?.id === bp.id) {
            state.lastBreakpointHit = null;
            hideBreakpointHitBanner();
          }
          renderBreakpointsList();
        },
      }, icon('x', 'i i-sm')));
  }));
}

function openBreakpointsPanel() {
  setPanelVisible(true);
  selectTab($('tabbtn-inspector'));
  const card = $('breakpointsCard');
  if (card) {
    card.open = true;
    card.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
  }
}

function wireBreakpointsUi() {
  const typeSel = $('bpTypeSelect');
  const syncFormRows = () => {
    const kind = typeSel?.value || 'port';
    if ($('bpPortRow')) $('bpPortRow').hidden = kind !== 'port';
    if ($('bpPosRow')) $('bpPosRow').hidden = kind === 'port';
    if ($('btnBpPickSelected')) $('btnBpPickSelected').hidden = kind === 'port';
    if ($('bpContOp')) $('bpContOp').hidden = kind !== 'container';
    if ($('bpContVal')) $('bpContVal').hidden = kind !== 'container';
  };
  if (typeSel) {
    typeSel.onchange = syncFormRows;
    syncFormRows();
  }

  if ($('btnBreakpoints')) {
    $('btnBreakpoints').onclick = () => openBreakpointsPanel();
  }
  if ($('btnBpPickSelected')) {
    $('btnBpPickSelected').onclick = () => {
      if (!state.selectedPos) {
        toast('Select a block in the 3D viewport first.');
        return;
      }
      $('bpPosInput').value = state.selectedPos.join(',');
    };
  }
  if ($('btnAddBreakpoint')) {
    $('btnAddBreakpoint').onclick = guard(() => {
      const kind = $('bpTypeSelect')?.value || 'port';
      if (kind === 'port') {
        const port = $('bpPortSelect')?.value;
        if (!port) { toast('No output ports in this circuit. Bind one in the Block Inspector first.'); return; }
        const op = $('bpPortOp')?.value || '==';
        const val = Math.max(0, Math.min(15, Number($('bpPortVal')?.value ?? 1) | 0));
        state.breakpoints.push({ id: state._nextBpId++, type: 'port', port, op, value: val, armed: true });
        toast(`Armed breakpoint: ${port} ${op} ${val}`);
      } else if (kind === 'block') {
        const pos = parsePosInput($('bpPosInput')?.value) || (state.selectedPos ? [...state.selectedPos] : null);
        if (!pos) { toast('Enter a coordinate (x,y,z) or click Pick selected.'); return; }
        $('bpPosInput').value = pos.join(',');
        const initialSig = bpBlockSig(state.blockByPos.get(posStr(pos)));
        state.breakpoints.push({ id: state._nextBpId++, type: 'block', pos, initialSig, armed: true });
        toast(`Armed breakpoint: Block (${fmtPos(pos)}) changes`);
      } else if (kind === 'container') {
        const pos = parsePosInput($('bpPosInput')?.value) || (state.selectedPos ? [...state.selectedPos] : null);
        if (!pos) { toast('Enter a container coordinate (x,y,z) or click Pick selected.'); return; }
        $('bpPosInput').value = pos.join(',');
        const op = $('bpContOp')?.value || '>=';
        const target = Math.max(0, Number($('bpContVal')?.value ?? 1) | 0);
        state.breakpoints.push({ id: state._nextBpId++, type: 'container', pos, op, target, armed: true });
        toast(`Armed breakpoint: Items (${fmtPos(pos)}) ${op} ${target}`);
      }
      renderBreakpointsList();
    });
  }
  if ($('btnClearBreakpoints')) {
    $('btnClearBreakpoints').onclick = (e) => {
      e.preventDefault();
      e.stopPropagation();
      state.breakpoints = [];
      state.lastBreakpointHit = null;
      hideBreakpointHitBanner();
      renderBreakpointsList();
      toast('Cleared all breakpoints');
    };
  }
  if ($('btnBpDismiss')) {
    $('btnBpDismiss').onclick = () => hideBreakpointHitBanner();
  }
  if ($('btnBpTraceCause')) {
    $('btnBpTraceCause').onclick = guard(() => {
      const pos = state.lastBreakpointHit?.pos;
      if (!pos) { toast('No trigger coordinate to trace.'); return; }
      traceCausalAt(pos);
    });
  }
  if ($('btnBpViewSubticks')) {
    $('btnBpViewSubticks').onclick = guard(() => {
      if (state.tlState) refreshSubticks(state.tlState.gt, true);
      if (!state.subtickOverlayActive) toggleSubtickOverlayUI();
      $('subtickStrip')?.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
    });
  }
}

// --- Interactive Block / Port / Entity Finder (Ctrl+F, F3 / Shift+F3) ---
function finderBlockSwatch(type) {
  const cat = getCatalogEntry(type);
  if (cat?.c) return cat.c;
  if (type === 'dust' || type === 'torch' || type === 'repeater' || type === 'comparator') return '#dc2626';
  if (type === 'piston' || type === 'sticky_piston') return '#a3a378';
  if (type === 'observer') return '#64748b';
  if (type === 'hopper' || type === 'dropper' || type === 'dispenser') return '#71717a';
  if (type === 'lamp' || type === 'copper_bulb') return '#d97706';
  return '#7cc4fa';
}

function summarizeFinderBlockState(b) {
  const parts = [];
  if (b.power !== undefined) parts.push(`P=${b.power}`);
  if (b.powered) parts.push('ON');
  if (b.lit) parts.push('LIT');
  if (b.output !== undefined) parts.push(`out=${b.output}`);
  if (b.signal !== undefined && b.signal > 0) parts.push(`SS=${b.signal}`);
  if (b.extended) parts.push('EXT');
  if (b.open) parts.push('OPEN');
  if (b.locked) parts.push('LOCK');
  return parts.join(' ');
}

function computeFinderMatches() {
  const q = (state.finder.query || '').trim().toLowerCase();
  const filter = state.finder.filter || 'all';
  const matches = [];

  if (filter === 'all' || filter === 'ports') {
    for (const p of (state.circuit?.inputs || [])) {
      const label = formatPortLabel(p.name);
      const coord = p.pos.join(',');
      const hay = `in input port ${p.name} ${label} ${coord} ${p.pos.join(' ')}`.toLowerCase();
      if (!q || hay.includes(q)) {
        const blk = state.blockByPos.get(posStr(p.pos));
        const val = p.kind === 'analog' ? `${blk?.signal ?? 0}/15` : ((blk?.powered || (blk?.signal | 0) > 0) ? 'ON' : 'OFF');
        matches.push({
          kind: 'port',
          tag: 'IN',
          name: `${p.name}${label !== p.name ? ` · ${label}` : ''}`,
          pos: p.pos,
          stateText: val,
          swatch: '#38bdf8',
        });
      }
    }
    for (const p of (state.circuit?.outputs || [])) {
      const label = formatPortLabel(p.name);
      const coord = p.pos.join(',');
      const hay = `out output port ${p.name} ${label} ${coord} ${p.pos.join(' ')}`.toLowerCase();
      if (!q || hay.includes(q)) {
        const val = state.tlState?.outputs?.[p.name];
        const stTxt = val !== undefined ? (p.kind === 'analog' ? `${val}/15` : (val > 0 ? 'ON' : 'OFF')) : '';
        matches.push({
          kind: 'port',
          tag: 'OUT',
          name: `${p.name}${label !== p.name ? ` · ${label}` : ''}`,
          pos: p.pos,
          stateText: stTxt,
          swatch: '#4ade80',
        });
      }
    }
  }

  if (filter === 'all' || filter === 'entities') {
    const ents = state.tlState?.entities || state.circuit?.entities || [];
    for (let i = 0; i < ents.length; i++) {
      const e = ents[i];
      if (!e?.pos) continue;
      const et = e.type || e.kind || 'entity';
      const sub = e.mob || e.item || e.block || e.variant || '';
      const held = e.held_item || e.allay_held_item || '';
      const pFmt = e.pos.map((v) => Number(v).toFixed(1)).join(',');
      const pInt = e.pos.map((v) => Math.floor(v)).join(',');
      const hay = `entity ${et} ${sub} ${held} ${pFmt} ${pInt} ${e.id ?? ''}`.toLowerCase();
      if (!q || hay.includes(q)) {
        const stParts = [];
        if (e.health !== undefined) stParts.push(`HP ${Number(e.health).toFixed(0)}`);
        if (held) stParts.push(`held:${held}`);
        if (e.charged) stParts.push('charged');
        if (e.mooshroom_brown) stParts.push('brown');
        if (e.count > 1) stParts.push(`x${e.count}`);
        matches.push({
          kind: 'entity',
          tag: 'ENT',
          name: sub ? `${et}: ${sub}` : et,
          pos: e.pos,
          stateText: stParts.join(' '),
          swatch: '#f59e0b',
        });
      }
    }
  }

  if (filter === 'all' || filter === 'blocks') {
    const blocks = getBlocksArray();
    for (let i = 0; i < blocks.length; i++) {
      const b = blocks[i];
      if (!b?.pos || b.type === 'air') continue;
      const label = getBlockLabel(b.type);
      const coord = b.pos.join(',');
      const hay = `${b.type} ${b.kind || ''} ${b._mc_id || ''} ${label} ${coord} ${b.pos.join(' ')}`.toLowerCase();
      if (!q || hay.includes(q)) {
        matches.push({
          kind: 'block',
          tag: 'BLK',
          name: b.kind ? `${label} (${b.kind})` : label,
          pos: b.pos,
          stateText: summarizeFinderBlockState(b),
          swatch: finderBlockSwatch(b.type),
        });
        if (matches.length >= 400) break;
      }
    }
  }

  state.finder.matches = matches;
  if (!matches.length) state.finder.index = -1;
  else if (state.finder.index < 0 || state.finder.index >= matches.length) state.finder.index = 0;

  // Highlight all matching block & port coordinates in 3D via existing BOM highlighter
  const highlightPos = [];
  const seen = new Set();
  for (let i = 0; i < matches.length && highlightPos.length < 400; i++) {
    const m = matches[i];
    const p = m.kind === 'entity'
      ? [Math.floor(m.pos[0]), Math.floor(m.pos[1]), Math.floor(m.pos[2])]
      : m.pos;
    const pk = posStr(p);
    if (!seen.has(pk)) {
      seen.add(pk);
      highlightPos.push(p);
    }
  }
  state.renderer?.setBomHighlights(q || filter !== 'all' ? highlightPos : []);
  renderFinderResults();
}

function renderFinderResults() {
  const list = $('finderResults');
  const cnt = $('finderCount');
  const matches = state.finder.matches;
  const idx = state.finder.index;
  if (cnt) {
    cnt.textContent = matches.length ? `${idx + 1} / ${matches.length}` : '0 / 0';
  }
  if (!list) return;
  if (!matches.length) {
    list.replaceChildren(hint('No matching blocks, ports, or entities.'));
    return;
  }
  const visible = matches.slice(0, 180);
  list.replaceChildren(...visible.map((m, i) => {
    const posLabel = m.kind === 'entity'
      ? m.pos.map((v) => Number(v).toFixed(1)).join(',')
      : m.pos.join(',');
    return h('button', {
      type: 'button',
      class: `finder-item${i === idx ? ' active' : ''}`,
      'data-idx': String(i),
      onclick: () => focusFinderMatch(i),
    },
    h('span', { class: 'finder-item-left' },
      h('span', { class: 'finder-swatch', style: `background:${m.swatch}` }),
      h('span', { class: 'finder-tag mono' }, m.tag),
      h('span', { class: 'finder-name' }, m.name)),
    m.stateText ? h('span', { class: 'finder-state mono' }, m.stateText) : null,
    h('span', { class: 'finder-pos mono' }, `(${posLabel})`));
  }));
}

function focusFinderMatch(idx) {
  const matches = state.finder.matches;
  if (!matches.length) return;
  const wrapped = ((idx % matches.length) + matches.length) % matches.length;
  state.finder.index = wrapped;
  const m = matches[wrapped];
  if (m.kind === 'entity') {
    state.renderer?.focusPoint([m.pos[0], m.pos[1] + 0.5, m.pos[2]]);
  } else {
    state.selectedPos = [...m.pos];
    state.renderer?.focusBlock(m.pos);
    updateInspector(m.pos, true);
  }
  renderFinderResults();
  const activeBtn = $('finderResults')?.querySelector('.finder-item.active');
  if (activeBtn) activeBtn.scrollIntoView({ block: 'nearest' });
}

function stepFinderMatch(delta) {
  if (!state.finder.matches.length) return;
  focusFinderMatch(state.finder.index + delta);
}

function openFinderModal() {
  const dlg = $('finderModal');
  if (!dlg) return;
  if (!dlg.open) dlg.showModal();
  const inp = $('finderInput');
  if (inp) {
    inp.value = state.finder.query || '';
    inp.focus();
    inp.select();
  }
  computeFinderMatches();
}

function wireFinderUi() {
  const dlg = $('finderModal');
  if (!dlg) return;
  if ($('btnCloseFinder')) $('btnCloseFinder').onclick = () => dlg.close();
  dlg.addEventListener('close', () => {
    if (!$('chkFinderKeepHighlights')?.checked) {
      state.renderer?.setBomHighlights([]);
    }
  });
  if ($('chkFinderKeepHighlights')) {
    $('chkFinderKeepHighlights').onchange = (e) => {
      state.finder.keepHighlights = !!e.target.checked;
    };
  }
  if ($('finderInput')) {
    let fTimer = 0;
    $('finderInput').oninput = (e) => {
      state.finder.query = e.target.value || '';
      clearTimeout(fTimer);
      fTimer = setTimeout(computeFinderMatches, 40);
    };
    $('finderInput').onkeydown = (e) => {
      if (e.key === 'Enter') {
        e.preventDefault();
        if (!state.finder.matches.length) computeFinderMatches();
        if (state.finder.matches.length) {
          if (e.shiftKey) stepFinderMatch(-1);
          else focusFinderMatch(state.finder.index >= 0 ? state.finder.index : 0);
        }
      } else if (e.key === 'ArrowDown') {
        e.preventDefault();
        stepFinderMatch(1);
      } else if (e.key === 'ArrowUp') {
        e.preventDefault();
        stepFinderMatch(-1);
      }
    };
  }
  if ($('btnFinderPrev')) $('btnFinderPrev').onclick = () => stepFinderMatch(-1);
  if ($('btnFinderNext')) $('btnFinderNext').onclick = () => stepFinderMatch(1);
  if ($('finderFilters')) {
    for (const btn of $('finderFilters').querySelectorAll('button')) {
      btn.onclick = () => {
        state.finder.filter = btn.dataset.filter || 'all';
        for (const b of $('finderFilters').querySelectorAll('button')) {
          b.setAttribute('aria-selected', String(b === btn));
        }
        computeFinderMatches();
      };
    }
  }
}

// --- Wave 12 & Wave 13 Live Inspector RPC Triggers ---
function callTimelineTriggerRpc(method, params = {}, okMsg = '') {
  if (state.timelineId === null || !state.engine) {
    toast('Open a circuit timeline first.');
    return null;
  }
  stopPlayback();
  try {
    const res = state.engine.call(method, { timeline_id: state.timelineId, ...params });
    const nextState = res?.state || (res && typeof res === 'object' && Array.isArray(res.blocks) ? res : null);
    if (nextState) {
      state.tlState = nextState;
      rebuildBlockIndex(state.tlState.blocks);
      ruler.reset();
      renderTimelineState(false);
      renderEntitiesList(state.tlState.entities || [], true);
      if (state.selectedPos) updateInspector(state.selectedPos, true);
    }
    if (res && res.ok === false) {
      toast(res.reason ? `Not possible: ${res.reason}` : `${method}: no matching target or no effect at this tick.`);
    } else if (okMsg) {
      toast(okMsg);
    }
    return res;
  } catch (err) {
    const msg = String(err?.message || err || '');
    if (/unknown method/i.test(msg)) {
      toast(`${method} requires a newer WASM engine build.`, 3200);
    } else {
      toast(`Trigger ${method} failed: ${msg}`, 3600);
    }
    return null;
  }
}

function ringBell(pos) {
  const res = callTimelineTriggerRpc('timeline_ring_bell', { pos }, '');
  if (!res || res.ok === false) return res;
  const n = Array.isArray(res.glowing_raiders) ? res.glowing_raiders.length : Number(res.glowing_raiders || 0);
  const when = res.reveal_in_gt ? ` in ${res.reveal_in_gt} GT` : '';
  toast(n ? `Bell rung: ${plural(n, 'raider')} will glow${when}` : 'Bell rung: no raiders in range');
  return res;
}

function setRaidActive(on) {
  const res = callTimelineTriggerRpc('timeline_set_environment', { raid_active: on }, '');
  if (!res) return;
  const echoed = res.raid_active ?? res.state?.raid_active;
  if (echoed === undefined) {
    // Older engines accept the call and ignore the field.
    state.raidActive = false;
    if ($('envRaidActive')) $('envRaidActive').checked = false;
    toast('Raid state needs a newer engine build.', 3200);
    return;
  }
  state.raidActive = !!echoed;
  // Edits that reopen the circuit start from its environment, so the raid has to be in there too.
  if (state.circuit) state.circuit.environment = { ...(state.circuit.environment || {}), raid_active: state.raidActive };
  if ($('envRaidActive')) $('envRaidActive').checked = state.raidActive;
  toast(state.raidActive ? 'Raid active' : 'Raid over');
}

function setTraderSpawning(on) {
  // Traders only look for a player, so there has to be one.
  const player_pos = playerSpot();
  const res = callTimelineTriggerRpc('timeline_set_environment', on ? { trader_spawning: true, player_pos } : { trader_spawning: false }, '');
  if (!res) return;
  state.traderSpawning = !!res.trader_spawning;
  if (state.circuit) state.circuit.environment = { ...(state.circuit.environment || {}), trader_spawning: state.traderSpawning, ...(on ? { player_pos } : {}) };
  if ($('envTraderSpawning')) $('envTraderSpawning').checked = state.traderSpawning;
  toast(state.traderSpawning ? `Traders may arrive once a day near the player at (${player_pos.map((v) => Math.floor(v)).join(', ')})` : 'No traders arrive by themselves');
}

/** Cast at the selected block, else at open water in the build, else in front of the camera. */
function castFishingRod() {
  const isWater = (b) => b?.type === 'water';
  const sel = state.selectedPos;
  const pool = sel
    ? (isWater(state.blockByPos.get(posStr(sel))) ? sel : null)
    : getBlocksArray().find((b) => isWater(b) && !state.blockByPos.has(posStr([b.pos[0], b.pos[1] + 1, b.pos[2]])))?.pos;
  const base = pool || sel || getBlocksArray()[0]?.pos || [1, 1, 1];
  const look = state.renderer?.getHorizontalLookFacing() || 'east';
  const dir = DIR_OFFSETS[look];
  const lure = Number($('fishLure')?.value || 0);
  const luck = Number($('fishLuck')?.value || 0);
  const res = callTimelineTriggerRpc('timeline_cast_fishing_rod', {
    pos: [base[0] + 0.5, base[1] + 1.5, base[2] + 0.5],
    vel: pool ? [0, 0, 0] : [dir[0] * 0.45, 0.22, dir[2] * 0.45],
    lure,
    luck_of_the_sea: luck,
  }, '');
  if (!res || res.ok === false) return;
  state.lastBobberId = res.entity_id;
  const msg = `Line cast (bobber #${res.entity_id}, Lure ${res.lure ?? lure}, Luck of the Sea ${res.luck_of_the_sea ?? luck}). Play until BITE shows, then reel in.`;
  $('fishResult').hidden = false;
  $('fishResult').textContent = msg;
  toast(`Cast toward (${fmtPos(base)})`);
}

function reelLatestBobber() {
  const bobbers = (state.tlState?.entities || []).filter(isBobber);
  const b = bobbers.find((x) => x.id === state.lastBobberId) || bobbers[bobbers.length - 1];
  if (!b) return toast('No line in the water. Cast first.');
  return reelBobberRpc(b.id);
}

// --- Anvil and grindstone card ---
const ARMOR_BASE = { helmet: 11, chestplate: 16, leggings: 15, boots: 13 };
const ARMOR_MULT = { leather: 5, chainmail: 15, iron: 15, golden: 7, diamond: 33, netherite: 37, turtle: 25 };
const TOOL_DURABILITY = { wooden: 59, stone: 131, iron: 250, golden: 32, diamond: 1561, netherite: 2031 };
const ITEM_DURABILITY = {
  bow: 384, crossbow: 465, trident: 250, mace: 500, shield: 336, elytra: 432, shears: 238, fishing_rod: 64,
  flint_and_steel: 64, brush: 64, carrot_on_a_stick: 25, warped_fungus_on_a_stick: 100, wolf_armor: 64,
};

function maxDurabilityOf(item) {
  if (ITEM_DURABILITY[item]) return ITEM_DURABILITY[item];
  const m = /^([a-z]+)_(sword|pickaxe|axe|shovel|hoe|helmet|chestplate|leggings|boots)$/.exec(item);
  if (!m) return 0;
  return ARMOR_BASE[m[2]] ? (ARMOR_MULT[m[1]] || 0) * ARMOR_BASE[m[2]] : (TOOL_DURABILITY[m[1]] || 0);
}

const ROMAN = ['', 'i', 'ii', 'iii', 'iv', 'v', 'vi', 'vii', 'viii', 'ix', 'x'];
const cleanItemId = (v) => String(v || '').trim().toLowerCase().replace(/^minecraft:/, '').replace(/\s+/g, '_');

/** "sharpness 4, Fire Aspect II" to [{ id, level }]. */
function parseEnchantText(text) {
  return String(text || '').split(/[,;\n]/).map((s) => s.trim().toLowerCase().replace(/^minecraft:/, '')).filter(Boolean).map((s) => {
    const m = /^([a-z_ ]+?)(?:[\s:]+(\d+|[ivx]+))?$/.exec(s);
    const level = !m?.[2] ? 1 : (/^\d+$/.test(m[2]) ? Number(m[2]) : ROMAN.indexOf(m[2]));
    if (!m || level < 1 || level > 255) throw new Error(`Cannot read the enchantment "${s}". Write it like "sharpness 4".`);
    return { id: m[1].trim().replace(/\s+/g, '_'), level };
  });
}

const formatEnchants = (list) => (list || []).map((x) => `${String(x.id).replace(/^minecraft:/, '').replace(/_/g, ' ')} ${x.level}`).join(', ');

function readWorkshopItem(side) {
  const val = (k) => $(`ws${side}${k}`).value.trim();
  const item = cleanItemId(val('Item'));
  if (!item) return null;
  const out = { item, count: Math.max(1, Math.min(64, Number(val('Count')) || 1)) };
  const max = maxDurabilityOf(item);
  if (max) {
    out.max_durability = max;
    out.durability = val('Dur') === '' ? max : Math.max(0, Math.min(max, Number(val('Dur')) | 0));
  }
  const enchants = parseEnchantText(val('Ench'));
  if (enchants.length) out.enchants = enchants;
  const prior = Math.max(0, Number(val('Prior')) | 0);
  if (prior) out.repair_cost = prior;
  const name = $(`ws${side}Item`).dataset.itemName;
  if (name) out.name = name;
  return out;
}

function syncWorkshopItemUi(side) {
  const max = maxDurabilityOf(cleanItemId($(`ws${side}Item`).value));
  const dur = $(`ws${side}Dur`);
  dur.disabled = !max;
  dur.placeholder = max ? String(max) : '-';
  if (!max) dur.value = '';
  else if (Number(dur.value) > max) dur.value = String(max);
}

function setWorkshopMode(mode) {
  state.workshop.mode = mode;
  setPressed($('wsModeGroup').querySelectorAll('button'), (b) => b.dataset.wsMode === mode);
  for (const el of $('workshopCard').querySelectorAll('[data-ws-only]')) el.hidden = !el.dataset.wsOnly.split(' ').includes(mode);
  $('btnWsRun').textContent = { anvil: 'Use Anvil', grindstone: 'Use Grindstone', enchant: 'Show Offers' }[mode];
  if (mode === 'enchant') $('wsShelves').placeholder = findWorkshopBlock('enchant') ? 'Count' : '15';
  showWorkshopResult(null);
}

function findWorkshopBlock(mode) {
  const ids = { anvil: ['anvil', 'chipped_anvil', 'damaged_anvil'], grindstone: ['grindstone'], enchant: ['enchanting_table'] }[mode];
  const ok = (b) => !!b && ids.includes(getEffectiveBlockId(b));
  const sel = state.selectedPos && state.blockByPos.get(posStr(state.selectedPos));
  return ok(sel) ? sel : getBlocksArray().find(ok) || null;
}

function showWorkshopResult(res) {
  const box = $('wsResult');
  const mode = state.workshop.mode;
  state.workshop.result = res?.result_item ? res : null;
  $('btnWsKeep').hidden = !state.workshop.result;
  box.hidden = !res;
  $('wsBadge').textContent = '--';
  if (!res) return;
  const name = (v) => String(v?.item || v || '').replace(/^minecraft:/, '').replace(/_/g, ' ');
  const rows = [];
  const add = (k, v) => { if (v !== undefined && v !== null && v !== '' && v !== false) rows.push(kvRow(k, String(v))); };
  let head;
  if (mode === 'anvil') {
    head = res.too_expensive ? 'Too Expensive!' : (res.result_item ? `${res.xp_level_cost} levels` : 'No result');
    add('result', res.result_item && name(res.result_item));
    add('name', res.result_name);
    add('durability', res.result_durability);
    add('enchants', formatEnchants(res.result_enchants));
    if (res.too_expensive) add('cost', `${res.xp_level_cost} levels, survival limit is 39`);
    add('next prior work', res.new_repair_cost);
    add('materials used', res.materials_used || '');
    if (!res.too_expensive && res.result_item) add('anvil', res.anvil_chipped ? `now ${name(res.anvil_block_after) || 'destroyed'}` : 'undamaged');
  } else {
    head = res.result_item ? `${res.xp_dropped || 0} XP` : 'No result';
    add('result', res.result_item && name(res.result_item));
    add('durability', res.result_durability);
    add('removed', enchantNames(res.stripped_enchants));
    add('curses kept', enchantNames(res.preserved_curses));
    add('next prior work', res.new_repair_cost);
  }
  $('wsBadge').textContent = head;
  box.dataset.tone = mode === 'anvil' && res.too_expensive ? 'fail' : '';
  box.replaceChildren(h('b', {}, head), h('dl', { class: 'kv' }, rows));
}

const enchantNames = (list) => (Array.isArray(list)
  ? list.map((x) => (typeof x === 'string' ? x.replace(/^minecraft:/, '').replace(/_/g, ' ') : formatEnchants([x]))).join(', ')
  : (list ? String(list) : ''));

/** The three offers of the enchanting table in the build, or of a table with the given number of shelves. */
function showEnchantingOffers() {
  const item = cleanItemId($('wsLeftItem').value);
  if (!item) return toast('Put an item in first.');
  const params = { item, xp_seed: Math.trunc(Number($('wsXpSeed').value) || 0) };
  const table = findWorkshopBlock('enchant');
  if ($('wsShelves').value !== '') params.bookshelves = Math.max(0, Math.min(15, Math.trunc(Number($('wsShelves').value))));
  else if (table) params.pos = [...table.pos];
  showWorkshopResult(null);
  const res = callTimelineTriggerRpc('enchanting_offers', params, '');
  if (!res) return;
  const box = $('wsResult');
  const head = `${res.bookshelves} ${res.bookshelves === 1 ? 'bookshelf' : 'bookshelves'}`;
  $('wsBadge').textContent = head;
  box.hidden = false;
  box.dataset.tone = '';
  box.replaceChildren(
    h('b', {}, `${item.replace(/_/g, ' ')}, ${head}`),
    h('dl', { class: 'kv' }, res.offers.filter((o) => o.enchants.length).map((o) => kvRow(
      `level ${o.level}`, `${formatEnchants(o.enchants)} (${o.lapis ? `${o.lapis} lapis, ` : ''}${plural(o.levels_spent, 'level')})`))),
    ...(res.offers.some((o) => o.enchants.length) ? [] : [h('p', { class: 'hint' }, 'No offers for this item.')]),
    ...(res.matches_game ? [] : [h('p', { class: 'hint' }, 'This version rolls differently: levels and odds are right, the exact picks are not.')]),
  );
}

function runWorkshop() {
  const { mode } = state.workshop;
  if (mode === 'enchant') return showEnchantingOffers();
  let left;
  let right;
  try {
    left = readWorkshopItem('Left');
    right = readWorkshopItem('Right');
  } catch (err) {
    return toast(err.message, 3600);
  }
  if (!left) return toast('Put an item in the left slot first.');
  const blk = findWorkshopBlock(mode);
  if (!blk) return toast(`Place ${mode === 'anvil' ? 'an anvil' : 'a grindstone'} in the build first.`);
  const params = { pos: [...blk.pos], left };
  if (right) params.right = right;
  if (mode === 'anvil') {
    const rename = $('wsRename').value.trim();
    if (rename) params.rename = rename;
    if (!right && !rename) return toast('Add a right item or a new name.');
    params.creative = $('wsCreative').checked;
  }
  const res = callTimelineTriggerRpc(mode === 'anvil' ? 'timeline_use_anvil' : 'timeline_use_grindstone', params, '');
  if (!res) return;
  showWorkshopResult(res);
  if (res.too_expensive) toast(`Too Expensive: ${res.xp_level_cost} levels`);
  else if (!res.result_item) toast('These items do not combine.');
}

/** Moves the result into the left slot, so the next step starts from it with its prior work cost. */
function keepWorkshopResult() {
  const res = state.workshop.result;
  if (!res) return;
  const item = cleanItemId(res.result_item?.item || res.result_item);
  const enchants = state.workshop.mode === 'anvil'
    ? res.result_enchants
    : (res.preserved_curses || []).map((c) => (typeof c === 'string' ? { id: c, level: 1 } : c));
  $('wsLeftItem').value = item;
  $('wsLeftItem').dataset.itemName = res.result_name || '';
  $('wsLeftCount').value = '1';
  $('wsLeftDur').value = res.result_durability ?? '';
  $('wsLeftEnch').value = formatEnchants(enchants);
  $('wsLeftPrior').value = String(res.new_repair_cost || 0);
  for (const k of ['Item', 'Dur', 'Ench']) $(`wsRight${k}`).value = '';
  $('wsRightCount').value = '1';
  $('wsRightPrior').value = '0';
  $('wsRename').value = '';
  syncWorkshopItemUi('Left');
  syncWorkshopItemUi('Right');
  showWorkshopResult(null);
}

function openWorkshop(mode) {
  setPanelVisible(true);
  selectTab($('tabbtn-inspector'));
  $('workshopCard').open = true;
  if (mode !== state.workshop.mode) setWorkshopMode(mode);
  $('workshopCard').scrollIntoView({ behavior: 'smooth', block: 'nearest' });
}

function wireFishingAndWorkshopUi() {
  if ($('btnCastRod')) $('btnCastRod').onclick = guard(castFishingRod);
  if ($('btnReelRod')) $('btnReelRod').onclick = guard(reelLatestBobber);
  if ($('envRaidActive')) $('envRaidActive').onchange = guard((e) => setRaidActive(e.target.checked));
  if ($('envTraderSpawning')) $('envTraderSpawning').onchange = guard((e) => setTraderSpawning(e.target.checked));
  if ($('btnSpawnTrader')) $('btnSpawnTrader').onclick = guard(spawnTraderRpc);
  if (!$('workshopCard')) return;
  for (const b of $('wsModeGroup').querySelectorAll('button')) b.onclick = () => setWorkshopMode(b.dataset.wsMode);
  for (const side of ['Left', 'Right']) {
    $(`ws${side}Item`).oninput = () => {
      $(`ws${side}Item`).dataset.itemName = '';
      syncWorkshopItemUi(side);
    };
    syncWorkshopItemUi(side);
  }
  $('btnWsRun').onclick = guard(runWorkshop);
  $('btnWsKeep').onclick = keepWorkshopResult;
  setWorkshopMode('anvil');
}

// --- Wave 19 Live Engine RPC Helpers ---
function launchLingeringRpc(opts = {}) {
  const pos = opts.pos || (state.selectedPos ? [state.selectedPos[0] + 0.5, state.selectedPos[1] + 1.2, state.selectedPos[2] + 0.5] : [2.5, 2.2, 2.5]);
  const kind = opts.kind || 'lingering_potion';
  const action = opts.action || 'throw';
  const potion = opts.potion || 'poison';
  const payload = { action, kind, pos };
  if (opts.vel) payload.vel = opts.vel;
  if (kind !== 'dragon_fireball') payload.potion = potion;
  if (opts.entity_id !== undefined) payload.entity_id = opts.entity_id;
  const msg = opts.okMsg !== undefined ? opts.okMsg : (kind === 'dragon_fireball' ? 'Launched Dragon Fireball' : `Launched lingering ${potion} potion`);
  return callTimelineTriggerRpc('timeline_launch_lingering', payload, msg);
}

function interactCauldronRpc(opts = {}) {
  const pos = opts.pos || state.selectedPos || [0, 1, 0];
  const action = opts.action || 'pour_potion';
  const payload = { pos, action };
  if (opts.potion) payload.potion = opts.potion;
  if (opts.arrow_count !== undefined) payload.arrow_count = opts.arrow_count;
  const msg = opts.okMsg !== undefined ? opts.okMsg : `Cauldron ${action.replace(/_/g, ' ')} at (${fmtPos(pos)})`;
  return callTimelineTriggerRpc('timeline_interact_cauldron', payload, msg);
}

function harvestBeehiveRpc(opts = {}) {
  const pos = opts.pos || state.selectedPos || [0, 1, 0];
  const tool = opts.tool || 'shears';
  const source = opts.source || 'player';
  const msg = opts.okMsg !== undefined ? opts.okMsg : `Harvested beehive with ${tool.replace(/_/g, ' ')} at (${fmtPos(pos)})`;
  return callTimelineTriggerRpc('timeline_harvest_beehive', { pos, tool, source }, msg);
}

function interactBookshelfRpc(opts = {}) {
  const pos = opts.pos || state.selectedPos || [0, 1, 0];
  const payload = { pos };
  if (opts.slot !== undefined) payload.slot = opts.slot;
  if (opts.book) payload.book = opts.book;
  if (opts.lectern_action) payload.lectern_action = opts.lectern_action;
  if (opts.page !== undefined) payload.page = opts.page;
  if (opts.total_pages !== undefined) payload.total_pages = opts.total_pages;
  const msg = opts.okMsg !== undefined
    ? opts.okMsg
    : (opts.lectern_action ? `Lectern ${opts.lectern_action.replace(/_/g, ' ')} at (${fmtPos(pos)})` : `Bookshelf slot ${(opts.slot ?? 0) + 1} interacted`);
  return callTimelineTriggerRpc('timeline_interact_bookshelf', payload, msg);
}

function triggerMobCombatRpc(entityId, action, extra = {}, okMsg = '') {
  const payload = { entity_id: entityId, action, ...extra };
  const msg = okMsg || `Mob #${entityId}: ${String(action || '').replace(/_/g, ' ')}`;
  return callTimelineTriggerRpc('timeline_trigger_mob_combat', payload, msg);
}

// --- Local Project Library & Auto-Restore Draft (localStorage) ---
const PROJECTS_STORAGE_KEY = 'rsenginemc_projects_v1';
const AUTOSAVE_DRAFT_KEY = 'rsenginemc_autosave_draft_v1';

function readLocalProjects() {
  try {
    const raw = localStorage.getItem(PROJECTS_STORAGE_KEY);
    const parsed = raw ? JSON.parse(raw) : [];
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

function writeLocalProjects(list) {
  try {
    localStorage.setItem(PROJECTS_STORAGE_KEY, JSON.stringify(list));
    return true;
  } catch (err) {
    toast(`Local storage full or unavailable: ${err.message}`, 3600);
    return false;
  }
}

function computeCircuitDimsLabel(circ) {
  const blks = circ?.blocks || [];
  if (!blks.length) return '0x0x0';
  let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity, minZ = Infinity, maxZ = -Infinity;
  for (let i = 0; i < blks.length; i++) {
    const p = blks[i]?.pos;
    if (!p) continue;
    if (p[0] < minX) minX = p[0]; if (p[0] > maxX) maxX = p[0];
    if (p[1] < minY) minY = p[1]; if (p[1] > maxY) maxY = p[1];
    if (p[2] < minZ) minZ = p[2]; if (p[2] > maxZ) maxZ = p[2];
  }
  if (!isFinite(minX)) return '0x0x0';
  return `${maxX - minX + 1}x${maxY - minY + 1}x${maxZ - minZ + 1}`;
}

function scheduleDraftAutosave() {
  clearTimeout(state.draftTimer);
  state.draftTimer = setTimeout(() => {
    try {
      const live = getCurrentLiveCircuit();
      if (!live || !Array.isArray(live.blocks) || !live.blocks.length) return;
      const payload = {
        version: 1,
        savedAt: Date.now(),
        name: live.name || 'untitled',
        mcVersion: state.version,
        circuit: live,
      };
      localStorage.setItem(AUTOSAVE_DRAFT_KEY, JSON.stringify(payload));
    } catch {}
  }, 2000);
}

function checkDraftRestoreBanner() {
  const banner = $('draftRestoreBanner');
  if (!banner) return;
  try {
    const raw = localStorage.getItem(AUTOSAVE_DRAFT_KEY);
    if (!raw) { banner.hidden = true; return; }
    const draft = JSON.parse(raw);
    if (!draft?.circuit?.blocks?.length) { banner.hidden = true; return; }
    const ageMin = Math.max(0, Math.round((Date.now() - Number(draft.savedAt || Date.now())) / 60000));
    const ageLbl = ageMin < 1 ? 'just now' : (ageMin < 60 ? `${ageMin}m ago` : `${Math.round(ageMin / 60)}h ago`);
    $('draftRestoreText').textContent = `Draft "${formatTemplateName(draft.name)}" (${draft.circuit.blocks.length} blk · ${ageLbl})`;
    banner.hidden = false;
    $('btnDraftRestore').onclick = guard(() => {
      banner.hidden = true;
      if (draft.mcVersion && state.allVersions.some((v) => v.version === draft.mcVersion)) {
        state.version = draft.mcVersion;
        syncVersionUi();
      }
      openFresh(draft.circuit, { templateId: null });
      toast(`Restored auto-saved draft "${formatTemplateName(draft.name)}"`);
    });
    $('btnDraftDismiss').onclick = () => {
      banner.hidden = true;
      try { localStorage.removeItem(AUTOSAVE_DRAFT_KEY); } catch {}
    };
  } catch {
    banner.hidden = true;
  }
}

function saveCurrentProject({ saveAsNew = false, explicitName = null } = {}) {
  const live = getCurrentLiveCircuit();
  if (!live) return toast('No circuit loaded.');
  const projects = readLocalProjects();
  const inputName = explicitName !== null ? explicitName : String($('projectSaveName')?.value || '').trim();
  const existingIdx = (!saveAsNew && state.activeProjectId)
    ? projects.findIndex((p) => p.id === state.activeProjectId)
    : -1;
  const fallbackName = existingIdx >= 0 ? projects[existingIdx].name : formatTemplateName(live.name || 'My Circuit');
  const name = inputName || fallbackName || 'My Circuit';
  const now = Date.now();
  const entry = {
    id: existingIdx >= 0 ? projects[existingIdx].id : `proj_${now}_${Math.random().toString(36).slice(2, 7)}`,
    name,
    updatedAt: now,
    blockCount: live.blocks?.length || 0,
    dims: computeCircuitDimsLabel(live),
    mcVersion: state.version,
    bookmarks: structuredClone(state.bookmarks || []),
    viewpoints: structuredClone(state.cameraViewpoints || []),
    circuit: { ...live, name },
  };
  if (existingIdx >= 0) projects[existingIdx] = entry;
  else projects.unshift(entry);
  if (!writeLocalProjects(projects)) return;
  state.activeProjectId = entry.id;
  try { localStorage.removeItem(AUTOSAVE_DRAFT_KEY); } catch {}
  if ($('draftRestoreBanner')) $('draftRestoreBanner').hidden = true;
  renderProjectsList();
  toast(`${existingIdx >= 0 ? 'Saved' : 'Created'} project "${name}" (${entry.blockCount} blk)`);
}

function quickSaveActiveProject() {
  const projects = readLocalProjects();
  if (state.activeProjectId && projects.some((p) => p.id === state.activeProjectId)) {
    const cur = projects.find((p) => p.id === state.activeProjectId);
    saveCurrentProject({ saveAsNew: false, explicitName: cur.name });
  } else {
    openProjectsModal();
  }
}

function renderProjectsList() {
  const listEl = $('projectsList');
  const cntEl = $('projectsCount');
  const hintEl = $('projectActiveHint');
  if (!listEl) return;
  const projects = readLocalProjects();
  if (cntEl) cntEl.textContent = `${projects.length} saved`;
  const activeProj = projects.find((p) => p.id === state.activeProjectId);
  if (hintEl) {
    hintEl.textContent = activeProj ? `Active: ${activeProj.name} (Ctrl+S quick-saves)` : 'Stored locally in browser storage (Ctrl+S)';
  }
  if (!projects.length) {
    listEl.replaceChildren(hint('No local projects saved yet. Enter a name above and click Save, or press Ctrl+S.'));
    return;
  }
  listEl.replaceChildren(...projects.map((p) => {
    const dt = new Date(p.updatedAt || Date.now());
    const dateStr = `${dt.toLocaleDateString()} ${dt.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}`;
    return h('div', { class: `proj-row${p.id === state.activeProjectId ? ' active' : ''}` },
      h('div', { class: 'proj-meta' },
        h('span', { class: 'proj-name' }, p.name || 'Untitled'),
        h('span', { class: 'proj-sub mono' }, `${p.blockCount || p.circuit?.blocks?.length || 0} blk · ${p.dims || computeCircuitDimsLabel(p.circuit)} · ${dateStr}`)),
      h('div', { class: 'proj-actions' },
        h('button', {
          type: 'button',
          class: 'sm primary',
          onclick: guard(() => {
            if (!p.circuit) return;
            state.activeProjectId = p.id;
            if (p.mcVersion && state.allVersions.some((v) => v.version === p.mcVersion)) {
              state.version = p.mcVersion;
              syncVersionUi();
            }
            openFresh(structuredClone(p.circuit), { templateId: null, bookmarks: p.bookmarks || [], viewpoints: p.viewpoints || [] });
            $('projectsModal')?.close();
            toast(`Loaded project "${p.name}"`);
          }),
        }, 'Load'),
        h('button', {
          type: 'button',
          class: 'sm',
          onclick: () => {
            const all = readLocalProjects();
            const copy = {
              ...structuredClone(p),
              id: `proj_${Date.now()}_${Math.random().toString(36).slice(2, 7)}`,
              name: `${p.name} (Copy)`,
              updatedAt: Date.now(),
            };
            all.unshift(copy);
            if (writeLocalProjects(all)) {
              renderProjectsList();
              toast(`Duplicated "${p.name}"`);
            }
          },
        }, 'Duplicate'),
        h('button', {
          type: 'button',
          class: 'sm',
          onclick: () => {
            const nextName = window.prompt('Rename project:', p.name || '');
            if (!nextName || !nextName.trim()) return;
            const all = readLocalProjects();
            const idx = all.findIndex((x) => x.id === p.id);
            if (idx >= 0) {
              all[idx].name = nextName.trim();
              if (all[idx].circuit) all[idx].circuit.name = nextName.trim();
              all[idx].updatedAt = Date.now();
              if (writeLocalProjects(all)) {
                renderProjectsList();
                toast(`Renamed to "${nextName.trim()}"`);
              }
            }
          },
        }, 'Rename'),
        h('button', {
          type: 'button',
          class: 'sm',
          onclick: () => {
            const all = readLocalProjects().filter((x) => x.id !== p.id);
            if (state.activeProjectId === p.id) state.activeProjectId = null;
            if (writeLocalProjects(all)) {
              renderProjectsList();
              toast(`Deleted "${p.name}"`);
            }
          },
        }, 'Delete')));
  }));
}

function openProjectsModal() {
  const dlg = $('projectsModal');
  if (!dlg) return;
  const projects = readLocalProjects();
  const activeProj = projects.find((p) => p.id === state.activeProjectId);
  if ($('projectSaveName')) {
    $('projectSaveName').value = activeProj ? activeProj.name : formatTemplateName(state.circuit?.name || 'My Circuit');
  }
  renderProjectsList();
  if (!dlg.open) dlg.showModal();
  $('projectSaveName')?.focus();
  $('projectSaveName')?.select();
}

function wireProjectsUi() {
  const dlg = $('projectsModal');
  if (!dlg) return;
  if ($('btnCloseProjects')) $('btnCloseProjects').onclick = () => dlg.close();
  if ($('btnProjectSave')) $('btnProjectSave').onclick = guard(() => saveCurrentProject({ saveAsNew: false }));
  if ($('btnProjectSaveAs')) $('btnProjectSaveAs').onclick = guard(() => saveCurrentProject({ saveAsNew: true }));
  if ($('projectSaveName')) {
    $('projectSaveName').onkeydown = (e) => {
      if (e.key === 'Enter') {
        e.preventDefault();
        guard(() => saveCurrentProject({ saveAsNew: false }))();
      }
    };
  }
  if ($('btnProjectsExportAll')) {
    $('btnProjectsExportAll').onclick = () => {
      const all = readLocalProjects();
      const blob = new Blob([JSON.stringify({ format: 'rsenginemc_projects_v1', exportedAt: Date.now(), projects: all }, null, 2)], { type: 'application/json' });
      downloadBlob(blob, 'rsenginemc_projects.json');
      toast(`Exported ${plural(all.length, 'project')} to JSON`);
    };
  }
  if ($('btnProjectsImportAll')) {
    $('btnProjectsImportAll').onclick = () => $('projectsImportInput')?.click();
  }
  if ($('projectsImportInput')) {
    $('projectsImportInput').onchange = async (e) => {
      const f = e.target.files?.[0];
      e.target.value = '';
      if (!f) return;
      try {
        const parsed = JSON.parse(await f.text());
        const incoming = Array.isArray(parsed) ? parsed : (Array.isArray(parsed?.projects) ? parsed.projects : []);
        if (!incoming.length) return toast('No valid projects found in JSON.');
        const cur = readLocalProjects();
        const ids = new Set(cur.map((p) => p.id));
        let added = 0;
        for (const item of incoming) {
          if (!item?.circuit?.blocks) continue;
          const id = (item.id && !ids.has(item.id)) ? item.id : `proj_${Date.now()}_${Math.random().toString(36).slice(2, 7)}`;
          ids.add(id);
          cur.unshift({
            id,
            name: String(item.name || item.circuit.name || 'Imported Project'),
            updatedAt: Number(item.updatedAt || Date.now()),
            blockCount: item.circuit.blocks.length,
            dims: item.dims || computeCircuitDimsLabel(item.circuit),
            mcVersion: item.mcVersion || state.version,
            circuit: item.circuit,
          });
          added++;
        }
        if (writeLocalProjects(cur)) {
          renderProjectsList();
          toast(`Imported ${plural(added, 'project')}`);
        }
      } catch (err) {
        toast(`Import projects JSON failed: ${err.message}`, 3600);
      }
    };
  }
}

// --- Live Simulation Profiler & Sub-Tick Phase Telemetry Card ---
function recordProfilerMspt(mspt) {
  const p = state.profiler;
  const val = Math.max(0, Number(mspt) || 0);
  p.msptSamples.push(val);
  if (p.msptSamples.length > 60) p.msptSamples.shift();
  const rs = state.renderer?.getRenderStats ? state.renderer.getRenderStats() : { calls: 0 };
  p.drawCallSamples.push(Math.max(0, Number(rs?.calls) || 0));
  if (p.drawCallSamples.length > 60) p.drawCallSamples.shift();
  const entCount = Array.isArray(state.tlState?.entities) ? state.tlState.entities.length : 0;
  p.entitySamples.push(entCount);
  if (p.entitySamples.length > 60) p.entitySamples.shift();
  if (val > p.peakMspt) p.peakMspt = val;
}

function recordProfilerPhases(gt, evs) {
  const p = state.profiler;
  if (gt === p.lastPhaseGt) return;
  p.lastPhaseGt = gt;
  if (!Array.isArray(evs)) return;
  for (let i = 0; i < evs.length; i++) {
    const ph = Math.max(0, Math.min(5, Number(evs[i]?.phase ?? 0) | 0));
    p.phaseCounts[ph]++;
  }
}

function resetSimProfiler(silent = false) {
  const p = state.profiler;
  p.msptSamples.length = 0;
  p.drawCallSamples.length = 0;
  p.entitySamples.length = 0;
  p.peakMspt = 0;
  p.phaseCounts = [0, 0, 0, 0, 0, 0];
  p.lastPhaseGt = -1;
  if (!silent) {
    state.activityCounts.clear();
    if (state.heatmapMode === 'activity') refreshHeatmapOverlay();
    toast('Reset simulation profiler stats');
  }
  refreshSimProfilerUi(true);
}

function drawProfilerSparkline(rs) {
  const canvas = $('profSparkCanvas');
  if (!canvas) return;
  const w = Math.max(120, Math.round(canvas.clientWidth || 280));
  const hgt = Math.max(48, Math.round(canvas.clientHeight || 68));
  const dpr = window.devicePixelRatio || 1;
  const pw = Math.round(w * dpr);
  const ph = Math.round(hgt * dpr);
  if (canvas.width !== pw || canvas.height !== ph) {
    canvas.width = pw;
    canvas.height = ph;
  }
  const ctx = canvas.getContext('2d');
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

  const isLight = document.documentElement.dataset.theme === 'light';
  const bg = isLight ? '#f4f6fa' : '#0b0e14';
  const grid = isLight ? '#dfe4ee' : '#1b202c';
  const dimTxt = isLight ? '#4b5565' : '#8a94a6';
  ctx.fillStyle = bg;
  ctx.fillRect(0, 0, w, hgt);

  const padL = 4;
  const padR = 4;
  const padT = 5;
  const padB = 5;
  const plotW = Math.max(10, w - padL - padR);
  const plotH = Math.max(10, hgt - padT - padB);

  // Subtle horizontal grid lines
  ctx.strokeStyle = grid;
  ctx.lineWidth = 1;
  for (let i = 1; i <= 3; i++) {
    const gy = Math.floor(padT + (plotH * i) / 4) + 0.5;
    ctx.beginPath(); ctx.moveTo(padL, gy); ctx.lineTo(w - padR, gy); ctx.stroke();
  }

  const p = state.profiler;
  const msArr = p.msptSamples;
  const dcArr = p.drawCallSamples;
  const entArr = p.entitySamples;
  const n = msArr.length;

  let maxMs = 55;
  for (let i = 0; i < n; i++) if (msArr[i] * 1.15 > maxMs) maxMs = msArr[i] * 1.15;

  // 50ms tick budget reference line (dashed red)
  const y50 = padT + plotH * (1 - Math.min(1, 50 / maxMs));
  ctx.save();
  ctx.strokeStyle = 'rgba(239, 68, 68, 0.72)';
  ctx.lineWidth = 1;
  ctx.setLineDash([3, 3]);
  ctx.beginPath();
  ctx.moveTo(padL, y50);
  ctx.lineTo(w - padR, y50);
  ctx.stroke();
  ctx.setLineDash([]);
  ctx.fillStyle = 'rgba(239, 68, 68, 0.85)';
  ctx.font = "9px 'JetBrains Mono', ui-monospace, monospace";
  ctx.textAlign = 'left';
  ctx.textBaseline = 'top';
  ctx.fillText('50ms', padL + 2, Math.max(1, y50 - 9));
  ctx.restore();

  if (n === 0) {
    ctx.fillStyle = dimTxt;
    ctx.font = "9.5px 'JetBrains Mono', ui-monospace, monospace";
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    const curDc = rs?.calls ?? 0;
    const curEnt = Array.isArray(state.tlState?.entities) ? state.tlState.entities.length : 0;
    ctx.fillText(`Step or play to sample 60-tick telemetry · DC ${curDc} · ENT ${curEnt}`, w / 2, hgt / 2 + 4);
    return;
  }

  let maxRight = 16;
  for (let i = 0; i < dcArr.length; i++) if (dcArr[i] * 1.15 > maxRight) maxRight = dcArr[i] * 1.15;
  for (let i = 0; i < entArr.length; i++) if (entArr[i] * 1.15 > maxRight) maxRight = entArr[i] * 1.15;

  const xFor = (idx, total) => {
    const slots = Math.max(1, 59);
    const offset = Math.max(0, 60 - total);
    return padL + ((offset + idx) / slots) * plotW;
  };

  // MSPT area + crisp cyan stroke (#38bdf8)
  ctx.beginPath();
  for (let i = 0; i < n; i++) {
    const x = xFor(i, n);
    const y = padT + plotH * (1 - Math.min(1, msArr[i] / maxMs));
    if (i === 0) ctx.moveTo(x, y);
    else ctx.lineTo(x, y);
  }
  ctx.strokeStyle = '#38bdf8';
  ctx.lineWidth = 1.5;
  ctx.stroke();
  ctx.lineTo(xFor(n - 1, n), padT + plotH);
  ctx.lineTo(xFor(0, n), padT + plotH);
  ctx.closePath();
  ctx.fillStyle = 'rgba(56, 189, 248, 0.14)';
  ctx.fill();

  // Draw calls polyline (#f59e0b)
  if (dcArr.length) {
    ctx.beginPath();
    for (let i = 0; i < dcArr.length; i++) {
      const x = xFor(i, dcArr.length);
      const y = padT + plotH * (1 - Math.min(1, dcArr[i] / maxRight));
      if (i === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    ctx.strokeStyle = '#f59e0b';
    ctx.lineWidth = 1.25;
    ctx.stroke();
  }

  // Entity count polyline (#a78bfa)
  if (entArr.length) {
    ctx.beginPath();
    for (let i = 0; i < entArr.length; i++) {
      const x = xFor(i, entArr.length);
      const y = padT + plotH * (1 - Math.min(1, entArr[i] / maxRight));
      if (i === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    ctx.strokeStyle = '#a78bfa';
    ctx.lineWidth = 1.25;
    ctx.stroke();
  }

  // Live latest readout top-right
  const lastMs = msArr[n - 1] ?? 0;
  const lastDc = dcArr[dcArr.length - 1] ?? (rs?.calls ?? 0);
  const lastEnt = entArr[entArr.length - 1] ?? 0;
  ctx.fillStyle = dimTxt;
  ctx.font = "9px 'JetBrains Mono', ui-monospace, monospace";
  ctx.textAlign = 'right';
  ctx.textBaseline = 'top';
  ctx.fillText(`${lastMs.toFixed(1)}ms · ${lastDc}DC · ${lastEnt}E`, w - padR - 2, 2);
}

function refreshSimProfilerUi(force = false) {
  const card = $('simProfilerCard');
  if (!card) return;
  const now = performance.now();
  const p = state.profiler;
  const samples = p.msptSamples;
  const avg = samples.length ? samples.reduce((a, b) => a + b, 0) / samples.length : 0;
  if ($('profMsptBadge')) $('profMsptBadge').textContent = `${avg.toFixed(2)} ms`;
  if (!card.open && !force) return;
  if (!force && now - p.lastUiMs < 140) return;
  p.lastUiMs = now;

  const pct = Math.min(100, (avg / 50) * 100);
  if ($('profBudgetText')) $('profBudgetText').textContent = `${avg.toFixed(2)} / 50 ms (${((avg / 50) * 100).toFixed(1)}%)`;
  const fill = $('profBudgetFill');
  if (fill) {
    fill.style.width = `${pct.toFixed(1)}%`;
    fill.classList.toggle('warn', avg >= 35 && avg < 50);
    fill.classList.toggle('over', avg >= 50);
  }

  const rs = state.renderer?.getRenderStats ? state.renderer.getRenderStats() : { calls: 0, triangles: 0, fps: 0 };
  if ($('profDrawCalls')) $('profDrawCalls').textContent = String(rs.calls);
  if ($('profTriangles')) $('profTriangles').textContent = rs.triangles >= 1000 ? `${(rs.triangles / 1000).toFixed(1)}k` : String(rs.triangles);
  if ($('profFps')) $('profFps').textContent = String(rs.fps);
  if ($('profPeakMspt')) $('profPeakMspt').textContent = `${p.peakMspt.toFixed(2)}`;
  drawProfilerSparkline(rs);

  // Stacked P0-P5 sub-tick phase bar
  const phaseNames = ['P0 In', 'P1 Tile', 'P2 BlkEv', 'P3 BE', 'P4 Phys', 'P5 Inst'];
  const phaseColors = ['var(--phase-0)', 'var(--phase-1)', 'var(--phase-2)', 'var(--phase-3)', 'var(--phase-4)', 'var(--phase-5)'];
  const totalEv = p.phaseCounts.reduce((a, b) => a + b, 0);
  if ($('profPhaseTotal')) $('profPhaseTotal').textContent = plural(totalEv, 'event');
  const bar = $('profPhaseBar');
  const leg = $('profPhaseLegend');
  if (bar && leg) {
    if (totalEv <= 0) {
      bar.replaceChildren();
      leg.replaceChildren(h('span', { class: 'dim' }, 'No sub-tick events sampled yet'));
    } else {
      const segs = [];
      const chips = [];
      for (let i = 0; i < 6; i++) {
        const cnt = p.phaseCounts[i];
        if (!cnt) continue;
        const share = (cnt / totalEv) * 100;
        segs.push(h('div', {
          class: `prof-phase-seg p${i}`,
          style: `width:${share.toFixed(1)}%`,
          title: `${phaseNames[i]}: ${cnt} (${share.toFixed(0)}%)`,
        }));
        chips.push(h('span', { class: 'prof-phase-chip' },
          h('i', { style: `background:${phaseColors[i]}` }),
          `${phaseNames[i]}:${cnt}`));
      }
      bar.replaceChildren(...segs);
      leg.replaceChildren(...chips);
    }
  }

  // Top-5 Hot Coordinates with [Focus] and [Trace]
  const hotEl = $('profHotList');
  if (hotEl) {
    const all = Array.from(state.activityCounts.values()).sort((a, b) => b.count - a.count).slice(0, 5);
    if (!all.length) {
      hotEl.replaceChildren(hint('Step or play simulation to profile hot coordinates.'));
    } else {
      hotEl.replaceChildren(...all.map((r, idx) => h('div', { class: 'prof-hot-row' },
        h('div', { class: 'prof-hot-info' },
          h('span', { class: 'mono' }, `#${idx + 1} (${fmtPos(r.pos)}) · ${r.count}x`),
          h('span', { class: 'dim' }, getBlockLabel(r.type || 'block'))),
        h('div', { class: 'prof-hot-actions' },
          h('button', {
            type: 'button',
            class: 'sm',
            onclick: () => { state.renderer?.focusBlock(r.pos); updateInspector(r.pos, true); },
          }, 'Focus'),
          h('button', {
            type: 'button',
            class: 'sm',
            onclick: guard(() => { state.renderer?.focusBlock(r.pos); traceCausalAt(r.pos); }),
          }, 'Trace')))));
    }
  }
}

function wireSimProfilerUi() {
  const card = $('simProfilerCard');
  if (!card) return;
  card.addEventListener('toggle', () => {
    if (card.open) refreshSimProfilerUi(true);
  });
  if ($('btnProfReset')) {
    $('btnProfReset').onclick = (e) => {
      e.preventDefault();
      e.stopPropagation();
      resetSimProfiler(false);
    };
  }
  const profTimer = setInterval(() => {
    if (card.open && isInspectorVisible()) {
      if (state.playing && state.timelineId !== null && state.engine && state.tlState) {
        const gt = state.tlState.gt | 0;
        if (gt !== state.profiler.lastPhaseGt) {
          try {
            const evs = state.engine.call('timeline_subticks', { timeline_id: state.timelineId, gt });
            recordProfilerPhases(gt, evs);
          } catch {}
        }
      }
      refreshSimProfilerUi(true);
    }
  }, 600);
  pageCleanups.push(() => clearInterval(profTimer));
}

// --- Interactive Comparator & Signal-Strength CAD Calculator ---
const SSCALC_SLOTS = {
  chest: 27,
  hopper: 5,
  dropper: 9,
  furnace: 3,
};

function computeExactContainerSsInfo(container, targetSS, stackSize) {
  const ss = Math.max(0, Math.min(15, targetSS | 0));
  if (container === 'crafter') {
    const slots = Math.min(9, ss);
    return {
      clampedSs: slots,
      text: ss > 9 ? `Max SS 9 · ${slots}/9 occupied or locked slots` : `${slots}/9 occupied or locked slots => SS ${slots}`,
    };
  }
  if (container === 'composter') {
    const lvl = Math.min(8, ss);
    return {
      clampedSs: lvl,
      text: ss > 8 ? `Max SS 8 · Composter level 8 (ready)` : `Composter level ${lvl} / 8 => SS ${lvl}`,
    };
  }
  if (container === 'lectern') {
    if (ss === 0) return { clampedSs: 0, text: 'No book placed => SS 0' };
    return { clampedSs: ss, text: `15-page book on Page ${ss} / 15 => SS ${ss}` };
  }
  if (container === 'chiseled_bookshelf') {
    const slot = Math.min(6, ss);
    return {
      clampedSs: slot,
      text: slot === 0 ? 'No book interacted => SS 0' : `Last interacted slot #${slot} (max SS 6) => SS ${slot}`,
    };
  }
  const S = SSCALC_SLOTS[container] || 27;
  const ms = (stackSize === 1 || stackSize === 16) ? stackSize : 64;
  if (ss <= 0) return { clampedSs: 0, text: `0 items (${S} slots, stack ${ms}) => SS 0` };
  const minItems = ss === 1 ? 1 : Math.ceil(((ss - 1) * S * ms) / 14);
  const fullStacks = Math.floor(minItems / ms);
  const rem = minItems % ms;
  const breakdown = ms === 1
    ? `${minItems} unstackable${minItems === 1 ? '' : 's'}`
    : (fullStacks > 0 ? `${fullStacks}×${ms}${rem > 0 ? ` + ${rem}` : ''}` : `${rem}`);
  return {
    clampedSs: ss,
    text: `${minItems} items (${breakdown}) in ${S} slots => SS ${ss}`,
  };
}

function refreshSsCalcUi() {
  const c = state.ssCalc;
  const out = c.mode === 'subtract'
    ? Math.max(0, c.rear - c.side)
    : (c.rear >= c.side ? c.rear : 0);
  if ($('ssCalcOutBadge')) $('ssCalcOutBadge').textContent = `SS ${out}`;
  if ($('ssCalcRearVal')) $('ssCalcRearVal').textContent = String(c.rear);
  if ($('ssCalcSideVal')) $('ssCalcSideVal').textContent = String(c.side);
  if ($('ssCalcFormula')) {
    $('ssCalcFormula').textContent = c.mode === 'subtract'
      ? `Subtract: max(0, A(${c.rear}) - B(${c.side})) => SS ${out}`
      : `Compare: A(${c.rear}) >= B(${c.side}) ? A : 0 => SS ${out}`;
  }
  const bar = $('ssCalcBar');
  if (bar) {
    const segs = [];
    for (let i = 0; i <= 15; i++) {
      const cls = i === out && out > 0 ? 'sscalc-seg peak' : (i > 0 && i <= out ? 'sscalc-seg on' : 'sscalc-seg');
      segs.push(h('span', { class: cls, title: `SS ${i}` }, String(i)));
    }
    bar.replaceChildren(...segs);
  }
  if ($('ssCalcTargetVal')) $('ssCalcTargetVal').textContent = String(c.target);
  const info = computeExactContainerSsInfo(c.container, c.target, c.stackSize);
  if ($('ssCalcResult')) $('ssCalcResult').textContent = info.text;
}

function wireSsCalcUi() {
  const rear = $('ssCalcRear');
  const side = $('ssCalcSide');
  const tgt = $('ssCalcTarget');
  const cont = $('ssCalcContainer');
  if (rear) rear.oninput = (e) => { state.ssCalc.rear = Number(e.target.value) | 0; refreshSsCalcUi(); };
  if (side) side.oninput = (e) => { state.ssCalc.side = Number(e.target.value) | 0; refreshSsCalcUi(); };
  if (tgt) tgt.oninput = (e) => { state.ssCalc.target = Number(e.target.value) | 0; refreshSsCalcUi(); };
  if (cont) cont.onchange = (e) => { state.ssCalc.container = e.target.value; refreshSsCalcUi(); };
  if ($('ssCalcModeGroup')) {
    const btns = $('ssCalcModeGroup').querySelectorAll('button');
    for (const btn of btns) {
      btn.onclick = () => {
        state.ssCalc.mode = btn.dataset.mode === 'subtract' ? 'subtract' : 'compare';
        setPressed(btns, (b) => b === btn);
        refreshSsCalcUi();
      };
    }
  }
  if ($('ssCalcStackGroup')) {
    const btns = $('ssCalcStackGroup').querySelectorAll('button');
    for (const btn of btns) {
      btn.onclick = () => {
        state.ssCalc.stackSize = Number(btn.dataset.stack) || 64;
        setPressed(btns, (b) => b === btn);
        refreshSsCalcUi();
      };
    }
  }
  if ($('btnSsCalcApply')) {
    $('btnSsCalcApply').onclick = guard(() => {
      autoFillSelectedContainerForSS(state.ssCalc.target, state.ssCalc.stackSize);
    });
  }
  refreshSsCalcUi();
}

// --- A/B Engineering Compare Drawer ---
function computeCircuitEngineeringMetrics(circ) {
  const blocks = (circ?.blocks || []).filter((b) => b?.pos && b.type !== 'air');
  if (!blocks.length) {
    return { w: 0, h: 0, l: 0, volume: 0, totalBlocks: 0, uniqueTypes: 0, drcWarnings: 0, version: circ?.version || state.version };
  }
  let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity, minZ = Infinity, maxZ = -Infinity;
  const types = new Set();
  let drcWarnings = 0;
  const byPos = new Map();
  for (let i = 0; i < blocks.length; i++) {
    const b = blocks[i];
    const [x, y, z] = b.pos;
    if (x < minX) minX = x; if (x > maxX) maxX = x;
    if (y < minY) minY = y; if (y > maxY) maxY = y;
    if (z < minZ) minZ = z; if (z > maxZ) maxZ = z;
    types.add(b.kind || b.type);
    byPos.set(posStr(b.pos), b);
  }
  // Lightweight structural DRC check (floating dust/repeaters/comparators/torches without support)
  for (let i = 0; i < blocks.length; i++) {
    const b = blocks[i];
    if (b.type === 'dust' || b.type === 'repeater' || b.type === 'comparator') {
      const below = byPos.get(posStr([b.pos[0], b.pos[1] - 1, b.pos[2]]));
      if (!below) drcWarnings++;
    }
  }
  if (state.engine && blocks.length <= 2500) {
    try {
      const rep = state.engine.call('analyze_world_logic', { circuit: circ, version: circ.version || state.version });
      if (Array.isArray(rep?.warnings)) drcWarnings += rep.warnings.length;
    } catch {}
  }
  const w = maxX - minX + 1, hDim = maxY - minY + 1, l = maxZ - minZ + 1;
  return {
    w, h: hDim, l,
    volume: w * hDim * l,
    totalBlocks: blocks.length,
    uniqueTypes: types.size,
    drcWarnings,
    version: VERSION_LABELS[circ?.version || state.version] || (circ?.version || state.version),
  };
}

function renderAbCompareGrid() {
  const grid = $('abCompareGrid');
  const toggleBtn = $('btnAbToggle3d');
  if (toggleBtn) toggleBtn.setAttribute('aria-pressed', String(!!state.abCompare.overlayVisible));
  if (!grid) return;
  const { circuitA, circuitB, labelA, labelB } = state.abCompare;
  if (!circuitA || !circuitB) {
    grid.hidden = true;
    grid.replaceChildren();
    return;
  }
  const mA = computeCircuitEngineeringMetrics(circuitA);
  const mB = computeCircuitEngineeringMetrics(circuitB);
  const fmtDelta = (d, lowerBetter = true) => {
    if (d === 0) return h('td', { class: 'mono ab-delta-zero' }, '0');
    const sign = d > 0 ? `+${d}` : String(d);
    const good = lowerBetter ? d < 0 : d > 0;
    return h('td', { class: `mono ${good ? 'ab-delta-pos' : 'ab-delta-neg'}` }, sign);
  };
  const table = h('table', { class: 'ab-table' },
    h('thead', {}, h('tr', {},
      h('th', {}, 'Metric'),
      h('th', { title: labelA }, 'A'),
      h('th', { title: labelB }, 'B'),
      h('th', {}, 'Delta'))),
    h('tbody', {},
      h('tr', {},
        h('td', {}, 'Volume'),
        h('td', { class: 'mono' }, `${mA.volume} (${mA.w}x${mA.h}x${mA.l})`),
        h('td', { class: 'mono' }, `${mB.volume} (${mB.w}x${mB.h}x${mB.l})`),
        fmtDelta(mB.volume - mA.volume, true)),
      h('tr', {},
        h('td', {}, 'BOM Blocks'),
        h('td', { class: 'mono' }, `${mA.totalBlocks} (${mA.uniqueTypes}t)`),
        h('td', { class: 'mono' }, `${mB.totalBlocks} (${mB.uniqueTypes}t)`),
        fmtDelta(mB.totalBlocks - mA.totalBlocks, true)),
      h('tr', {},
        h('td', {}, 'DRC Issues'),
        h('td', { class: 'mono' }, String(mA.drcWarnings)),
        h('td', { class: 'mono' }, String(mB.drcWarnings)),
        fmtDelta(mB.drcWarnings - mA.drcWarnings, true)),
      h('tr', {},
        h('td', {}, 'Version'),
        h('td', { class: 'mono' }, mA.version.replace(/^Java /, 'J')),
        h('td', { class: 'mono' }, mB.version.replace(/^Java /, 'J')),
        h('td', { class: 'mono ab-delta-zero' }, mA.version === mB.version ? 'Same' : 'Diff'))));
  grid.replaceChildren(table);
  grid.hidden = false;
}

function swapAbCompare() {
  const ab = state.abCompare;
  if (!ab.circuitA || !ab.circuitB) return toast('Snapshot Build A or compare a file first.');
  const tmpA = ab.circuitA;
  const tmpLbl = ab.labelA;
  ab.circuitA = ab.circuitB;
  ab.labelA = ab.labelB;
  ab.circuitB = tmpA;
  ab.labelB = tmpLbl;
  applySchematicDiff(ab.circuitA, ab.circuitB, `${ab.labelA} -> ${ab.labelB}`);
  toast('Swapped A/B compare baseline');
}

function toggleAbDiff3d() {
  state.abCompare.overlayVisible = !state.abCompare.overlayVisible;
  syncSchematicDiffOverlay();
  renderAbCompareGrid();
  toast(state.abCompare.overlayVisible ? '3D Diff overlay visible' : '3D Diff overlay hidden');
}

// --- Wave 14: Interactive 3-Axis (X / Y / Z) Cross-Section Cutaway HUD ---
function applySliceHudToXray(updateRenderer = true) {
  const s = state.sliceHud;
  const xr = {};
  for (const ax of ['x', 'y', 'z']) {
    const cap = ax.toUpperCase();
    const val = s.cut[ax];
    const [bMin, bMax] = s.bounds[ax] || [0, 10];
    if (val === null || val === undefined) {
      xr[`min${cap}`] = -Infinity;
      xr[`max${cap}`] = Infinity;
    } else if (s.flip[ax]) {
      xr[`min${cap}`] = val <= bMin ? -Infinity : val;
      xr[`max${cap}`] = Infinity;
    } else {
      xr[`min${cap}`] = -Infinity;
      xr[`max${cap}`] = val >= bMax ? Infinity : val;
    }
  }
  // Keep Camera tab Y-sliders synchronized with Y cutaway
  if ($('cutMinY') && $('cutMaxY')) {
    const [yMin, yMax] = s.bounds.y || [0, 10];
    const cMin = Number.isFinite(xr.minY) ? xr.minY : yMin;
    const cMax = Number.isFinite(xr.maxY) ? xr.maxY : Number($('cutMaxY').max);
    $('cutMinY').value = String(cMin);
    $('cutMaxY').value = String(cMax);
    if ($('cutMinYVal')) $('cutMinYVal').textContent = String(cMin);
    if ($('cutMaxYVal')) $('cutMaxYVal').textContent = Number.isFinite(xr.maxY) ? String(xr.maxY) : 'All';
  }
  if (updateRenderer) {
    state.renderer?.setXray(xr);
  } else if (state.renderer?.xray) {
    Object.assign(state.renderer.xray, xr);
  }
}

function syncSliceHudUi() {
  const hud = $('sliceHud');
  const s = state.sliceHud;
  const ax = s.axis || 'y';
  const [bMin, bMax] = s.bounds[ax] || [0, 10];
  const flipped = !!s.flip[ax];
  const cutVal = s.cut[ax];
  const sliderVal = cutVal !== null && cutVal !== undefined ? cutVal : (flipped ? bMin : bMax);

  if (hud) hud.hidden = !s.open;
  document.body.classList.toggle('slice-hud-open', !!s.open);
  if ($('btnSliceHud')) $('btnSliceHud').setAttribute('aria-pressed', String(!!s.open));
  if ($('sliceAxisGroup')) {
    for (const btn of $('sliceAxisGroup').querySelectorAll('button')) {
      btn.setAttribute('aria-pressed', String(btn.dataset.sliceAxis === ax));
    }
  }
  const range = $('sliceHudRange');
  if (range) {
    range.min = String(bMin);
    range.max = String(bMax);
    range.value = String(Math.max(bMin, Math.min(bMax, sliderVal)));
  }
  const out = $('sliceHudVal');
  if (out) {
    if (cutVal === null || cutVal === undefined) {
      out.textContent = `${ax.toUpperCase()}: All`;
    } else {
      out.textContent = `${ax.toUpperCase()}${flipped ? '>=' : '<='}${cutVal}`;
    }
  }
  const flipBtn = $('btnSliceFlip');
  if (flipBtn) {
    flipBtn.setAttribute('aria-pressed', String(flipped));
    flipBtn.textContent = flipped ? 'Flip (Min)' : 'Flip';
  }
}

function resetSliceHud(silent = false) {
  state.sliceHud.cut = { x: null, y: null, z: null };
  state.sliceHud.flip = { x: false, y: false, z: false };
  state.renderer?.setSlicePlanePreview?.({ visible: false });
  applySliceHudToXray(true);
  syncSliceHudUi();
  if (!silent) toast('Reset X / Y / Z cross-section cutaway');
}

function toggleSliceHud(force) {
  const next = typeof force === 'boolean' ? force : !state.sliceHud.open;
  state.sliceHud.open = next;
  if (!next) {
    state.renderer?.setSlicePlanePreview?.({ visible: false });
  }
  syncSliceHudUi();
  return next;
}

function wireSliceHudUi() {
  if ($('btnSliceHud')) $('btnSliceHud').onclick = () => toggleSliceHud();
  if ($('btnSliceClose')) $('btnSliceClose').onclick = () => toggleSliceHud(false);
  if ($('btnSliceReset')) $('btnSliceReset').onclick = () => resetSliceHud(false);
  if ($('sliceAxisGroup')) {
    for (const btn of $('sliceAxisGroup').querySelectorAll('button')) {
      btn.onclick = () => {
        const ax = btn.dataset.sliceAxis;
        if (ax === 'x' || ax === 'y' || ax === 'z') {
          state.sliceHud.axis = ax;
          state.renderer?.setSlicePlanePreview?.({ visible: false });
          syncSliceHudUi();
        }
      };
    }
  }
  if ($('btnSliceFlip')) {
    $('btnSliceFlip').onclick = () => {
      const ax = state.sliceHud.axis || 'y';
      const [bMin, bMax] = state.sliceHud.bounds[ax] || [0, 10];
      state.sliceHud.flip[ax] = !state.sliceHud.flip[ax];
      if (state.sliceHud.cut[ax] === null) {
        state.sliceHud.cut[ax] = Math.round((bMin + bMax) * 0.5);
      }
      applySliceHudToXray(true);
      syncSliceHudUi();
    };
  }
  const range = $('sliceHudRange');
  if (range) {
    let sliceRaf = 0;
    const commitRange = (showPreview) => {
      const ax = state.sliceHud.axis || 'y';
      const [bMin, bMax] = state.sliceHud.bounds[ax] || [0, 10];
      const flipped = !!state.sliceHud.flip[ax];
      const v = Number(range.value);
      const isUnbounded = (!flipped && v >= bMax) || (flipped && v <= bMin);
      state.sliceHud.cut[ax] = isUnbounded ? null : v;
      syncSliceHudUi();
      applySliceHudToXray(true);
      state.renderer?.setSlicePlanePreview?.({
        axis: ax,
        value: v,
        flip: flipped,
        visible: showPreview && !isUnbounded,
      });
    };
    range.oninput = () => {
      if (!sliceRaf) {
        sliceRaf = requestAnimationFrame(() => {
          sliceRaf = 0;
          commitRange(true);
        });
      }
    };
    const hidePreview = () => {
      if (sliceRaf) { cancelAnimationFrame(sliceRaf); sliceRaf = 0; commitRange(false); }
      state.renderer?.setSlicePlanePreview?.({ visible: false });
    };
    range.addEventListener('pointerup', hidePreview);
    range.addEventListener('change', hidePreview);
    range.addEventListener('blur', hidePreview);
  }
}

// --- Wave 14: A/B Diff Minimal .mcfunction Patch Exporter ---
const PATCH_DEPENDENT_TYPES = new Set([
  'dust', 'torch', 'repeater', 'comparator', 'lever', 'button', 'rail',
  'powered_rail', 'detector_rail', 'activator_rail', 'tripwire', 'tripwire_hook',
  'oak_pressure_plate', 'stone_pressure_plate', 'light_weighted_pressure_plate',
  'heavy_weighted_pressure_plate', 'pressure_plate', 'carpet', 'redstone_wire',
  'sign', 'wall_sign', 'hanging_sign', 'banner', 'wall_banner', 'flower', 'sapling',
  'ladder', 'vine', 'snow', 'amethyst_cluster', 'pointed_dripstone', 'candle',
]);

function exportAbDiffPatchMcfunction() {
  let diff = state.schematicDiff;
  if (!diff) {
    const baseA = state.abCompare.circuitA || state.diffBaseline;
    const live = getCurrentLiveCircuit();
    if (baseA && live) {
      diff = applySchematicDiff(baseA, live, 'A vs B');
    }
  }
  if (!diff) {
    toast('Snapshot Build A or compare a schematic first.');
    return null;
  }
  const { added = [], removed = [], modified = [] } = diff;
  const total = added.length + removed.length + modified.length;
  if (!total) {
    toast('No block differences to export.');
    return null;
  }

  // Compute common origin from Build A/B (or diff coords) so relative ~dx ~dy ~dz aligns with full export
  const refBlocks = [
    ...(state.abCompare.circuitA?.blocks || []),
    ...(state.abCompare.circuitB?.blocks || []),
  ];
  let minX = Infinity, minY = Infinity, minZ = Infinity;
  const scanList = refBlocks.length ? refBlocks : [
    ...added.map((x) => ({ pos: x.pos })),
    ...removed.map((x) => ({ pos: x.pos })),
    ...modified.map((x) => ({ pos: x.pos })),
  ];
  for (let i = 0; i < scanList.length; i++) {
    const p = scanList[i]?.pos;
    if (!p) continue;
    if (p[0] < minX) minX = p[0];
    if (p[1] < minY) minY = p[1];
    if (p[2] < minZ) minZ = p[2];
  }
  if (!Number.isFinite(minX)) { minX = 0; minY = 0; minZ = 0; }

  const sortCoords = (a, b) => (a.pos[1] - b.pos[1]) || (a.pos[0] - b.pos[0]) || (a.pos[2] - b.pos[2]);
  const isDep = (blk) => PATCH_DEPENDENT_TYPES.has(String(blk?.type || '').toLowerCase()) || PATCH_DEPENDENT_TYPES.has(String(blk?.kind || '').toLowerCase());
  const relPos = (p) => `~${p[0] - minX} ~${p[1] - minY} ~${p[2] - minZ}`;

  const lines = [
    `# RSEngineMC A/B Diff Patch (.mcfunction)`,
    `# From: ${state.abCompare.labelA || 'Build A'} -> To: ${state.abCompare.labelB || 'Build B'}`,
    `# Origin: (${minX}, ${minY}, ${minZ}) | +${added.length} added, -${removed.length} removed, ~${modified.length} modified`,
  ];

  // Helper: greedy 3D box compression emitting /fill for multi-block boxes and setblock for singletons
  const emitCompressedBlocks = (entries) => {
    const byState = new Map();
    for (const e of entries) {
      const [x, y, z] = e.pos;
      const st = e.state;
      if (!byState.has(st)) byState.set(st, new Map());
      byState.get(st).set(`${x},${y},${z}`, [x, y, z]);
    }
    const outLines = [];
    for (const [st, coordMap] of byState.entries()) {
      const consumed = new Set();
      const sorted = Array.from(coordMap.values()).sort((a, b) => (a[1] - b[1]) || (a[2] - b[2]) || (a[0] - b[0]));
      for (const [x0, y0, z0] of sorted) {
        const k0 = `${x0},${y0},${z0}`;
        if (consumed.has(k0)) continue;
        let x1 = x0;
        while (coordMap.has(`${x1 + 1},${y0},${z0}`) && !consumed.has(`${x1 + 1},${y0},${z0}`)) x1++;
        let z1 = z0;
        while (true) {
          let ok = true;
          for (let x = x0; x <= x1; x++) {
            const k = `${x},${y0},${z1 + 1}`;
            if (!coordMap.has(k) || consumed.has(k)) { ok = false; break; }
          }
          if (!ok) break;
          z1++;
        }
        let y1 = y0;
        while (true) {
          let ok = true;
          for (let z = z0; z <= z1 && ok; z++) {
            for (let x = x0; x <= x1; x++) {
              const k = `${x},${y1 + 1},${z}`;
              if (!coordMap.has(k) || consumed.has(k)) { ok = false; break; }
            }
          }
          if (!ok) break;
          y1++;
        }
        for (let y = y0; y <= y1; y++) {
          for (let z = z0; z <= z1; z++) {
            for (let x = x0; x <= x1; x++) consumed.add(`${x},${y},${z}`);
          }
        }
        if (x0 === x1 && y0 === y1 && z0 === z1) {
          outLines.push(`setblock ${relPos([x0, y0, z0])} ${st} replace`);
        } else {
          outLines.push(`fill ${relPos([x0, y0, z0])} ${relPos([x1, y1, z1])} ${st} replace`);
        }
      }
    }
    return outLines;
  };

  // Helper: build BlockEntity SNBT payload for diff-patched containers, signs, campfires, furnaces, spawners, etc.
  const invBMap = new Map();
  for (const iv of (state.abCompare.circuitB?.inventories || state.tlState?.inventories || [])) {
    if (iv?.pos) invBMap.set(iv.pos.join(','), iv);
  }
  const formatPatchBeSnbt = (blk, inv) => {
    const parts = [];
    const be = blk?.block_entity;
    const slots = inv?.slots?.length ? inv.slots : (Array.isArray(be?.items) ? be.items : null);
    if (slots && slots.length) {
      const itemsStr = slots.map((s, idx) => {
        const sid = String(s.item || s.id || 'stone');
        const full = sid.includes(':') ? sid : `minecraft:${sid}`;
        return `{Slot:${Number(s.slot ?? idx)}b,id:${JSON.stringify(full)},count:${Math.max(1, Number(s.count || 1))}}`;
      }).join(',');
      parts.push(`Items:[${itemsStr}]`);
    }
    if (be?.front_text?.messages) {
      const msgs = be.front_text.messages.slice(0, 4).map((m) => JSON.stringify(String(m || ''))).join(',');
      parts.push(`front_text:{messages:[${msgs}],color:${JSON.stringify(String(be.front_text.color || 'black'))},has_glowing_text:${be.front_text.has_glowing_text ? '1b' : '0b'}}`);
    }
    if (be?.command !== undefined) {
      parts.push(`Command:${JSON.stringify(String(be.command || ''))},auto:${be.auto ? '1b' : '0b'}`);
    }
    if (be?.burn_time !== undefined) parts.push(`BurnTime:${Math.trunc(Number(be.burn_time) || 0)}s`);
    if (be?.cook_time !== undefined) parts.push(`CookTime:${Math.trunc(Number(be.cook_time) || 0)}s`);
    if (be?.cook_time_total !== undefined) parts.push(`CookTimeTotal:${Math.trunc(Number(be.cook_time_total) || 200)}s`);
    if (Array.isArray(be?.cooking_times) && be.cooking_times.length) {
      parts.push(`CookingTimes:[I;${be.cooking_times.map((n) => Math.trunc(Number(n) || 0)).join(',')}]`);
    }
    if (be?.spawn_mob || blk?.spawn_mob) {
      const sm = String(be?.spawn_mob || blk.spawn_mob);
      parts.push(`SpawnData:{entity:{id:${JSON.stringify(sm.includes(':') ? sm : `minecraft:${sm}`)}}}`);
      if (be?.delay !== undefined) parts.push(`Delay:${Math.trunc(Number(be.delay) || 20)}s`);
    }
    if (be?.record_item) {
      const ri = String(be.record_item);
      parts.push(`RecordItem:{id:${JSON.stringify(ri.includes(':') ? ri : `minecraft:${ri}`)},count:1}`);
    }
    return parts.length ? `{${parts.join(',')}}` : '';
  };

  // 1. Remove deleted blocks first (compressed via /fill where contiguous)
  if (removed.length) {
    lines.push('', `# Removed blocks (${removed.length})`);
    lines.push(...emitCompressedBlocks(removed.map((r) => ({ pos: r.pos, state: 'minecraft:air' }))));
  }

  // 2. Place solid added & modified blocks first (compressed via /fill), then dependent blocks second
  const upserts = [
    ...added.map((it) => ({ pos: it.pos, block: it.block, tag: 'added' })),
    ...modified.map((it) => ({ pos: it.pos, block: it.next, tag: 'modified' })),
  ];
  const solidUpserts = upserts.filter((u) => !isDep(u.block)).sort(sortCoords);
  const depUpserts = upserts.filter((u) => isDep(u.block)).sort(sortCoords);
  // The build as it is after the patch, so redstone dust gets its sides
  const gone = new Set(removed.map((r) => r.pos.join()));
  const after = (state.abCompare.circuitB || getCurrentLiveCircuit())?.blocks || [];
  const at = blockLookup([...after.filter((b) => !gone.has(b.pos.join())), ...upserts.map((u) => ({ ...u.block, pos: u.pos }))]);
  const stateOf = (u) => toMinecraftBlockstate({ ...u.block, pos: u.pos }, null, at);

  if (solidUpserts.length) {
    lines.push('', `# Added & modified structural blocks (${solidUpserts.length})`);
    lines.push(...emitCompressedBlocks(solidUpserts.map((u) => ({ pos: u.pos, state: stateOf(u) }))));
  }
  if (depUpserts.length) {
    lines.push('', `# Added & modified redstone & attached blocks (${depUpserts.length})`);
    for (let i = 0; i < depUpserts.length; i++) {
      const u = depUpserts[i];
      lines.push(`setblock ${relPos(u.pos)} ${stateOf(u)} replace`);
    }
  }
  const beMergeLines = [];
  for (const u of upserts) {
    const snbt = formatPatchBeSnbt(u.block, invBMap.get(u.pos.join(',')));
    if (snbt) beMergeLines.push(`data merge block ${relPos(u.pos)} ${snbt}`);
  }
  if (beMergeLines.length) {
    lines.push('', `# BlockEntity data merges (${beMergeLines.length})`, ...beMergeLines);
  }

  const text = `${lines.join('\n')}\n`;
  const fname = `${fileBase(state.circuit?.name || 'circuit')}_ab_patch.mcfunction`;
  downloadBlob(new Blob([text], { type: 'text/plain;charset=utf-8' }), fname);
  toast(`Exported ${fname} (${plural(total, 'block')} compressed)`);
  return text;
}

// --- Wave 14: One-Click Offline HTML Engineering Report Export ---
function escHtml(s) {
  return String(s ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

async function buildOfflineHtmlReport(opts = {}) {
  const circ = opts.circuit || getCurrentLiveCircuit() || state.circuit;
  if (!circ) return '<!doctype html><html><body>No circuit loaded.</body></html>';
  const blocks = Array.isArray(circ.blocks) ? circ.blocks.filter((b) => b && b.type !== 'air') : [];
  const entities = Array.isArray(circ.entities) ? circ.entities : [];
  const title = formatTemplateName(circ.name || 'Circuit');
  const versionLabel = VERSION_LABELS[state.version] || state.version;
  const gt = state.tlState?.gt ?? 0;

  // Capture embedded viewport PNG data-URI safely
  let pngDataUri = '';
  try {
    const r3 = state.renderer;
    if (r3?.renderer && r3.scene && r3.camera) {
      r3.renderer.render(r3.scene, r3.camera);
      const url = r3.renderer.domElement?.toDataURL?.('image/png');
      if (url && url.startsWith('data:image/png')) pngDataUri = url;
    }
  } catch {}

  // Bounding box & Y-layer breakdown
  let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity, minZ = Infinity, maxZ = -Infinity;
  const layerMap = new Map();
  const bomCounts = new Map();
  let bomTotal = 0;
  for (let i = 0; i < blocks.length; i++) {
    const b = blocks[i];
    const [x, y, z] = b.pos || [0, 0, 0];
    if (x < minX) minX = x; if (x > maxX) maxX = x;
    if (y < minY) minY = y; if (y > maxY) maxY = y;
    if (z < minZ) minZ = z; if (z > maxZ) maxZ = z;
    if (b.type !== 'piston_head' && b.type !== 'moving_piston') {
      const k = getBomBlockKey(b);
      let rec = bomCounts.get(k);
      if (!rec) { rec = { key: k, label: getBlockLabel(k), count: 0 }; bomCounts.set(k, rec); }
      rec.count++;
      bomTotal++;
      let ly = layerMap.get(y);
      if (!ly) { ly = { y, count: 0, byType: new Map() }; layerMap.set(y, ly); }
      ly.count++;
      ly.byType.set(rec.label, (ly.byType.get(rec.label) || 0) + 1);
    }
  }
  const hasBlocks = Number.isFinite(minX);
  const dimW = hasBlocks ? (maxX - minX + 1) : 0;
  const dimH = hasBlocks ? (maxY - minY + 1) : 0;
  const dimL = hasBlocks ? (maxZ - minZ + 1) : 0;
  const bomList = Array.from(bomCounts.values())
    .map((item) => ({ ...item, stackSize: bomStackSizeForBlock(item.key) }))
    .sort((a, b) => b.count - a.count || a.label.localeCompare(b.label));
  let totalStacks = 0;
  for (const item of bomList) totalStacks += Math.ceil(item.count / item.stackSize);
  const shulkers = Math.ceil(totalStacks / 27);
  const layers = Array.from(layerMap.values()).sort((a, b) => a.y - b.y);
  const maxLayerCount = layers.reduce((m, l) => Math.max(m, l.count), 1);

  // DRC & World-Logic summary (best-effort synchronous/cached)
  const engMetrics = computeCircuitEngineeringMetrics(circ);
  let wlRep = state.worldLogicReport;
  if (!wlRep && state.engine && blocks.length <= 2500) {
    try {
      wlRep = state.engine.call('analyze_world_logic', {
        circuit: circ,
        version: state.version,
        environment: getSelectedWorldEnvironment(),
      });
    } catch {}
  }

  const inputs = Array.isArray(circ.inputs) ? circ.inputs : [];
  const outputs = Array.isArray(circ.outputs) ? circ.outputs : [];
  const bomRowsHtml = bomList.map((item) => `<tr><td>${escHtml(item.label)}</td><td class="num">${item.count.toLocaleString()}</td><td class="num">${escHtml(formatMinecraftStacks(item.count, item.stackSize))}</td></tr>`).join('');
  const layerRowsHtml = layers.map((ly) => {
    const topTypes = Array.from(ly.byType.entries()).sort((a, b) => b[1] - a[1]).slice(0, 4).map(([lbl, c]) => `${lbl} (${c})`).join(', ');
    const pct = Math.round((ly.count / maxLayerCount) * 100);
    return `<tr><td class="num">Y = ${ly.y}</td><td class="num">${ly.count}</td><td><div class="bar-wrap"><div class="bar-fill" style="width:${pct}%"></div></div></td><td>${escHtml(topTypes)}</td></tr>`;
  }).join('');
  const portRowsHtml = [
    ...inputs.map((p) => {
      const blk = state.blockByPos.get(posStr(p.pos));
      const val = p.kind === 'analog' ? `${blk?.signal ?? 0}/15` : ((blk?.powered || (blk?.signal | 0) > 0) ? 'HIGH' : 'LOW');
      return `<tr><td><span class="badge in">IN</span></td><td class="mono">${escHtml(p.name)}</td><td>${escHtml(formatPortLabel(p.name))}</td><td class="mono">${escHtml(fmtPos(p.pos))}</td><td class="mono">${escHtml(val)}</td></tr>`;
    }),
    ...outputs.map((p) => {
      const val = state.tlState?.outputs?.[p.name];
      const st = val !== undefined ? (p.kind === 'analog' ? `${val}/15` : (val > 0 ? 'HIGH' : 'LOW')) : '-';
      return `<tr><td><span class="badge out">OUT</span></td><td class="mono">${escHtml(p.name)}</td><td>${escHtml(formatPortLabel(p.name))}</td><td class="mono">${escHtml(fmtPos(p.pos))}</td><td class="mono">${escHtml(st)}</td></tr>`;
    }),
  ].join('');

  const spawnTotal = wlRep?.total_spawnable_cells ?? 0;
  const spawnCreeper = wlRep?.creeper_only_cells ?? 0;
  const spawnLeaks = wlRep?.leak_spawn_cells ?? 0;
  const wlWarnings = Array.isArray(wlRep?.warnings) ? wlRep.warnings : [];
  const generatedAt = new Date().toISOString().replace('T', ' ').slice(0, 19) + ' UTC';
  const wlOpt = state.lastWorldLogicOpt;
  const wlOptHtml = (() => {
    if (!wlOpt?.res) return '';
    const r = wlOpt.res;
    const objName = WORLD_LOGIC_OBJECTIVE_META[wlOpt.objective]?.diffLabel || wlOpt.objective;
    let extra = '';
    if (wlOpt.objective === 'crop_layout' && r.best_crop_layout) {
      const ic = r.initial_crop_layout || {};
      const bc = r.best_crop_layout;
      extra = `<div class="grid-4" style="margin-top:10px;">
        <div class="kpi"><div class="kpi-k">Ripe Crops / Hr</div><div class="kpi-v mono">${Number(ic.ripe_crops_per_hour ?? 0).toFixed(1)} &rarr; ${Number(bc.ripe_crops_per_hour ?? 0).toFixed(1)}</div></div>
        <div class="kpi"><div class="kpi-k">Planted (W / C)</div><div class="kpi-v mono">${bc.planted_crops ?? 0} (${bc.wheat_count ?? 0}/${bc.carrot_count ?? 0})</div></div>
        <div class="kpi"><div class="kpi-k">Hydrated / Water</div><div class="kpi-v mono">${bc.hydrated_crops ?? 0} / ${bc.water_count ?? 0}</div></div>
        <div class="kpi"><div class="kpi-k">Penalized Crops</div><div class="kpi-v mono">${bc.penalized_crops ?? 0}</div></div>
      </div>`;
    } else if (wlOpt.objective === 'min_lights' && r.best_min_lights) {
      const im = r.initial_min_lights || {};
      const bm = r.best_min_lights;
      extra = `<div class="grid-4" style="margin-top:10px;">
        <div class="kpi"><div class="kpi-k">Lanterns Placed</div><div class="kpi-v mono">${bm.lanterns_placed ?? 0}</div></div>
        <div class="kpi"><div class="kpi-k">Total Lights</div><div class="kpi-v mono">${bm.total_light_sources ?? 0}</div></div>
        <div class="kpi"><div class="kpi-k">Dark Cells</div><div class="kpi-v mono">${im.spawnable_dark_cells ?? 0} &rarr; ${bm.spawnable_dark_cells ?? 0}</div></div>
        <div class="kpi"><div class="kpi-k">Spawn-Proof</div><div class="kpi-v mono">${bm.is_spawn_proof ? 'YES' : 'NO'}</div></div>
      </div>`;
    }
    return `<section class="card">
      <h2>World-Logic Optimization (${escHtml(objName)})</h2>
      <div class="grid-4">
        <div class="kpi"><div class="kpi-k">Objective</div><div class="kpi-v mono">${escHtml(wlOpt.objective)}</div></div>
        <div class="kpi"><div class="kpi-k">Evaluations</div><div class="kpi-v mono">${r.evaluations ?? 0}</div></div>
        <div class="kpi"><div class="kpi-k">Blocks Changed</div><div class="kpi-v mono">${r.blocks_changed ?? 0}</div></div>
        <div class="kpi"><div class="kpi-k">Elapsed</div><div class="kpi-v mono">${Number(wlOpt.elapsedMs ?? 0).toFixed(0)} ms</div></div>
      </div>
      ${extra}
    </section>`;
  })();

  const cannonRep = state.lastCannonReport;
  const cannonHtml = (() => {
    if (!cannonRep) return '';
    const chRows = (cannonRep.changes || []).map((c) => `<tr><td class="mono">${escHtml(fmtPos(c.pos))}</td><td class="mono">${escHtml(c.before || 'air')}</td><td class="mono">${escHtml(c.after || 'air')}</td></tr>`).join('');
    return `<section class="card">
      <h2>TNT Cannon Ballistic Optimization${cannonRep.out_of_reach ? ' (Out of Reach)' : ''}</h2>
      <div class="grid-4">
        <div class="kpi"><div class="kpi-k">Target</div><div class="kpi-v mono">(${escHtml(fmtVec3Short(cannonRep.target))})</div></div>
        <div class="kpi"><div class="kpi-k">Miss Distance</div><div class="kpi-v mono">${Number(cannonRep.initial_dist ?? 0).toFixed(2)} &rarr; ${Number(cannonRep.best_dist ?? 0).toFixed(2)}m</div></div>
        <div class="kpi"><div class="kpi-k">Best Impact</div><div class="kpi-v mono">(${escHtml(fmtVec3Short(cannonRep.best_impact_pos))})</div></div>
        <div class="kpi"><div class="kpi-k">Self Damage</div><div class="kpi-v mono">${cannonRep.self_damage ?? 0} blk</div></div>
      </div>
      ${cannonRep.out_of_reach ? `<p class="sub" style="margin:10px 0 0;">Out of reach: ${escHtml(cannonRep.out_of_reach_reason || 'Target exceeds maximum range.')}</p>` : ''}
      ${chRows ? `<table style="margin-top:10px;"><thead><tr><th>Coord</th><th>Before</th><th>After</th></tr></thead><tbody>${chRows}</tbody></table>` : ''}
    </section>`;
  })();

  const maceRep = state.lastMaceReport;
  const maceHtml = (() => {
    if (!maceRep) return '';
    const loRows = (maceRep.loadouts || []).slice(0, 10).map((lo) => `<tr><td class="mono">${escHtml(lo.name)}</td><td class="num">${lo.min_one_shot_height != null ? `${lo.min_one_shot_height}m` : '--'}</td><td class="num">${lo.damage_at_min_height != null ? Number(lo.damage_at_min_height).toFixed(1) : '--'}</td><td class="num">${Number(lo.damage_at_max_height ?? 0).toFixed(1)}</td></tr>`).join('');
    return `<section class="card">
      <h2>Mace Loadout Optimization</h2>
      <div class="grid-4">
        <div class="kpi"><div class="kpi-k">Target Stats</div><div class="kpi-v mono">${maceRep.target_health} HP · A${maceRep.armor}/T${maceRep.toughness}/P${maceRep.protection_points ?? 0}</div></div>
        <div class="kpi"><div class="kpi-k">Best Loadout</div><div class="kpi-v mono">${escHtml(maceRep.best_choice || '--')}</div></div>
        <div class="kpi"><div class="kpi-k">Min 1-Shot Height</div><div class="kpi-v mono">${maceRep.best_min_one_shot_height != null ? `${maceRep.best_min_one_shot_height}m` : '--'}</div></div>
        <div class="kpi"><div class="kpi-k">Critical Hit</div><div class="kpi-v mono">${maceRep.critical ? 'Enabled' : 'Disabled'}</div></div>
      </div>
      ${loRows ? `<table style="margin-top:10px;"><thead><tr><th>Loadout</th><th class="num">1-Shot H</th><th class="num">Dmg @ Min</th><th class="num">Dmg @ Max</th></tr></thead><tbody>${loRows}</tbody></table>` : ''}
    </section>`;
  })();

  return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>${escHtml(title)} — RSEngineMC Engineering Report</title>
<style>
  :root { --bg:#0d1015; --card:#141922; --line:#263042; --text:#e8edf5; --muted:#9aa5b8; --accent:#38bdf8; --accent-strong:#0284c7; --blue:#38bdf8; --green:#4ade80; }
  * { box-sizing:border-box; }
  body { margin:0; padding:24px; background:var(--bg); color:var(--text); font:13px/1.5 -apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif; }
  .wrap { max-width:980px; margin:0 auto; display:grid; gap:16px; }
  header { display:flex; flex-wrap:wrap; justify-content:space-between; align-items:flex-end; gap:12px; padding-bottom:12px; border-bottom:2px solid var(--accent); }
  h1 { margin:0; font-size:22px; letter-spacing:-0.02em; }
  .sub { color:var(--muted); font-size:12px; margin-top:4px; }
  .mono { font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace; }
  .grid-4 { display:grid; grid-template-columns:repeat(auto-fit,minmax(160px,1fr)); gap:10px; }
  .kpi { background:var(--card); border:1px solid var(--line); border-radius:6px; padding:10px 12px; }
  .kpi-k { font-size:11px; text-transform:uppercase; letter-spacing:0.05em; color:var(--muted); }
  .kpi-v { font-size:18px; font-weight:700; margin-top:2px; }
  .card { background:var(--card); border:1px solid var(--line); border-radius:6px; padding:14px 16px; break-inside:avoid; }
  .card h2 { margin:0 0 10px; font-size:14px; text-transform:uppercase; letter-spacing:0.05em; color:var(--muted); }
  .preview { width:100%; max-height:420px; object-fit:contain; background:#090c10; border:1px solid var(--line); border-radius:4px; display:block; }
  table { width:100%; border-collapse:collapse; font-size:12px; }
  th, td { text-align:left; padding:6px 8px; border-bottom:1px solid var(--line); }
  th { color:var(--muted); font-weight:600; font-size:11px; text-transform:uppercase; letter-spacing:0.04em; }
  .num { text-align:right; font-variant-numeric:tabular-nums; font-family:ui-monospace,Menlo,Consolas,monospace; }
  .bar-wrap { width:90px; height:8px; background:#1f2735; border-radius:2px; overflow:hidden; }
  .bar-fill { height:100%; background:var(--accent); }
  .badge { display:inline-block; padding:1px 6px; border-radius:3px; font:700 10px/1.4 ui-monospace,monospace; }
  .badge.in { background:rgba(56,189,248,0.16); color:var(--blue); border:1px solid rgba(56,189,248,0.4); }
  .badge.out { background:rgba(74,222,128,0.16); color:var(--green); border:1px solid rgba(74,222,128,0.4); }
  footer { color:var(--muted); font-size:11px; text-align:center; padding-top:8px; }
  @media print {
    :root { --bg:#ffffff; --card:#ffffff; --line:#d4dae3; --text:#111827; --muted:#4b5563; --accent:#0284c7; }
    body { padding:0; background:#fff; color:#111; }
    .card, .kpi { box-shadow:none; }
    .preview { background:#f3f4f6; }
    .bar-wrap { background:#e5e7eb; }
  }
</style>
</head>
<body>
<div class="wrap">
  <header>
    <div>
      <h1>${escHtml(title)}</h1>
      <div class="sub">RSEngineMC Offline Engineering Report &middot; ${escHtml(versionLabel)} &middot; GT ${gt}</div>
    </div>
    <div class="sub mono">Generated ${escHtml(generatedAt)}</div>
  </header>

  <div class="grid-4">
    <div class="kpi"><div class="kpi-k">Dimensions (W&times;H&times;L)</div><div class="kpi-v mono">${dimW}&times;${dimH}&times;${dimL}</div></div>
    <div class="kpi"><div class="kpi-k">Total Blocks</div><div class="kpi-v mono">${bomTotal.toLocaleString()}</div></div>
    <div class="kpi"><div class="kpi-k">Survival Storage</div><div class="kpi-v mono">${totalStacks} stk &middot; ${shulkers} shulk</div></div>
    <div class="kpi"><div class="kpi-k">Entities / Ports</div><div class="kpi-v mono">${entities.length} ent &middot; ${inputs.length}I/${outputs.length}O</div></div>
  </div>

  ${pngDataUri ? `<section class="card"><h2>3D Viewport Snapshot</h2><img class="preview" src="${pngDataUri}" alt="3D Viewport Snapshot of ${escHtml(title)}" /></section>` : ''}

  <section class="card">
    <h2>DRC &amp; World-Logic Summary</h2>
    <div class="grid-4">
      <div class="kpi"><div class="kpi-k">DRC Warnings</div><div class="kpi-v mono">${engMetrics.drcWarnings}</div></div>
      <div class="kpi"><div class="kpi-k">Spawnable Cells</div><div class="kpi-v mono">${spawnTotal}</div></div>
      <div class="kpi"><div class="kpi-k">Creeper-Only Cells</div><div class="kpi-v mono">${spawnCreeper}</div></div>
      <div class="kpi"><div class="kpi-k">Light Leaks</div><div class="kpi-v mono">${spawnLeaks}</div></div>
    </div>
    ${wlWarnings.length ? `<ul class="sub" style="margin:10px 0 0 18px;">${wlWarnings.slice(0, 12).map((w) => `<li>${escHtml(typeof w === 'string' ? w : (w.message || JSON.stringify(w)))}</li>`).join('')}</ul>` : '<p class="sub" style="margin:10px 0 0;">No critical world-logic warnings reported.</p>'}
  </section>

  ${wlOptHtml}

  ${cannonHtml}

  ${maceHtml}

  ${(inputs.length || outputs.length) ? `<section class="card">
    <h2>Input &amp; Output Ports (${inputs.length} Inputs, ${outputs.length} Outputs)</h2>
    <table><thead><tr><th>Dir</th><th>Port ID</th><th>Label</th><th>Coord</th><th>State</th></tr></thead><tbody>${portRowsHtml}</tbody></table>
  </section>` : ''}

  ${(state.lastDelayMatrix && state.lastDelayMatrix.rows?.length) ? `<section class="card">
    <h2>Truth-Table &amp; Propagation-Delay Matrix (${state.lastDelayMatrix.rows.length} Vectors &middot; Worst ${state.lastDelayMatrix.worstSettleGt} GT)</h2>
    <table><thead><tr>${state.lastDelayMatrix.inputs.map((n) => `<th>${escHtml(n)}</th>`).join('')}${state.lastDelayMatrix.outputs.map((n) => `<th>${escHtml(n)}</th>`).join('')}<th class="num">Settle GT</th><th class="num">Hazards</th></tr></thead><tbody>${state.lastDelayMatrix.rows.map((r) => `<tr>${state.lastDelayMatrix.inputs.map((n) => `<td class="mono">${r.inVals[n] ?? 0}</td>`).join('')}${state.lastDelayMatrix.outputs.map((n) => `<td class="mono">${r.outVals[n] ?? 0}</td>`).join('')}<td class="num">${r.settleGt}</td><td class="num">${r.hazards}</td></tr>`).join('')}</tbody></table>
  </section>` : ''}

  ${(state.bookmarks && state.bookmarks.length) ? `<section class="card">
    <h2>Timeline Tick Bookmarks (${state.bookmarks.length})</h2>
    <table><thead><tr><th class="num">GT</th><th>Label</th></tr></thead><tbody>${state.bookmarks.map((bm) => `<tr><td class="num">GT ${bm.gt}</td><td>${escHtml(bm.label)}</td></tr>`).join('')}</tbody></table>
  </section>` : ''}

  <section class="card">
    <h2>Y-Layer Summary (${layers.length} Layers)</h2>
    <table><thead><tr><th class="num">Layer</th><th class="num">Blocks</th><th>Density</th><th>Primary Materials</th></tr></thead><tbody>${layerRowsHtml || '<tr><td colspan="4">No blocks.</td></tr>'}</tbody></table>
  </section>

  <section class="card">
    <h2>Survival Bill of Materials (${bomList.length} Unique Materials)</h2>
    <table><thead><tr><th>Material</th><th class="num">Count</th><th class="num">Stacks</th></tr></thead><tbody>${bomRowsHtml || '<tr><td colspan="3">No blocks.</td></tr>'}</tbody></table>
  </section>

  <footer>Self-contained offline report exported by RSEngineMC Studio (zero external dependencies). Print via Ctrl+P.</footer>
</div>
</body>
</html>`;
}

// --- Wave 14: Quick Action Command Palette (Ctrl+Shift+P) ---
const CMD_PALETTE_MRU_KEY = 'rsenginemc_cmd_mru_v1';

function readCmdMru() {
  try {
    const raw = localStorage.getItem(CMD_PALETTE_MRU_KEY);
    const arr = raw ? JSON.parse(raw) : [];
    return Array.isArray(arr) ? arr : [];
  } catch {
    return [];
  }
}

function recordCmdMru(id) {
  if (!id) return;
  const list = readCmdMru().filter((x) => x !== id);
  list.unshift(id);
  try {
    localStorage.setItem(CMD_PALETTE_MRU_KEY, JSON.stringify(list.slice(0, 24)));
  } catch {}
}

function fuzzyScore(query, text) {
  if (!query) return 1;
  const q = query.toLowerCase().trim();
  if (!q) return 1;
  const t = String(text || '').toLowerCase();
  const idx = t.indexOf(q);
  if (idx === 0) return 1000 - t.length * 0.1;
  if (idx > 0) return 600 - idx * 2 - t.length * 0.1;
  // Subsequence match with word-boundary bonuses
  let qi = 0;
  let score = 0;
  let prev = -2;
  for (let ti = 0; ti < t.length && qi < q.length; ti++) {
    if (t[ti] === q[qi]) {
      score += (ti === prev + 1) ? 14 : 6;
      if (ti === 0 || t[ti - 1] === ' ' || t[ti - 1] === '_' || t[ti - 1] === '-') score += 18;
      prev = ti;
      qi++;
    }
  }
  return qi === q.length ? score : -1;
}

function buildCommandPaletteCatalog() {
  const cmds = [];
  const add = (id, cat, label, sub, kbd, run) => cmds.push({ id, cat, label, sub: sub || '', kbd: kbd || '', run });

  // Playback & Simulation
  add('sim:play', 'Sim', 'Play / Pause Simulation', 'Toggle continuous tick playback', 'Space', () => togglePlayback());
  add('sim:step1', 'Sim', 'Step Forward +1 GT', 'Advance simulation by 1 game tick', 'Right', () => stepBy(1));
  add('sim:stepBack', 'Sim', 'Step Back -1 GT', 'Time-travel backward by 1 game tick', 'Left', () => stepBy(-1));
  add('sim:step100', 'Sim', 'Step Forward +100 GT', 'Fast-forward 5 seconds (100 game ticks)', '', () => stepBy(100));
  add('sim:subtick', 'Sim', 'Step Next Sub-Tick Phase', 'Inspect P0-P5 deterministic update order', '.', () => stepSubtick());
  add('sim:reset0', 'Sim', 'Reset Timeline to GT 0', 'Jump back to initial tick', '', () => { stopPlayback(); seekTimeline(0); });
  add('sim:fork', 'Sim', 'Fork Timeline Branch Here', 'Create parallel branch at current GT', '', () => forkTimelineAtCurrentGt());
  add('sim:bmPin', 'Sim', 'Timeline Bookmark: Pin / Toggle Current GT', 'Mark current game tick on ruler & waveform', 'K', () => pinOrToggleBookmark());
  add('sim:bmPrev', 'Sim', 'Timeline Bookmark: Previous Bookmark', 'Seek to previous pinned GT', '[', () => jumpBookmark(-1));
  add('sim:bmNext', 'Sim', 'Timeline Bookmark: Next Bookmark', 'Seek to next pinned GT', ']', () => jumpBookmark(1));
  add('sim:pinTickDiff', 'Diff', 'Live Tick-Delta Ghost Diff: Pin Current GT', 'Highlight blocks changed since pinned GT in 3D', '', () => pinTickDiff());
  add('sim:clearTickDiff', 'Diff', 'Live Tick-Delta Ghost Diff: Clear Pin', 'Remove live GT tick-delta ghost overlay', '', () => clearTickDiff());
  add('inspect:traceNet', 'Inspect', 'Trace Signal Net (3D Redstone BFS)', 'Highlight wire SS 15-0, dead wire >15 & downstream sinks', '', () => traceRedstoneNet(state.selectedPos));
  add('world:raid', 'World', 'Toggle Raid Active', 'Start or end a raid in the live timeline', '', () => setRaidActive(!state.raidActive));
  add('world:traders', 'World', 'Toggle Trader Spawning', 'A trader with two llamas may arrive once a day', '', () => setTraderSpawning(!state.traderSpawning));
  add('world:trader', 'World', 'Call Wandering Trader', 'Arrives with two llamas on leads', '', () => spawnTraderRpc());
  add('fish:cast', 'World', 'Cast Fishing Rod', 'Uses Lure and Luck of the Sea from the Spawn card', '', () => castFishingRod());
  add('fish:reel', 'World', 'Reel In Fishing Rod', 'Land the catch while the bobber bites', '', () => reelLatestBobber());
  add('ws:anvil', 'Inspect', 'Open Anvil', 'Combine, repair and rename items', '', () => openWorkshop('anvil'));
  add('ws:enchant', 'Inspect', 'Open Enchanting Table', 'The three offers for an item and XP seed', '', () => openWorkshop('enchant'));
  add('ws:grindstone', 'Inspect', 'Open Grindstone', 'Strip enchantments for XP', '', () => openWorkshop('grindstone'));
  add('world:snapChunk', 'World', 'Chunk Alignment: Snap Build to Chunk (0,0)', 'Minimize chunk-boundary crossings', '', () => snapToChunkOrigin());

  // Tools
  add('tool:interact', 'Tool', 'Interact Tool', 'Inspect blocks & flip levers/buttons', 'I', () => setTool('interact'));
  add('tool:place', 'Tool', 'Place Block Tool', 'Build blocks from hotbar/browser', 'P', () => setTool('place'));
  add('tool:erase', 'Tool', 'Erase Block Tool', 'Remove blocks in 3D viewport', 'Shift+X', () => setTool('erase'));
  add('tool:causal', 'Tool', 'Causal Backtrace Tool', 'Trace why a block changed state', 'T', () => setTool('causal'));
  add('tool:select', 'Tool', 'Region Select Tool', 'Copy, paste, rotate, mirror, fill', 'S', () => setTool('select'));
  add('tool:measure', 'Tool', '3D Measure Tool', 'Measure delta X, Y, Z & distance', 'M', () => setTool('measure'));
  add('tool:blocks', 'Tool', 'Open Block Browser', 'Search all 1,090+ Minecraft blocks', 'B', () => $('blockMenu')?.togglePopover());
  add('tool:rotate', 'Tool', 'Rotate Placement Facing', 'Rotate active hotbar block 90 deg', 'R', () => rotatePlaceFacing());
  add('edit:undo', 'Edit', 'Undo Last Build Edit', 'Revert most recent block change', 'Ctrl+Z', () => undoBuildEdit());
  add('edit:redo', 'Edit', 'Redo Build Edit', 'Re-apply undone block change', 'Ctrl+Y', () => redoBuildEdit());

  // Overlays & Cutaways
  add('view:slice', 'View', 'Toggle 3-Axis Cross-Section Slice HUD', 'Cut X, Y, or Z plane interactively', 'X', () => toggleSliceHud());
  add('view:sliceReset', 'View', 'Reset 3-Axis Cutaway', 'Show full unclipped circuit', '', () => resetSliceHud(false));
  add('view:xray', 'View', 'Toggle Quick X-Ray Solid Opacity', 'See redstone through solid blocks', 'V', () => toggleQuickXray());
  add('view:light', 'View', 'Toggle 3D Light & Spawn Overlay', 'Inspect block/sky light & dark spots', 'L', () => toggleLightOverlayUI());
  add('view:subtick', 'View', 'Toggle 3D Sub-Tick Order Overlay', 'Visualize update-order numbers in 3D', 'O', () => toggleSubtickOverlayUI());
  add('view:signalLabels', 'View', 'Toggle 3D Signal Strength & Block Badges (SS)', 'Show live SS, repeater delay, hopper/jukebox/lectern badges', 'Shift+S', () => toggleSignalLabelsHud());
  add('view:waveform', 'View', 'Toggle Signal Waveform Drawer', 'Inspect port timing diagrams', 'G', () => toggleWaveformUI());
  add('view:chunks', 'View', 'Toggle 16x16 Chunk Borders', 'Show chunk boundaries & slime chunks', '', () => setChunkBordersVisible(!state.chunkBordersVisible));
  add('view:heatCycle', 'View', 'Heatmap: Cycle Mode (Off / Signal / Activity)', 'Toggle 3D viewport heatmap legend', 'Shift+H', () => cycleHeatmapMode());
  add('view:heatOff', 'View', 'Heatmap: Off', 'Standard material rendering', '', () => setHeatmapMode('off'));
  add('view:heatSig', 'View', 'Heatmap: Signal Strength (0-15)', 'Color redstone by 0-15 power', '', () => setHeatmapMode('power'));
  add('view:heatAct', 'View', 'Heatmap: Activity Hotspots', 'Highlight hottest switching blocks', '', () => setHeatmapMode('activity'));
  add('view:heatBadges', 'View', 'Heatmap: Toggle Numeric Value Badges', 'Show numeric labels on heatmap blocks', '', () => toggleHeatmapBadges());
  add('view:heatHotspot', 'View', 'Heatmap: Jump to Peak Hotspot', 'Focus camera on peak signal/activity block', '', () => jumpToHeatmapHotspot());
  add('view:frame', 'View', 'Frame Circuit Camera', 'Auto-fit entire build in viewport', 'F', () => state.renderer?.frameCircuit(getBlocksArray()));
  add('view:theme', 'View', 'Toggle Dark / Light Interface Theme', 'Switch CAD interface chrome', '', () => toggleUiTheme());
  add('view:panel', 'View', 'Toggle Right Inspector Panel', 'Expand or collapse sidebar', '', () => setPanelVisible(!isSidebarVisible()));
  add('view:hud', 'View', 'Toggle Viewport HUD Visibility', 'Clean full-screen viewport mode', 'H', () => $('appShell').classList.toggle('hud-hidden'));

  // Camera Snap, 4-Corner Iso Presets (Alt+1..6), Saved Viewpoints & Lighting Modes
  for (const [pId, pName, pKbd] of [
    ['ne', 'Isometric NE', 'Alt+1'],
    ['nw', 'Isometric NW', 'Alt+2'],
    ['sw', 'Isometric SW', 'Alt+3'],
    ['se', 'Isometric SE', 'Alt+4'],
    ['top', 'Top (+Y)', 'Alt+5'],
    ['front', 'Front Elevation', 'Alt+6'],
  ]) {
    add(`cam:preset:${pId}`, 'Cam', `Camera Preset: ${pName}`, `4-corner isometric / ortho camera snap`, pKbd, () => setCameraPreset(pId));
  }
  add('cam:saveVp', 'Cam', 'Save Current Camera Viewpoint', 'Store named camera angle in project & share URL', '', () => saveCameraViewpoint());
  for (let vi = 0; vi < (state.cameraViewpoints || []).length; vi++) {
    const vp = state.cameraViewpoints[vi];
    add(`cam:vp:${vi}`, 'Cam', `Jump Viewpoint: ${vp.name}`, 'Restore saved 3D camera viewpoint', '', () => jumpCameraViewpoint(vi));
  }
  add('verify:delayMatrix', 'Verify', 'Run Propagation Delay Matrix (2^N)', 'Simulate all input vectors and measure settle GT & hazards', '', () => {
    setPanelVisible(true);
    const btn = $('tabbtn-ai');
    if (btn) selectTab(btn);
    runDelayMatrix();
  });
  add('verify:crossVersion', 'Verify', 'Verify Cross-Version', 'Verify circuit against spec across all 12 Minecraft versions', '', () => {
    setPanelVisible(true);
    const btn = $('tabbtn-ai');
    if (btn) selectTab(btn);
    $('verifyOutput')?.closest('.card')?.scrollIntoView({ behavior: 'smooth', block: 'start' });
    runFormalCheck('cross');
  });
  add('wl:optimize', 'World', 'Optimize World Logic', 'Run selected world-logic optimizer (spawn-proof, lanterns, farm, crops)', '', () => {
    setPanelVisible(true);
    const btn = $('tabbtn-ai');
    if (btn) selectTab(btn);
    $('worldLogicObjective')?.closest('.card')?.scrollIntoView({ behavior: 'smooth', block: 'start' });
    runSpawnProofUI();
  });
  add('cannon:optimize', 'World', 'Optimize TNT Cannon', 'Tune TNT cannon charge count and payload repeater timing for aim target', '', () => {
    setPanelVisible(true);
    const btn = $('tabbtn-ai');
    if (btn) selectTab(btn);
    const card = $('tntCannonCard');
    if (card) {
      card.open = true;
      card.scrollIntoView({ behavior: 'smooth', block: 'start' });
    }
    runTntCannonOptUI();
  });
  add('mace:calc', 'Inspect', 'Mace Loadout Calculator', 'Compare Density vs Breach 1-shot fall height and damage curve', '', () => {
    setPanelVisible(true);
    const btn = $('tabbtn-inspector');
    if (btn) selectTab(btn);
    const card = $('maceCalcCard');
    if (card) {
      card.open = true;
      card.scrollIntoView({ behavior: 'smooth', block: 'start' });
    }
    runMaceCalcUI();
  });
  add('edit:replaceBlock', 'Edit', 'Replace Block in Region / Circuit...', 'Palette block-swap preserving properties (Undo-tracked)', '', () => openBlockSwapModal({ regionOnly: null }));
  add('edit:cropBounds', 'Edit', 'Crop to Non-Air Bounds', 'Trim air and shift build origin to (0,0,0)', '', () => cropCircuitToNonAirBounds());
  add('edit:rotCircuit90', 'Edit', 'Rotate 90 CW', 'Rotate entire circuit 90 deg clockwise around Y', '', () => rotateCircuit90CW());
  add('edit:mirrorCircuitX', 'Edit', 'Mirror X', 'Mirror entire circuit horizontally across X axis', '', () => mirrorCircuitAxis('x'));
  add('edit:mirrorCircuitZ', 'Edit', 'Mirror Z', 'Mirror entire circuit horizontally across Z axis', '', () => mirrorCircuitAxis('z'));
  add('modal:importMca', 'Open', 'Import .mca Region', 'Inspect & crop Java 1.21.4 Anvil region (.mca)', '', () => openMcaFileChooser());
  add('exp:regionLitematic', 'Export', 'Export Selected Region (.litematic)', 'Export active 3D region selection to Litematica', '', () => exportRegionSchematic('litematic', { download: true }));
  add('exp:regionSchem3', 'Export', 'Export Selected Region (.schem v3)', 'Export active 3D region selection to Sponge v3', '', () => exportRegionSchematic('schem3', { download: true }));
  for (const [vId, vName] of [['iso', 'Isometric'], ['top', 'Top (+Y)'], ['bottom', 'Bottom (-Y)'], ['north', 'North (-Z)'], ['south', 'South (+Z)'], ['east', 'East (+X)'], ['west', 'West (-X)']]) {
    add(`cam:${vId}`, 'Cam', `Camera View: ${vName}`, `Snap 3D camera to ${vName}`, '', () => state.renderer?.snapView(vId));
  }
  for (const [envId, envName] of [['dark', 'Dark Studio'], ['daylight', 'Daylight Sky'], ['minecraft', 'Minecraft Noon'], ['studio', 'Clean CAD Studio']]) {
    add(`env:${envId}`, 'Light', `Lighting Mode: ${envName}`, 'Switch 3D viewport lighting', '', () => {
      state.renderer?.setEnvironment(envId);
      setPressed(document.querySelectorAll('.env-btn'), (b) => b.dataset.env === envId);
      if ($('mobileEnvLabel')) $('mobileEnvLabel').textContent = envId[0].toUpperCase() + envId.slice(1);
    });
  }

  // Modals, Panels & A/B Diff
  add('modal:gallery', 'Open', 'Template Gallery', 'Browse all templates by category', 'Ctrl+K', () => openTemplateGallery());
  add('modal:finder', 'Open', 'Find Block, Port, or Entity', 'Jump directly to matching elements', 'Ctrl+F', () => openFinderModal());
  add('modal:projects', 'Open', 'Saved Local Projects', 'Manage browser-saved builds', 'Ctrl+S', () => openProjectsModal());
  add('modal:bench', 'Open', 'Run Browser Engine Benchmarks', 'Measure real-time WASM TPS', '', () => openBenchModal());
  add('modal:import', 'Open', 'Import / Paste Build or Pack', 'Load .litematic/.schem/.mcstructure/JSON', '', () => openQuickDropModal());
  add('modal:shortcuts', 'Open', 'Keyboard Shortcuts Reference', 'View all Studio hotkeys', '?', () => openShortcutsModal());
  add('ab:snapshot', 'Diff', 'A/B Diff: Snapshot Build A', 'Record current build as A/B baseline', '', () => snapshotDiffBaseline());
  add('ab:swap', 'Diff', 'A/B Diff: Swap A and B', 'Invert diff baseline direction', '', () => swapAbCompare());
  add('ab:patch', 'Diff', 'A/B Diff: Export Patch (.mcfunction)', 'Minimal setblock diff patch', '', () => exportAbDiffPatchMcfunction());
  const tabScrollTargets = {
    verify: { btnId: 'tabbtn-ai', scrollSel: '#verifyOutput' },
    world: { btnId: 'tabbtn-ai', scrollSel: '#worldLogicSummary' },
  };
  for (const [tabId, tabLabel] of [['inspector', 'Inspector'], ['trials', 'Trials & Testbench'], ['verify', 'Formal Verifier'], ['ai', 'AI & Diff'], ['world', 'World Logic & Light'], ['video', 'Camera, X-Ray & BOM'], ['code', 'Build-to-Code']]) {
    add(`tab:${tabId}`, 'Panel', `Open Tab: ${tabLabel}`, 'Switch right sidebar tab', '', () => {
      setPanelVisible(true);
      const mapped = tabScrollTargets[tabId];
      const btn = $(mapped ? mapped.btnId : `tabbtn-${tabId}`);
      if (btn) selectTab(btn);
      if (mapped?.scrollSel) {
        const target = document.querySelector(mapped.scrollSel)?.closest('.card') || document.querySelector(mapped.scrollSel);
        target?.scrollIntoView({ behavior: 'smooth', block: 'start' });
      }
    });
  }

  // Exports
  for (const [fmt, lbl, sub] of [
    ['html_report', 'Export Offline HTML Report', 'Self-contained printable .html engineering report'],
    ['litematic', 'Export Litematica (.litematic)', 'Java schematic with TileEntities'],
    ['schem', 'Export Sponge v2 (.schem)', 'WorldEdit compatible schematic'],
    ['schem3', 'Export Sponge v3 (.schem)', 'Modern Sponge v3 format'],
    ['nbt', 'Export Vanilla Structure (.nbt)', 'Structure block NBT'],
    ['mcstructure', 'Export Bedrock Structure (.mcstructure)', 'Bedrock little-endian NBT'],
    ['mcfunction', 'Export Commands (.mcfunction)', 'Relative setblock command list'],
    ['datapack', 'Export Minecraft 1.21.4 Datapack (.zip)', 'Packaged structure + place/clear mcfunction ZIP'],
    ['vcd', 'Export Waveform Value Change Dump (.vcd)', 'IEEE 1364 standard Value Change Dump'],
    ['blueprint_png', 'Export 6-Angle Blueprint (.png)', 'Orthographic & iso engineering sheet'],
    ['json', 'Export RSEngineMC JSON (.json)', 'Full circuit & port definition'],
    ['share', 'Copy Shareable Permalink URL', 'Compressed URL hash'],
  ]) {
    add(`exp:${fmt}`, 'Export', lbl, sub, '', () => exportCurrentCircuit(fmt));
  }

  // Versions
  for (const v of (state.allVersions || [])) {
    const vLbl = v.display_name || VERSION_LABELS[v.version] || v.version;
    add(`ver:${v.version}`, 'Ver', `Switch Rules: ${vLbl}`, v.version, '', () => {
      state.version = v.version;
      syncVersionUi();
      updateSlimeChunkOracleUI();
      if (state.circuit) openCircuit(state.circuit, { resetCamera: false });
      toast(`Using ${vLbl} rules`);
    });
  }

  // Templates (all 88+)
  add('tpl:__blank__', 'Build', 'Blank Canvas (7x7 Platform)', 'Start building from scratch', '', () => {
    const floor = [];
    for (let x = 0; x < 7; x++) for (let z = 0; z < 7; z++) floor.push({ pos: [x, 0, z], type: 'smooth_stone' });
    openFresh({ name: 'custom_circuit', blocks: floor, inputs: [], outputs: [] });
    setTool('place');
    toast('Blank 7x7 redstone platform ready.');
  });
  for (const t of (state.allTemplates || [])) {
    const tName = formatTemplateName(t.name);
    add(`tpl:${t.name}`, 'Build', tName, t.name, '', () => {
      openFresh(state.engine.call('get_template', { name: t.name }), { templateId: t.name });
    });
  }

  // Saved Local Projects
  for (const p of readLocalProjects()) {
    add(`proj:${p.id}`, 'Proj', `Open Project: ${p.name || 'Untitled'}`, `${p.blockCount || p.circuit?.blocks?.length || 0} blk`, '', () => {
      if (!p.circuit) return;
      state.activeProjectId = p.id;
      if (p.mcVersion && state.allVersions.some((v) => v.version === p.mcVersion)) {
        state.version = p.mcVersion;
        syncVersionUi();
      }
      openFresh(structuredClone(p.circuit), { templateId: null, bookmarks: p.bookmarks || [], viewpoints: p.viewpoints || [] });
      toast(`Loaded project "${p.name}"`);
    });
  }

  return cmds;
}

function renderCommandPaletteList() {
  const listEl = $('cmdPaletteList');
  const countEl = $('cmdPaletteCount');
  if (!listEl) return;
  const q = state.cmdPalette.query || '';
  const mru = readCmdMru();
  const mruRank = new Map(mru.map((id, i) => [id, mru.length - i]));
  const catalog = buildCommandPaletteCatalog();
  const scored = [];
  for (let i = 0; i < catalog.length; i++) {
    const c = catalog[i];
    const hay = `${c.cat} ${c.label} ${c.sub} ${c.kbd}`;
    const s = fuzzyScore(q, hay);
    if (s < 0) continue;
    const boost = (mruRank.get(c.id) || 0) * (q ? 4 : 40);
    scored.push({ cmd: c, score: s + boost, idx: i });
  }
  scored.sort((a, b) => (b.score - a.score) || (a.idx - b.idx));
  const shown = scored.slice(0, 60).map((x) => x.cmd);
  state.cmdPalette.items = shown;
  if (state.cmdPalette.activeIndex >= shown.length) state.cmdPalette.activeIndex = 0;
  if (state.cmdPalette.activeIndex < 0) state.cmdPalette.activeIndex = 0;
  if (countEl) countEl.textContent = `${scored.length} ${scored.length === 1 ? 'command' : 'commands'}`;
  if (!shown.length) {
    listEl.replaceChildren(hint('No matching commands, templates, or projects.'));
    return;
  }
  listEl.replaceChildren(...shown.map((cmd, idx) => h('button', {
    type: 'button',
    role: 'option',
    class: `cmd-row${idx === state.cmdPalette.activeIndex ? ' active' : ''}`,
    'aria-selected': String(idx === state.cmdPalette.activeIndex),
    onmouseenter: () => {
      if (state.cmdPalette.activeIndex !== idx) {
        state.cmdPalette.activeIndex = idx;
        for (let j = 0; j < listEl.children.length; j++) {
          listEl.children[j].classList.toggle('active', j === idx);
          listEl.children[j].setAttribute('aria-selected', String(j === idx));
        }
      }
    },
    onclick: guard(() => executeCommandPaletteItem(cmd)),
  },
    h('span', { class: 'cmd-cat' }, cmd.cat),
    h('span', { class: 'cmd-label' }, cmd.label),
    cmd.sub ? h('span', { class: 'cmd-sub' }, cmd.sub) : null,
    cmd.kbd ? h('kbd', { class: 'cmd-kbd' }, cmd.kbd) : null)));
}

function executeCommandPaletteItem(cmd) {
  if (!cmd) return;
  closeCommandPalette();
  recordCmdMru(cmd.id);
  Promise.resolve(cmd.run?.()).catch((err) => toast(`Command failed: ${err.message}`, 3500));
}

function openCommandPalette() {
  const dlg = $('cmdPaletteModal');
  if (!dlg) return;
  state.cmdPalette.query = '';
  state.cmdPalette.activeIndex = 0;
  const inp = $('cmdPaletteInput');
  if (inp) inp.value = '';
  renderCommandPaletteList();
  if (!dlg.open) dlg.showModal();
  setTimeout(() => inp?.focus(), 10);
}

function closeCommandPalette() {
  const dlg = $('cmdPaletteModal');
  if (dlg?.open) dlg.close();
}

function wireCommandPaletteUi() {
  if ($('btnCloseCmdPalette')) $('btnCloseCmdPalette').onclick = closeCommandPalette;
  const inp = $('cmdPaletteInput');
  if (!inp) return;
  let timer = 0;
  inp.oninput = (e) => {
    state.cmdPalette.query = e.target.value || '';
    state.cmdPalette.activeIndex = 0;
    clearTimeout(timer);
    timer = setTimeout(renderCommandPaletteList, 25);
  };
  inp.onkeydown = (e) => {
    const items = state.cmdPalette.items || [];
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      if (!items.length) return;
      state.cmdPalette.activeIndex = (state.cmdPalette.activeIndex + 1) % items.length;
      renderCommandPaletteList();
      $('cmdPaletteList')?.children[state.cmdPalette.activeIndex]?.scrollIntoView({ block: 'nearest' });
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      if (!items.length) return;
      state.cmdPalette.activeIndex = (state.cmdPalette.activeIndex - 1 + items.length) % items.length;
      renderCommandPaletteList();
      $('cmdPaletteList')?.children[state.cmdPalette.activeIndex]?.scrollIntoView({ block: 'nearest' });
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const target = items[state.cmdPalette.activeIndex] || items[0];
      if (target) executeCommandPaletteItem(target);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      closeCommandPalette();
    }
  };
}

boot();
