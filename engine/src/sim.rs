use std::cmp::Ordering;
macro_rules! trace_sim {
    ($self:expr, $phase:expr, $pos:expr, $kind:expr, $detail:expr, $causes:expr $(,)?) => {
        if $self.record_trace {
            $self.push_trace($phase, $pos, $kind, $detail, $causes);
        }
    };
}

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, VecDeque};
use std::hash::{Hash, Hasher};

#[path = "animals.rs"]
mod animals;
#[path = "bedrock_village.rs"]
pub mod bedrock_village;
#[path = "breeding.rs"]
mod breeding;
#[path = "interactions.rs"]
mod interactions;
#[path = "llamas.rs"]
mod llamas;
#[path = "trader_spawner.rs"]
mod trader_spawner;
pub use animals::mixed_dye;
pub use llamas::llama_strength;
pub use interactions::{is_open_water, ridden_jump_scale, AnvilUse, BellState, GrindstoneUse, MountResult, NotePlay, ReelResult, BELL_REVEAL_GT};

use crate::fast_hash::{
    fast_map, fast_set, DenseGrid3D, FastHasher, FastMap, FastSet, PowerScratch,
};
use crate::mechanics::*;
use self::interactions::dist2;
use crate::physics::*;
use crate::storage::{
    brew_recipe_v, campfire_cook_recipe, can_insert_worldly, composter_fill_percent,
    default_max_stack, fuel_burn_ticks_in, insert_one_worldly, jukebox_song_duration_gt,
    smelt_recipe, sync_block_from_inventory, sync_brewing_stand_bottle_props, Inventory, ItemStack,
};
use crate::types::*;
use crate::versions::{MinecraftVersion, VersionRules};
use crate::walls::{wall_shape, WallShape, WALL_SIDES};
use crate::world_logic::{
    Biome, Dimension, Weather,
    analyze_beacons, analyze_conduits, compute_light_grid_with_water_opacity, daylight_detector_signal,
    LightGrid, WorldEnvironment,
};

/// Scheduled tile tick types matching Minecraft Java & Bedrock Editions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum TickKind {
    Repeater = 0,
    Comparator = 1,
    Torch = 2,
    TorchBurnoutRecover = 3,
    ObserverOn = 4,
    ObserverOff = 5,
    LampOff = 6,
    ButtonRelease = 7,
    DropperFire = 8,
    DispenserFire = 9,
    CrafterFire = 10,
    SculkOff = 11,
    SculkCooldownEnd = 12,
    TargetOff = 13,
    LightningRodOff = 14,
    LecternPulseOff = 15,
    LeafDistance = 16,
    ScaffoldingTick = 17,
    ComposterReady = 18,
    TripwireHookOff = 19,
    CrafterDone = 20,
    SculkCatalystReset = 21,
    BigDripleafTilt = 22,
    FireTick = 23,
    FrostedIceMelt = 24,
    CoralDry = 25,
    GravityFall = 26,
    /// Frogspawn hatching, sniffer egg cracking.
    EggHatch = 27,
    /// A pressed plate, tripwire or detector rail looks whether something is still on it.
    SensorCheck = 28,
}

/// Wave 20: Living coral blocks/fans/plants that die after `60..=99` GT out of water.
#[inline]
fn is_living_coral_id(id: &str) -> bool {
    !id.starts_with("dead_")
        && (id.ends_with("_coral_block")
            || id.ends_with("_coral")
            || id.ends_with("_coral_fan")
            || id.ends_with("_coral_wall_fan"))
}

#[inline]
fn is_flammable_odds(b: &Block) -> Option<(u8, u8)> {
    match b {
        Block::Tnt => Some((15, 100)),
        Block::Leaves { .. } => Some((30, 60)),
        Block::Solid { material } => match material {
            Material::OakPlanks | Material::OakLog => Some((5, 20)),
            Material::HayBlock => Some((60, 20)),
            m if m.as_str().ends_with("wool") => Some((30, 60)),
            _ => None,
        },
        Block::Custom { id, .. } => {
            let s = id.as_str();
            if s == "tnt" {
                Some((15, 100))
            } else if s == "hay_block" || s == "dried_kelp_block" || s == "scaffolding" {
                Some((60, 20))
            } else if s.ends_with("_leaves") || s.ends_with("_wool") || s.ends_with("_carpet") || s == "bookshelf" {
                Some((30, 60))
            } else if s.ends_with("_planks")
                || s.ends_with("_log")
                || s.ends_with("_wood")
                || s.ends_with("_fence")
                || s.ends_with("_fence_gate")
                || s == "composter"
                || s == "beehive"
                || s == "bee_nest"
            {
                Some((5, 20))
            } else {
                None
            }
        }
        _ => None,
    }
}

#[inline]
fn helmet_default_durability(item: &str) -> u16 {
    let s = item.strip_prefix("minecraft:").unwrap_or(item);
    if s == "carved_pumpkin" || s.ends_with("_head") || s.ends_with("_skull") {
        u16::MAX
    } else if s.starts_with("leather_") {
        55
    } else if s.starts_with("golden_") {
        77
    } else if s.starts_with("chainmail_") || s.starts_with("iron_") {
        165
    } else if s == "turtle_helmet" {
        275
    } else if s.starts_with("diamond_") {
        363
    } else if s.starts_with("netherite_") {
        407
    } else {
        165
    }
}

#[inline(always)]
const fn tick_kind_bit(kind: TickKind) -> u32 {
    1u32 << (kind as u8)
}

#[inline]
fn furnace_kind_flags(b: &Block) -> Option<(bool, bool)> {
    match b {
        Block::Container {
            kind: ContainerKind::Furnace,
            ..
        } => Some((false, false)),
        Block::Custom { id, .. } if id == "furnace" => Some((false, false)),
        Block::Custom { id, .. } if id == "blast_furnace" => Some((true, false)),
        Block::Custom { id, .. } if id == "smoker" => Some((false, true)),
        _ => None,
    }
}

#[inline]
fn is_brewing_stand_block(b: &Block) -> bool {
    matches!(b, Block::Custom { id, .. } if id == "brewing_stand")
}

#[inline]
fn is_be_or_container_block(b: &Block) -> bool {
    match b {
        Block::Hopper { .. }
        | Block::Dropper { .. }
        | Block::Dispenser { .. }
        | Block::Container { .. } => true,
        Block::Custom { id, .. } => {
            matches!(
                id.as_str(),
                "chest"
                    | "trapped_chest"
                    | "copper_chest"
                    | "blast_furnace"
                    | "smoker"
                    | "furnace"
                    | "composter"
                    | "brewing_stand"
                    | "chiseled_bookshelf"
                    | "jukebox"
                    | "decorated_pot"
                    | "shulker_box"
                    | "barrel"
                    | "crafter"
                    | "shelf"
            ) || id.ends_with("_shulker_box")
                || id.ends_with("_copper_chest")
                || id.ends_with("_shelf")
        }
        _ => false,
    }
}

#[inline]
fn is_crafter(block: &Block) -> bool {
    matches!(block, Block::Container { kind: ContainerKind::Crafter, .. })
        || matches!(block, Block::Custom { id, .. } if id == "crafter")
}

#[inline]
fn crafter_custom_facing(props: &BTreeMap<String, String>) -> Option<Dir> {
    if let Some(ori) = props.get("orientation").map(String::as_str) {
        let head = ori.split('_').next().unwrap_or(ori);
        if let Some(d) = Dir::from_str(head) {
            return Some(d);
        }
    }
    props.get("facing").and_then(|s| Dir::from_str(s))
}

#[inline]
fn is_tripwire_string(b: &Block) -> bool {
    matches!(b, Block::Tripwire { .. })
        || matches!(b, Block::Custom { id, .. } if id == "tripwire" || id == "string")
}

#[inline]
fn is_tripwire_triggered(b: &Block) -> bool {
    matches!(b, Block::Tripwire { triggered: true })
        || matches!(b, Block::Custom { id, props, .. } if (id == "tripwire" || id == "string") && props.get("powered").map(String::as_str) == Some("true"))
}

/// Pre-cached hopper neighborhood descriptor (eliminates per-tick BTreeMap lookups & Block::Custom clones!).
#[derive(Debug, Clone, Copy)]
pub struct CachedHopper {
    pub pos: Pos,
    pub facing: Dir,
    pub dst: Pos,
    pub above: Pos,
    pub dst_slots: u8,
    pub dst_is_shulker: bool,
    pub dst_is_chest: bool,
    pub dst_is_composter: bool,
    pub above_slots: u8,
    pub above_is_furnace: bool,
    pub above_is_brewing: bool,
    pub above_is_bookshelf: bool,
    pub above_is_jukebox: bool,
    pub above_is_chest: bool,
    pub above_is_composter: bool,
    pub sleeping: bool,
}

/// Cached Furnace / BlastFurnace / Smoker descriptor with dirty-gated recipe lookup & Wave 18 P0.4 hot-tick cache!
#[derive(Debug, Clone, Copy)]
pub struct CachedFurnace {
    pub pos: Pos,
    pub is_blast: bool,
    pub is_smoker: bool,
    pub recipe_dirty: bool,
    pub cached_out: Option<&'static str>,
    pub burn: u16,
    pub cook: u16,
    pub cook_total: u16,
    pub fast_active: bool,
}

impl CachedFurnace {
    #[inline(always)]
    pub const fn new(pos: Pos, is_blast: bool, is_smoker: bool, recipe_dirty: bool, cached_out: Option<&'static str>) -> Self {
        Self {
            pos,
            is_blast,
            is_smoker,
            recipe_dirty,
            cached_out,
            burn: 0,
            cook: 0,
            cook_total: if is_blast || is_smoker { 100 } else { 200 },
            fast_active: false,
        }
    }
}

/// Java 1.21 Vault runtime state machine (`inactive <-> active -> unlocking (20 GT) -> ejecting (20 GT/item) -> inactive`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultRuntime {
    /// 0=inactive, 1=active, 2=unlocking, 3=ejecting
    pub state: u8,
    pub timer: u16,
    pub loot_queue: Vec<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScheduledTick {
    pub trigger_gt: u64,
    pub pos: Pos,
    pub seq: u32,
    pub priority: i8,
    pub kind: TickKind,
}

impl Ord for ScheduledTick {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .trigger_gt
            .cmp(&self.trigger_gt)
            .then_with(|| other.priority.cmp(&self.priority))
            .then_with(|| other.seq.cmp(&self.seq))
    }
}

impl PartialOrd for ScheduledTick {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockEvent {
    PistonExtend(Pos),
    PistonRetract(Pos),
}

#[derive(Debug, Clone, PartialEq)]
pub enum SimEvent {
    TorchBurnout { gt: u64, pos: Pos },
    PistonExtend { gt: u64, pos: Pos, moved: usize },
    PistonRetract { gt: u64, pos: Pos, pulled: usize, spit: bool },
    PistonBlocked { gt: u64, pos: Pos },
    ObserverPulse { gt: u64, pos: Pos },
    CopperBulbToggle { gt: u64, pos: Pos, lit: bool },
    DropperTransfer { gt: u64, from: Pos, to: Pos },
    HopperTransfer { gt: u64, from: Pos, to: Pos },
    TntIgnited { gt: u64, pos: Pos },
    Explosion { gt: u64, pos: [f64; 3], blocks_destroyed: usize, entities_pushed: usize },
    WaterFlood { gt: u64, pos: Pos, destroyed: String },
    SculkTriggered { gt: u64, pos: Pos, freq: u8 },
    CrafterCraft { gt: u64, pos: Pos, item: String, count: u16 },
    NoteBlockPlay(NotePlay),
    BellResonate { gt: u64, pos: Pos, raiders_revealed: usize },
}

/// Fine-grained sub-tick causal event for Time-Travel Debugging & "Why Did This Fire?" 3D Backtrace!
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubTickEvent {
    pub gt: u64,
    pub subtick: u32,
    /// 0=Input, 1=TileTick, 2=BlockEvent, 3=BlockEntity/Storage, 4=Physics, 5=InstantProp
    pub phase: u8,
    pub pos: Pos,
    pub kind: String,
    pub detail: String,
    pub causes: Vec<Pos>,
}

/// Live sub-tick execution cursor inside a single Minecraft Game Tick (Phase 1 TileTick -> Phase 2 BlockEvent -> Phase 3 BlockEntity -> Phase 4 Physics).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SubTickStage {
    #[default]
    Idle,
    TileTicks,
    BlockEvents,
    BlockEntities,
    WorldPhysics,
}

impl SubTickStage {
    pub const fn as_str(self) -> &'static str {
        match self {
            SubTickStage::Idle => "idle",
            SubTickStage::TileTicks => "tile_ticks",
            SubTickStage::BlockEvents => "block_events",
            SubTickStage::BlockEntities => "block_entities",
            SubTickStage::WorldPhysics => "world_physics",
        }
    }
}

/// Outcome of a single `step_subtick()` micro-step for live 3D sub-tick debugging in Studio / MCP!
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubTickStepOutcome {
    pub gt: u64,
    pub phase: u8,
    pub phase_name: &'static str,
    pub label: String,
    pub pos: Option<Pos>,
    pub finished_gt: bool,
    pub remaining_in_phase: usize,
    pub stage_after: SubTickStage,
    pub new_events: Vec<SubTickEvent>,
}

/// Multi-Version Minecraft Redstone + 3D Physics, Storage Tech, Fluids, Entities, TNT & Sculk Simulator!
/// Timed chunk-loading ticket (e.g. Java 1.14–26.1 Nether Portal 300-GT 3x3 chunk loader!).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkTicket {
    pub center: (i32, i32),
    pub radius: i32,
    pub remaining_gt: u32,
}

#[inline]
pub(crate) fn entity_container_intersects_block(ent: &Entity, bp: Pos) -> bool {
    if !ent.alive {
        return false;
    }
    let has_inv = matches!(
        ent.kind,
        EntityKind::Minecart {
            variant: MinecartKind::Chest | MinecartKind::Hopper,
            inventory: Some(_),
            ..
        } | EntityKind::Boat {
            inventory: Some(_),
            ..
        }
    );
    if !has_inv {
        return false;
    }
    let hw = ent.half_width();
    let h = ent.height();
    let ex0 = ent.pos[0] - hw;
    let ex1 = ent.pos[0] + hw;
    let ey0 = ent.pos[1];
    let ey1 = ent.pos[1] + h;
    let ez0 = ent.pos[2] - hw;
    let ez1 = ent.pos[2] + hw;
    let bx0 = bp.x as f64;
    let by0 = bp.y as f64;
    let bz0 = bp.z as f64;
    ex1 > bx0 && ex0 < bx0 + 1.0 && ey1 > by0 && ey0 < by0 + 1.0 && ez1 > bz0 && ez0 < bz0 + 1.0
}

#[inline]
fn entity_inventory_ref(ent: &Entity) -> Option<&Inventory> {
    match &ent.kind {
        EntityKind::Minecart {
            variant: MinecartKind::Chest | MinecartKind::Hopper,
            inventory: Some(inv),
            ..
        } => Some(inv),
        EntityKind::Boat {
            inventory: Some(inv),
            ..
        } => Some(inv),
        _ => None,
    }
}

#[inline]
fn entity_inventory_mut(ent: &mut Entity) -> Option<&mut Inventory> {
    match &mut ent.kind {
        EntityKind::Minecart {
            variant: MinecartKind::Chest | MinecartKind::Hopper,
            inventory: Some(inv),
            ..
        } => Some(inv),
        EntityKind::Boat {
            inventory: Some(inv),
            ..
        } => Some(inv),
        _ => None,
    }
}

const WARDEN_MAX_ANGER: u8 = 150;
const WARDEN_EAR_HEIGHT: f64 = 2.465;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PendingVibration {
    /// When it was made, and how far it travels.
    pub emitted_gt: u64,
    pub dist: f64,
    pub arrival_gt: u64,
    pub src: Pos,
    pub target: Pos,
    pub freq: u8,
    pub direct_power: u8,
    pub calibrated: bool,
    /// Set when a Warden is the listener: `(warden id, what it heard)`.
    pub warden: Option<(u32, Option<u32>)>,
}

impl PendingVibration {
    /// A listener follows one vibration at a time. Until the next tick it can still choose another one made in the
    /// same tick: the nearest, and among equally near ones the highest frequency.
    fn gives_way_to(&self, new: &PendingVibration) -> bool {
        self.emitted_gt == new.emitted_gt
            && (new.dist < self.dist || (new.dist == self.dist && new.freq > self.freq))
    }
}

/// Active player/aura status effect tracked by live Beacon (80 GT) and Conduit (40 GT) pulses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveEffect {
    pub kind: String,
    pub amplifier: u8,
    pub ticks_left: u32,
}

/// Active Sculk Catalyst XP charge cursor (`SculkSpreader`) converting `#sculk_replaceable` into `sculk` & sensors!
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SculkChargeCursor {
    pub pos: Pos,
    pub catalyst: Pos,
    pub charge: u16,
    pub decay_delay: u8,
}

/// Java 1.21 Trial Spawner runtime state machine (`waiting_for_players -> active -> waiting_for_reward_ejection -> ejecting_reward -> cooldown`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrialSpawnerRuntime {
    pub state: u8, // 0=waiting_for_players, 1=active, 2=waiting_for_reward_ejection, 3=ejecting_reward, 4=cooldown
    pub timer: u32,
    pub spawned_total: u8,
    pub active_mob_ids: Vec<u32>,
    pub rewards_left: u8,
    pub ominous: bool,
}

/// Wave 17 Perf P0: Inline 24-byte B36 entry caching `progress` & `extending` to skip copy+sort on non-arrival ticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MovingEntry {
    pub pos: Pos,
    pub owner: Pos,
    pub progress: u8,
    pub extending: bool,
}

/// Wave 17 Perf P0/P6: Zero-hash cache-line-resident `Pos -> V` table for small live BE maps (1–12 entries).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmallPosMap<V>(pub Vec<(Pos, V)>);

impl<V> Default for SmallPosMap<V> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<V> SmallPosMap<V> {
    #[inline(always)]
    pub fn new() -> Self {
        Self(Vec::new())
    }
    #[inline(always)]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    #[inline(always)]
    pub fn clear(&mut self) {
        self.0.clear();
    }
    #[inline(always)]
    pub fn get(&self, pos: &Pos) -> Option<&V> {
        for (p, v) in &self.0 {
            if p == pos {
                return Some(v);
            }
        }
        None
    }
    #[inline(always)]
    pub fn get_mut(&mut self, pos: &Pos) -> Option<&mut V> {
        for (p, v) in &mut self.0 {
            if p == pos {
                return Some(v);
            }
        }
        None
    }
    #[inline(always)]
    pub fn insert(&mut self, pos: Pos, val: V) -> Option<V> {
        for (p, v) in &mut self.0 {
            if *p == pos {
                return Some(std::mem::replace(v, val));
            }
        }
        self.0.push((pos, val));
        None
    }
    #[inline(always)]
    pub fn remove(&mut self, pos: &Pos) -> Option<V> {
        if let Some(idx) = self.0.iter().position(|(p, _)| p == pos) {
            Some(self.0.swap_remove(idx).1)
        } else {
            None
        }
    }
}

/// Wave 17 Perf P0: Zero-hash small `Pos` set for transient moving Crafter state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SmallPosSet(pub Vec<Pos>);

impl SmallPosSet {
    #[inline(always)]
    pub fn new() -> Self {
        Self(Vec::new())
    }
    #[inline(always)]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    #[inline(always)]
    pub fn clear(&mut self) {
        self.0.clear();
    }
    #[inline(always)]
    pub fn insert(&mut self, pos: Pos) -> bool {
        if self.0.contains(&pos) {
            false
        } else {
            self.0.push(pos);
            true
        }
    }
    #[inline(always)]
    pub fn remove(&mut self, pos: &Pos) -> bool {
        if let Some(idx) = self.0.iter().position(|p| p == pos) {
            self.0.swap_remove(idx);
            true
        } else {
            false
        }
    }
}

#[inline]
fn is_slippery_block(b: &Block) -> bool {
    match b {
        Block::Slime | Block::Solid { material: Material::Ice } => true,
        Block::Custom { id, .. } => matches!(
            id.as_str(),
            "ice" | "packed_ice" | "blue_ice" | "frosted_ice" | "slime_block"
        ),
        _ => false,
    }
}

#[inline]
fn is_simple_random_tickable(b: &Block) -> bool {
    match b {
        Block::Solid {
            material: Material::Ice | Material::GrassBlock,
        }
        | Block::Container {
            kind: ContainerKind::Cauldron | ContainerKind::CopperChest,
            ..
        }
        | Block::CopperBulb { .. } => true,
        Block::Leaves { persistent: false, distance, .. } => *distance >= 7,
        Block::Custom { id, props, .. } => {
            if id == "cactus" || id == "spawner" {
                false
            } else {
                matches!(
                    id.as_str(),
                    "sugar_cane" | "wheat" | "carrots" | "potatoes" | "beetroots"
                        | "melon_stem" | "pumpkin_stem" | "snow" | "bamboo_sapling" | "bamboo"
                        | "nether_wart" | "cave_vines" | "twisting_vines" | "weeping_vines" | "vine"
                        | "farmland" | "grass_block" | "ice" | "pointed_dripstone" | "budding_amethyst"
                        | "nether_portal" | "azalea" | "flowering_azalea" | "kelp" | "chorus_flower"
                        | "cauldron" | "water_cauldron" | "powder_snow_cauldron"
                        | "turtle_egg" | "sweet_berry_bush" | "cocoa"
                ) || (matches!(id.as_str(), "redstone_ore" | "deepslate_redstone_ore")
                    && props.get("lit").map(String::as_str) == Some("true"))
                    || id.ends_with("_sapling")
                    || b.is_decaying_leaf()
                    || (!id.starts_with("waxed_")
                        && !id.starts_with("oxidized_")
                        && (id.contains("copper") || id == "lightning_rod" || id.ends_with("_lightning_rod")))
            }
        }
        _ => false,
    }
}

const EPM_ITEM: u8 = 1 << 0;
const EPM_CONTAINER_ENT: u8 = 1 << 1;
const EPM_ENDER_PEARL: u8 = 1 << 2;
const EPM_END_CRYSTAL: u8 = 1 << 3;
const EPM_MOB: u8 = 1 << 4;
const EPM_ITEM_FRAME: u8 = 1 << 5;
const EPM_MINECART: u8 = 1 << 6;
/// A mob or fishing bobber that `tick_living_extras` drives.
const EPM_LIVE_EXTRA: u8 = 1 << 7;

#[inline]
fn compute_entity_presence_mask(entities: &[Entity]) -> u8 {
    let mut m = 0u8;
    for e in entities {
        if !e.alive {
            continue;
        }
        match e.kind {
            EntityKind::Item { .. } => m |= EPM_ITEM,
            EntityKind::Mob { mob_type, baby, .. } => {
                m |= EPM_MOB;
                if mob_type.is_mount()
                    || matches!(
                        mob_type,
                        MobKind::Tadpole | MobKind::WanderingTrader | MobKind::Vindicator | MobKind::Bat
                    )
                    || (baby && mob_type.grows_up() && mob_type != MobKind::Turtle)
                {
                    m |= EPM_LIVE_EXTRA;
                }
            }
            EntityKind::Projectile { kind: ProjectileKind::FishingBobber, .. } => m |= EPM_LIVE_EXTRA,
            EntityKind::ItemFrame { .. } => m |= EPM_ITEM_FRAME,
            EntityKind::Minecart {
                variant,
                ref inventory,
                ..
            } => {
                m |= EPM_MINECART;
                if matches!(variant, MinecartKind::Chest | MinecartKind::Hopper) && inventory.is_some() {
                    m |= EPM_CONTAINER_ENT;
                }
            }
            EntityKind::Boat { inventory: Some(_), .. } => m |= EPM_CONTAINER_ENT,
            EntityKind::Projectile { kind: ProjectileKind::EnderPearl, .. } => m |= EPM_ENDER_PEARL,
            EntityKind::EndCrystal { .. } => m |= EPM_END_CRYSTAL,
            _ => {}
        }
    }
    m
}

/// Wave 17 Perf P1: Full thread-local buffer pool recycling `fast_grid`, `pending_tick_bits`, `PowerScratch`,
/// `tick_wheel`, `dust_graph`, and ALL hot `Vec` scratchpads across short-lived `Simulator::from_circuit_version` instances!
struct RecycledSimBufs {
    fast_grid: DenseGrid3D<FastCell>,
    pending_tick_bits: DenseGrid3D<u32>,
    clean_fg_bounds: Option<(Pos, Pos)>,
    clean_ptb_bounds: Option<(Pos, Pos)>,
    scratch: PowerScratch,
    tick_wheel: [Vec<ScheduledTick>; 32],
    dust_graph: DustGraph,
    block_events: VecDeque<BlockEvent>,
    retracting_pistons: Vec<(Pos, u64)>,
    moving_inventories: SmallPosMap<Inventory>,
    moving_furnace_state: SmallPosMap<(u16, u16)>,
    moving_furnace_recipe: SmallPosMap<(Option<&'static str>, bool)>,
    furnace_state: SmallPosMap<(u16, u16)>,
    cached_t_junction_rails: Vec<(Pos, RailAxis, RailAxis)>,
    cached_entity_sensors: Vec<Pos>,
    dirty_sync_indices: Vec<u32>,
    due_buf: Vec<ScheduledTick>,
    newly_changed_buf: Vec<Pos>,
    dust_changed_buf: Vec<Pos>,
    rail_changed_buf: Vec<Pos>,
    pending_vibs_buf: Vec<(Pos, u8)>,
    moving_positions_buf: Vec<Pos>,
    moving_entries: Vec<MovingEntry>,
    piston_changed_buf: Vec<Pos>,
    piston_moved_buf: Vec<(Pos, Block)>,
    piston_moved_inv_buf: Vec<(Pos, Inventory)>,
    piston_moved_be_buf: Vec<(Pos, Option<(u16, u16)>, Option<(Option<&'static str>, bool)>, Option<(u8, u16)>, bool)>,
    leaf_ch_buf: Vec<Pos>,
    be_changed_buf: Vec<Pos>,
    be_inv_changed_buf: Vec<Pos>,
    phys_changed_buf: Vec<Pos>,
    phys_vibs_buf: Vec<(Pos, u8)>,
    cached_powered_rails: Vec<CachedPoweredRail>,
    cached_hoppers: Vec<CachedHopper>,
    cached_furnaces: Vec<CachedFurnace>,
    cached_random_tickables: Vec<Pos>,
    dep_check_buf: Vec<Pos>,
}

thread_local! {
    static SIM_BUF_POOL: RefCell<Vec<RecycledSimBufs>> = const { RefCell::new(Vec::new()) };
}

/// Result of `Simulator::villager_trade` (exact Mojang curing discount & demand pricing).
#[derive(Debug, Clone)]
pub struct VillagerTradeResult {
    pub profession: Option<String>,
    pub workstation_pos: Option<Pos>,
    pub effective_price: u8,
    pub cured_count: u8,
    pub major_positive: i32,
    pub trade_uses: u16,
    pub max_trade_uses: u16,
    pub restocks_today: u8,
    pub locked_out: bool,
}

#[derive(Debug, Clone)]
pub struct Simulator {
    pub gt: u64,
    pub version: MinecraftVersion,
    pub rules: VersionRules,
    pub world_time: u64,
    pub environment: WorldEnvironment,
    pub blocks: BTreeMap<Pos, Block>,
    /// Core waterlogged block coordinates (`Trapdoor`, `TopSlab`, `Rail`, `SculkSensor`, `Chest`, `CopperChest`).
    pub waterlogged: BTreeSet<Pos>,
    pub inventories: BTreeMap<Pos, Inventory>,
    pub entities: Vec<Entity>,
    pub next_entity_id: u32,
    pub fluid_bounds: Bounds,
    /// Inputs change like blocks set by a command: sculk sensors do not hear them.
    pub silent_inputs: bool,
    pub inputs: Vec<Port>,
    pub outputs: Vec<Port>,
    pub tick_queue: BinaryHeap<ScheduledTick>,
    pub tick_wheel: [Vec<ScheduledTick>; 32],
    pub tick_wheel_max_due: [u64; 32],
    pub tick_wheel_mask: u32,
    pub pending_ticks: FastSet<(Pos, TickKind)>,
    pub pending_tick_bits: DenseGrid3D<u32>,
    pub pending_tick_causes: FastMap<(Pos, TickKind), Pos>,
    pub block_events: VecDeque<BlockEvent>,
    /// Wave 17 Perf P0: lazily allocated overflow dedup set only when `block_events.len() > 16` (0 heap allocs for normal circuits!).
    pub pending_block_events_overflow: Option<FastSet<BlockEvent>>,
    pub pending_be_causes: FastMap<BlockEvent, Pos>,
    /// Tracks pistons currently completing their 2-GT (Java) / 3-GT (Bedrock) retraction cooldown so they cannot re-extend or be pushed mid-retraction!
    /// Wave 16 Perf P0: inline small `Vec` avoids `FastMap` hashing & allocation on every flying-machine stroke!
    pub retracting_pistons: Vec<(Pos, u64)>,
    /// `(warden id, tick)`: a Warden hears nothing new until that tick (40 after the last sound).
    pub warden_deaf_until: Vec<(u32, u64)>,
    pub next_seq: u32,
    pub torch_toggles: FastMap<Pos, VecDeque<u64>>,
    pub burned_out_torches: FastSet<Pos>,
    pub crafter_powered: FastSet<Pos>,
    /// Tracks redstone power edge state of Trapdoors/Doors/FenceGates so Wind Charge toggles aren't reverted on the same tick!
    pub door_powered: FastSet<Pos>,
    pub moving_entries: Vec<MovingEntry>,
    /// Preserves container inventories in-flight inside B36 MovingPistons (Bedrock & Carpet movableBlockEntities!).
    pub moving_inventories: SmallPosMap<Inventory>,
    /// Preserves active Furnace / BlastFurnace / Smoker `(burn_remaining_gt, cook_progress_gt)` in-flight inside B36!
    pub moving_furnace_state: SmallPosMap<(u16, u16)>,
    /// Wave 17 Perf P6: preserves Furnace `(cached_out, recipe_dirty)` across B36 moves!
    pub moving_furnace_recipe: SmallPosMap<(Option<&'static str>, bool)>,
    /// Preserves active Brewing Stand `(fuel_charges, brew_ticks_left)` in-flight inside B36!
    pub moving_brewing_state: SmallPosMap<(u8, u16)>,
    /// Preserves Crafter rising-edge power latch in-flight inside B36!
    pub moving_crafter_powered: SmallPosSet,
    /// Phase 3 Furnace / BlastFurnace / Smoker state `(burn_remaining_gt, cook_progress_gt)`.
    pub furnace_state: SmallPosMap<(u16, u16)>,
    /// Phase 3d Brewing Stand state `(fuel_charges, brew_ticks_left)`.
    pub brewing_state: FastMap<Pos, (u8, u16)>,
    /// Wave 16 Phase 3e: Campfire 4 cooking slots `[Option<(raw_item, cook_gt)> ; 4]` (600 GT cook; -2/GT unlit cooldown).
    pub campfire_state: FastMap<Pos, [Option<(String, u16)>; 4]>,
    /// Wave 17 Gap #1: Per-spawner `BaseSpawner` countdown delay (`20` initial, `200..=799` after wave; freezes when player > 16 blk).
    pub spawner_delay: FastMap<Pos, u16>,
    /// Wave 17 Gap #7: Active Jukebox `ticks_left` countdown (while > 0: `playing="true"`, weak power 15, Hopper extraction locked!).
    pub jukebox_state: FastMap<Pos, u32>,
    /// Wave 16: Recorded End Portal entity transfers `(portal_pos, entity_kind)`.
    pub end_portal_transfers: Vec<(Pos, String)>,
    /// Wave 16: Active End Exit Portal 4-crystal Dragon respawn countdown (200 GT -> 0).
    pub dragon_respawn_timer: u16,
    /// Wave 16: Count of completed Ender Dragon respawn rituals.
    pub dragon_respawns: u32,
    /// Wave 20: Player Mending tool durability damage (repaired at 2 durability per XP orb collected),
    /// overflow XP collected, Axolotl Assist Regeneration ticks (capped at 2400 GT), and Mining Fatigue ticks.
    pub player_mending_damage: u16,
    pub player_xp_collected: u32,
    /// Bells that are shaking or resonating.
    pub bell_states: Vec<BellState>,
    pub trader_spawner: trader_spawner::TraderSpawner,
    /// Empty unless this is Bedrock and villagers live here.
    pub bedrock_villages: bedrock_village::Villages,
    /// The mob each full conduit has locked on to.
    pub conduit_targets: Vec<(Pos, u32)>,
    pub last_note_played: Option<NotePlay>,
    pub player_regeneration_ticks: u16,
    pub player_mining_fatigue_ticks: u16,
    /// Sculk Shrieker warning counter (4th vibration summons a Warden!).
    pub shrieker_warnings: u8,
    /// Per-Shrieker 90-GT shriek cooldown (`until_gt`).
    pub shrieker_cooldown: FastMap<Pos, u64>,
    /// In-flight Sculk vibrations obeying exact vanilla `floor(dist)` GT travel delay!
    pub pending_vibrations: Vec<PendingVibration>,
    /// When a pressed plate, tripwire or detector rail looks at what is on it again.
    pub sensor_hold_until: FastMap<Pos, u64>,
    pub events: Vec<SimEvent>,
    pub explosions: Vec<ExplosionRecord>,
    pub water_floods: Vec<WaterFloodRecord>,
    /// Coordinates where thrown/stasis Ender Pearls triggered teleports!
    pub pearl_teleports: Vec<[f64; 3]>,
    /// Chunks `(cx, cz)` kept entity-ticking by live Ender Pearls (Java 1.21.2+) or active Nether Portal tickets (Java 1.14–26.1)!
    pub loaded_chunks: FastSet<(i32, i32)>,
    /// Active timed chunk tickets (e.g. 300-GT Nether Portal 3x3 chunk loader).
    pub chunk_tickets: Vec<ChunkTicket>,
    /// Per-entity runtime metadata (portal cooldown, Wither/Powder Snow freeze, Stray conversion, Piglin barter, Wind Launch Y, armor, fall distance).
    pub entity_meta: FastMap<u32, EntityMeta>,
    /// Live Beacon / Conduit status effects applied to player/aura targets.
    pub active_effects: Vec<ActiveEffect>,
    /// Active Sculk Catalyst XP charge spread cursors.
    pub sculk_cursors: Vec<SculkChargeCursor>,
    /// Java 1.21 Trial Spawner runtime states keyed by spawner position.
    pub trial_spawner_state: FastMap<Pos, TrialSpawnerRuntime>,
    /// Java 1.21 Vault permanent per-player rewarded registry keyed by vault position.
    pub vault_rewarded: FastMap<Pos, Vec<String>>,
    /// Java 1.21 Vault live unlock/eject/proximity state machine keyed by vault position.
    pub vault_state: FastMap<Pos, VaultRuntime>,
    pub record_events: bool,
    pub record_trace: bool,
    pub trace: Vec<SubTickEvent>,
    pub current_subtick: u32,
    /// Live sub-tick debugger cursor (`Idle` during normal full-GT stepping -> zero overhead!).
    pub subtick_stage: SubTickStage,
    pub pending_subtick_tiles: VecDeque<ScheduledTick>,
    pub subtick_be_guard: usize,
    pub burnout_count: u32,
    pub piston_blocked_count: u32,
    pub items_lost: u32,
    /// Optional PRNG seed for testing Bedrock Edition random simultaneous piston order!
    pub bedrock_rng_state: u64,
    /// Deterministic SplitMix64 state for random-tick world updates (crops, cactus, grass, ice).
    pub world_rng_state: u64,
    /// Fast presence flags grouped contiguously (8 Phase-4 + 4 Phase-3) so LLVM fuses them into 1 u64 / u32 load!
    pub has_falling: bool,
    pub has_fluids: bool,
    pub has_entity_sensors: bool,
    pub has_random_tickables: bool,
    pub has_daylight_detectors: bool,
    pub has_beacons: bool,
    pub has_conduits: bool,
    pub has_trial_spawners: bool,
    pub has_moving_pistons: bool,
    pub has_hoppers: bool,
    pub has_furnaces: bool,
    pub has_brewing_stands: bool,
    pub has_bubble_bases: bool,
    pub has_sculk_sensors: bool,
    pub has_powered_rails: bool,
    pub has_wallstone: bool,
    pub has_observers: bool,
    pub has_qc_blocks: bool,
    pub has_comparators: bool,
    pub has_chests: bool,
    pub has_dirt: bool,
    pub has_grass_block: bool,
    pub has_cactus: bool,
    pub has_dust: bool,
    pub has_nether_portal: bool,
    pub has_end_portal: bool,
    pub has_sculk_catalysts: bool,
    pub has_big_dripleaves: bool,
    pub has_tripwire_hooks: bool,
    pub has_redstone_ore: bool,
    pub has_campfires: bool,
    pub has_sponges: bool,
    pub has_zero_tick_plants: bool,
    pub has_pale_garden_blocks: bool,
    pub has_vaults: bool,
    pub has_dependents: bool,
    pub has_slippery_blocks: bool,
    /// Cached CSR dust topology graph + L1-resident `FastCell` mirror + dirty-flagged LightGrid + cached positions + reusable scratchpads!
    pub dust_graph: DustGraph,
    pub dust_graph_dirty: bool,
    pub dust_positions_dirty: bool,
    pub rail_cache_dirty: bool,
    pub physics_cache_dirty: bool,
    pub fast_grid: DenseGrid3D<FastCell>,
    pub fast_grid_valid: bool,
    /// Deferred `blocks` BTreeMap sync for high-throughput batch/bench loops (flushed via `flush_fast_grid_to_blocks`).
    pub defer_block_sync: bool,
    /// Wave 18 P0.3: Deferred B36 `MovingPiston { progress }` writes inside `step_ticks(N)` (flushed once on exit!).
    defer_b36_progress: bool,
    dirty_sync_indices: Vec<u32>,
    pub rail_direct_mask: u64,
    pub rail_direct_mask_valid: bool,
    pub track_dirty: bool,
    pub dirty_orig: FastMap<Pos, Option<Block>>,
    pub cached_powered_rails: Vec<CachedPoweredRail>,
    pub cached_t_junction_rails: Vec<(Pos, RailAxis, RailAxis)>,
    pub cached_flowers: Vec<Pos>,
    pub cached_beehives: Vec<Pos>,
    pub cached_turtle_eggs: Vec<Pos>,
    pub cached_entity_sensors: Vec<Pos>,
    pub cached_hoppers: Vec<CachedHopper>,
    pub cached_furnaces: Vec<CachedFurnace>,
    pub cached_brewing_stands: Vec<Pos>,
    pub cached_cacti: Vec<Pos>,
    pub cached_spawners: Vec<(Pos, String)>,
    pub cached_random_tickables: Vec<Pos>,
    pub be_cache_dirty: bool,
    pub rt_cache_dirty: bool,
    pub hoppers_need_wake: bool,
    pub all_hoppers_sleeping: bool,
    pub furnaces_need_wake: bool,
    pub furnaces_recipes_dirty: bool,
    pub all_furnaces_sleeping: bool,
    pub brewing_need_wake: bool,
    pub all_brewing_sleeping: bool,
    pub entity_meta_flags: u8,
    pub entity_presence_mask: u8,
    pub hopper_bbox: Option<(Pos, Pos)>,
    pub rail_bbox: Option<(Pos, Pos)>,
    pub comparator_bbox: Option<(Pos, Pos)>,
    pub dependent_bbox: Option<(Pos, Pos)>,
    pub light_cache: Option<LightGrid>,
    pub light_cache_dirty: bool,
    pub scratch: PowerScratch,
    due_buf: Vec<ScheduledTick>,
    newly_changed_buf: Vec<Pos>,
    dust_changed_buf: Vec<Pos>,
    rail_changed_buf: Vec<Pos>,
    pending_vibs_buf: Vec<(Pos, u8)>,
    moving_positions_buf: Vec<Pos>,
    hoppers_eligible_suck_buf: Vec<Pos>,
    piston_changed_buf: Vec<Pos>,
    piston_moved_buf: Vec<(Pos, Block)>,
    piston_moved_inv_buf: Vec<(Pos, Inventory)>,
    piston_moved_be_buf: Vec<(Pos, Option<(u16, u16)>, Option<(Option<&'static str>, bool)>, Option<(u8, u16)>, bool)>,
    leaf_ch_buf: Vec<Pos>,
    phys_changed_buf: Vec<Pos>,
    phys_vibs_buf: Vec<(Pos, u8)>,
    phys_extra_buf: PhysicsStepExtra,
    be_changed_buf: Vec<Pos>,
    be_inv_changed_buf: Vec<Pos>,
    /// Dust whose power changed while the circuit was loaded; empty once it runs.
    lit_at_start: Vec<Pos>,
    /// The Java piston whose push is being carried out. It counts as extended only afterwards, so it misses these updates.
    pushing_piston: Option<Pos>,
    /// Pistons that a sculk sensor moves: it acts after the pistons of a tick, so they start in the next one.
    held_block_events: Vec<BlockEvent>,
    dep_check_buf: Vec<Pos>,
}

impl Drop for Simulator {
    fn drop(&mut self) {
        if self.fast_grid_valid && !self.fast_grid.is_empty() && self.fast_grid.len() <= 65_536 {
            let mut fg = std::mem::replace(&mut self.fast_grid, DenseGrid3D::empty());
            // Wave 20 Perf P1.4: Lower sparse-clear threshold (> 256 && blocks*4 < fg) so medium sparse worlds skip memset!
            let clean_fg_bounds = if fg.len() > 256 && self.blocks.len().saturating_mul(4) < fg.len() {
                for &p in self.blocks.keys() {
                    fg.set_if_in_bounds(p, FastCell::AIR);
                }
                for &idx in &self.dirty_sync_indices {
                    if (idx as usize) < fg.len() {
                        *fg.get_idx_mut(idx as usize) = FastCell::AIR;
                    }
                }
                let fb = fg.bounds();
                Some((fb.min, fb.max))
            } else {
                None
            };
            let mut ptb = std::mem::replace(&mut self.pending_tick_bits, DenseGrid3D::empty());
            let mut tick_wheel = std::mem::replace(&mut self.tick_wheel, std::array::from_fn(|_| Vec::new()));
            let clean_ptb_bounds = if !ptb.is_empty()
                && self.pending_ticks.is_empty()
                && self.tick_queue.is_empty()
            {
                // Wave 19 Perf P0.7: Clear the 1-5 live bits remaining in `tick_wheel` so `clean_ptb_bounds`
                // hits 100% across all 500 benchmark Simulator cycles (eliminates 500 × 6-18 KB memsets)!
                let mut wm = self.tick_wheel_mask;
                while wm != 0 {
                    let s = wm.trailing_zeros() as usize;
                    wm &= wm - 1;
                    for t in &tick_wheel[s] {
                        if let Some(slot) = ptb.get_mut(t.pos) {
                            *slot = 0;
                        }
                    }
                }
                let pb = ptb.bounds();
                Some((pb.min, pb.max))
            } else {
                None
            };
            let mut scratch = std::mem::take(&mut self.scratch);
            scratch.clear_targets();
            scratch.clear_targets_idx();
            for slot in &mut tick_wheel {
                if slot.capacity() > 4096 {
                    *slot = Vec::new();
                } else {
                    slot.clear();
                }
            }
            let mut dust_graph = std::mem::take(&mut self.dust_graph);
            dust_graph.clear_retaining_capacity();
            let mut block_events = std::mem::take(&mut self.block_events);
            block_events.clear();
            let mut retracting_pistons = std::mem::take(&mut self.retracting_pistons);
            retracting_pistons.clear();
            let mut moving_inventories = std::mem::take(&mut self.moving_inventories);
            moving_inventories.clear();
            let mut moving_furnace_state = std::mem::take(&mut self.moving_furnace_state);
            moving_furnace_state.clear();
            let mut moving_furnace_recipe = std::mem::take(&mut self.moving_furnace_recipe);
            moving_furnace_recipe.clear();
            let mut furnace_state = std::mem::take(&mut self.furnace_state);
            furnace_state.clear();
            let mut cached_t_junction_rails = std::mem::take(&mut self.cached_t_junction_rails);
            cached_t_junction_rails.clear();
            let mut cached_entity_sensors = std::mem::take(&mut self.cached_entity_sensors);
            cached_entity_sensors.clear();
            let mut dirty_sync_indices = std::mem::take(&mut self.dirty_sync_indices);
            dirty_sync_indices.clear();
            let take_vec = |v: &mut Vec<Pos>| {
                let mut out = std::mem::take(v);
                if out.capacity() > 4096 { out = Vec::new(); } else { out.clear(); }
                out
            };
            let mut due_buf = std::mem::take(&mut self.due_buf);
            if due_buf.capacity() > 4096 { due_buf = Vec::new(); } else { due_buf.clear(); }
            let newly_changed_buf = take_vec(&mut self.newly_changed_buf);
            let dust_changed_buf = take_vec(&mut self.dust_changed_buf);
            let rail_changed_buf = take_vec(&mut self.rail_changed_buf);
            let mut pending_vibs_buf = std::mem::take(&mut self.pending_vibs_buf);
            pending_vibs_buf.clear();
            let moving_positions_buf = take_vec(&mut self.moving_positions_buf);
            let mut moving_entries = std::mem::take(&mut self.moving_entries);
            moving_entries.clear();
            let piston_changed_buf = take_vec(&mut self.piston_changed_buf);
            let mut piston_moved_buf = std::mem::take(&mut self.piston_moved_buf);
            piston_moved_buf.clear();
            let mut piston_moved_inv_buf = std::mem::take(&mut self.piston_moved_inv_buf);
            piston_moved_inv_buf.clear();
            let mut piston_moved_be_buf = std::mem::take(&mut self.piston_moved_be_buf);
            piston_moved_be_buf.clear();
            let leaf_ch_buf = take_vec(&mut self.leaf_ch_buf);
            let be_changed_buf = take_vec(&mut self.be_changed_buf);
            let be_inv_changed_buf = take_vec(&mut self.be_inv_changed_buf);
            let phys_changed_buf = take_vec(&mut self.phys_changed_buf);
            let mut phys_vibs_buf = std::mem::take(&mut self.phys_vibs_buf);
            phys_vibs_buf.clear();
            let mut cached_powered_rails = std::mem::take(&mut self.cached_powered_rails);
            cached_powered_rails.clear();
            let mut cached_hoppers = std::mem::take(&mut self.cached_hoppers);
            cached_hoppers.clear();
            let mut cached_furnaces = std::mem::take(&mut self.cached_furnaces);
            cached_furnaces.clear();
            let cached_random_tickables = take_vec(&mut self.cached_random_tickables);
            let dep_check_buf = take_vec(&mut self.dep_check_buf);
            let _ = SIM_BUF_POOL.try_with(|pool| {
                let mut v = pool.borrow_mut();
                if v.len() < 4 {
                    v.push(RecycledSimBufs {
                        fast_grid: fg,
                        pending_tick_bits: ptb,
                        clean_fg_bounds,
                        clean_ptb_bounds,
                        scratch,
                        tick_wheel,
                        dust_graph,
                        block_events,
                        retracting_pistons,
                        moving_inventories,
                        moving_furnace_state,
                        moving_furnace_recipe,
                        furnace_state,
                        cached_t_junction_rails,
                        cached_entity_sensors,
                        dirty_sync_indices,
                        due_buf,
                        newly_changed_buf,
                        dust_changed_buf,
                        rail_changed_buf,
                        pending_vibs_buf,
                        moving_positions_buf,
                        moving_entries,
                        piston_changed_buf,
                        piston_moved_buf,
                        piston_moved_inv_buf,
                        piston_moved_be_buf,
                        leaf_ch_buf,
                        be_changed_buf,
                        be_inv_changed_buf,
                        phys_changed_buf,
                        phys_vibs_buf,
                        cached_powered_rails,
                        cached_hoppers,
                        cached_furnaces,
                        cached_random_tickables,
                        dep_check_buf,
                    });
                }
            });
        }
    }
}

/// Squared distance between two blocks.
fn block_dist2(a: Pos, b: Pos) -> i64 {
    let d = |x: i32, y: i32| (x as i64 - y as i64).pow(2);
    d(a.x, b.x) + d(a.y, b.y) + d(a.z, b.z)
}

/// Whether what this block hangs on or stands on no longer holds it.
fn lost_support(blocks: &BTreeMap<Pos, Block>, pos: Pos, rules: VersionRules) -> bool {
    let blk = get_block(blocks, pos);
    let Some(sup_dir) = blk.support_dir_in(rules) else {
        return false;
    };
    let sup_blk = get_block(blocks, pos.offset(sup_dir));
    let ok = if matches!(blk, Block::Custom { id, .. } if id == "cocoa") {
        matches!(
            sup_blk,
            Block::Custom { id, .. }
                if matches!(
                    id.as_str(),
                    "jungle_log" | "stripped_jungle_log" | "jungle_wood" | "stripped_jungle_wood"
                )
        )
    } else if matches!(blk, Block::Custom { id, .. } if id.ends_with("_trapdoor")) {
        // Slabs and stairs hold a trapdoor as well, whichever way they stand.
        sup_blk.has_sturdy_face_in(sup_dir.opposite(), rules)
            || sup_blk.kind_name().ends_with("slab")
            || sup_blk.kind_name().ends_with("stairs")
    } else if sup_dir == Dir::Down {
        if matches!(blk, Block::Torch { .. }) {
            sup_blk.has_center_top_in(rules)
        } else {
            sup_blk.has_sturdy_top_in(rules)
        }
    } else {
        sup_blk.has_sturdy_face_in(sup_dir.opposite(), rules)
    };
    !ok
}

impl Simulator {
    pub fn from_circuit(circuit: &Circuit) -> Self {
        Self::from_circuit_version(circuit, circuit.version)
    }

    pub fn from_circuit_version(circuit: &Circuit, version: MinecraftVersion) -> Self {
        let mut rules = version.rules();
        let env = circuit.effective_environment();
        if let Some(mbe) = env.movable_block_entities {
            rules.movable_tile_entities = mbe;
        }
        let b = circuit.bounds().unwrap_or(Bounds::new(Pos::new(0, 0, 0), Pos::new(8, 8, 8)));
        let fluid_bounds = Bounds::new(
            b.min.add(-6, -6, -6),
            b.max.add(6, 6, 6),
        );
        let max_eid = circuit.entities.iter().map(|e| e.id).max().unwrap_or(0);
        let recycled = SIM_BUF_POOL.try_with(|pool| pool.borrow_mut().pop()).ok().flatten();
        let rb = if let Some(mut rb) = recycled {
            rb.scratch.reset_bounds(Bounds::new(b.min.add(-2, -2, -2), b.max.add(2, 2, 2)));
            rb
        } else {
            RecycledSimBufs {
                fast_grid: DenseGrid3D::empty(),
                pending_tick_bits: DenseGrid3D::empty(),
                clean_fg_bounds: None,
                clean_ptb_bounds: None,
                scratch: PowerScratch::with_dirty_bounds_padded(b, 2),
                tick_wheel: std::array::from_fn(|_| Vec::new()),
                dust_graph: DustGraph::default(),
                block_events: VecDeque::new(),
                retracting_pistons: Vec::new(),
                moving_inventories: SmallPosMap::new(),
                moving_furnace_state: SmallPosMap::new(),
                moving_furnace_recipe: SmallPosMap::new(),
                furnace_state: SmallPosMap::new(),
                cached_t_junction_rails: Vec::new(),
                cached_entity_sensors: Vec::new(),
                dirty_sync_indices: Vec::new(),
                due_buf: Vec::with_capacity(16),
                newly_changed_buf: Vec::with_capacity(32),
                dust_changed_buf: Vec::new(),
                rail_changed_buf: Vec::new(),
                pending_vibs_buf: Vec::new(),
                moving_positions_buf: Vec::new(),
                moving_entries: Vec::new(),
                piston_changed_buf: Vec::new(),
                piston_moved_buf: Vec::new(),
                piston_moved_inv_buf: Vec::new(),
                piston_moved_be_buf: Vec::new(),
                leaf_ch_buf: Vec::new(),
                be_changed_buf: Vec::new(),
                be_inv_changed_buf: Vec::new(),
                phys_changed_buf: Vec::new(),
                phys_vibs_buf: Vec::new(),
                cached_powered_rails: Vec::new(),
                cached_hoppers: Vec::new(),
                cached_furnaces: Vec::new(),
                cached_random_tickables: Vec::new(),
                dep_check_buf: Vec::new(),
            }
        };
        let clean_fg_bounds = rb.clean_fg_bounds;
        let clean_ptb_bounds = rb.clean_ptb_bounds;
        let mut sim = Self {
            gt: 0,
            version,
            rules,
            world_time: env.time_of_day as u64,
            environment: env,
            blocks: circuit.blocks.clone(),
            waterlogged: circuit.waterlogged.clone(),
            inventories: circuit.inventories.clone(),
            entities: circuit.entities.clone(),
            next_entity_id: max_eid + 1,
            fluid_bounds,
            silent_inputs: false,
            inputs: circuit.inputs.clone(),
            outputs: circuit.outputs.clone(),
            tick_queue: BinaryHeap::new(),
            tick_wheel: rb.tick_wheel,
            tick_wheel_max_due: [0; 32],
            tick_wheel_mask: 0,
            pending_ticks: fast_set(),
            pending_tick_bits: rb.pending_tick_bits,
            pending_tick_causes: fast_map(),
            block_events: rb.block_events,
            pending_block_events_overflow: None,
            pending_be_causes: fast_map(),
            retracting_pistons: rb.retracting_pistons,
            next_seq: 0,
            torch_toggles: fast_map(),
            burned_out_torches: fast_set(),
            crafter_powered: fast_set(),
            door_powered: fast_set(),
            moving_entries: rb.moving_entries,
            moving_inventories: rb.moving_inventories,
            moving_furnace_state: rb.moving_furnace_state,
            moving_furnace_recipe: rb.moving_furnace_recipe,
            moving_brewing_state: SmallPosMap::new(),
            moving_crafter_powered: SmallPosSet::new(),
            furnace_state: rb.furnace_state,
            brewing_state: fast_map(),
            campfire_state: fast_map(),
            spawner_delay: fast_map(),
            jukebox_state: fast_map(),
            end_portal_transfers: Vec::new(),
            dragon_respawn_timer: 0,
            dragon_respawns: 0,
            player_mending_damage: 0,
            player_xp_collected: 0,
            bell_states: Vec::new(),
            trader_spawner: Default::default(),
            bedrock_villages: Default::default(),
            conduit_targets: Vec::new(),
            last_note_played: None,
            player_regeneration_ticks: 0,
            player_mining_fatigue_ticks: 0,
            shrieker_warnings: 0,
            shrieker_cooldown: fast_map(),
            pending_vibrations: Vec::new(),
            warden_deaf_until: Vec::new(),
            sensor_hold_until: fast_map(),
            events: Vec::new(),
            explosions: Vec::new(),
            water_floods: Vec::new(),
            pearl_teleports: Vec::new(),
            loaded_chunks: fast_set(),
            chunk_tickets: Vec::new(),
            entity_meta: {
                let mut em = fast_map();
                for (&eid, meta) in &circuit.entity_meta {
                    em.insert(eid, meta.clone());
                }
                // A circuit may name a rider only on its mount; the rider has to know it is riding too.
                for (&eid, meta) in &circuit.entity_meta {
                    for rider in [meta.passenger, meta.passenger2].into_iter().flatten() {
                        let seat = &mut em.entry(rider).or_insert_with(EntityMeta::default).vehicle;
                        *seat = seat.or(Some(eid));
                    }
                }
                em
            },
            active_effects: Vec::new(),
            sculk_cursors: Vec::new(),
            trial_spawner_state: fast_map(),
            vault_rewarded: fast_map(),
            vault_state: fast_map(),
            record_events: false,
            record_trace: false,
            trace: Vec::new(),
            current_subtick: 0,
            subtick_stage: SubTickStage::Idle,
            pending_subtick_tiles: VecDeque::new(),
            subtick_be_guard: 0,
            burnout_count: 0,
            piston_blocked_count: 0,
            items_lost: 0,
            bedrock_rng_state: if rules.bedrock_random_order {
                0x5EED_BED0_0000_0001
            } else {
                0
            },
            world_rng_state: 0x5EED_CAFE_1234_5678,
            has_falling: false,
            has_fluids: false,
            has_bubble_bases: false,
            has_entity_sensors: false,
            has_hoppers: false,
            has_sculk_sensors: false,
            has_powered_rails: false,
            has_moving_pistons: false,
            has_daylight_detectors: false,
            has_random_tickables: false,
            has_furnaces: false,
            has_brewing_stands: false,
            has_wallstone: false,
            has_observers: false,
            has_qc_blocks: false,
            has_comparators: false,
            has_chests: false,
            has_dirt: false,
            has_grass_block: false,
            has_cactus: false,
            has_dust: false,
            has_nether_portal: false,
            has_end_portal: false,
            has_beacons: false,
            has_conduits: false,
            has_sculk_catalysts: false,
            has_big_dripleaves: false,
            has_trial_spawners: false,
            has_tripwire_hooks: false,
            has_redstone_ore: false,
            has_campfires: false,
            has_sponges: false,
            has_zero_tick_plants: false,
            has_pale_garden_blocks: false,
            has_vaults: false,
            has_dependents: false,
            has_slippery_blocks: false,
            dust_graph: rb.dust_graph,
            dust_graph_dirty: true,
            dust_positions_dirty: true,
            rail_cache_dirty: true,
            physics_cache_dirty: true,
            fast_grid: rb.fast_grid,
            fast_grid_valid: false,
            defer_block_sync: false,
            defer_b36_progress: false,
            dirty_sync_indices: rb.dirty_sync_indices,
            rail_direct_mask: 0,
            rail_direct_mask_valid: false,
            track_dirty: false,
            dirty_orig: fast_map(),
            cached_powered_rails: rb.cached_powered_rails,
            cached_t_junction_rails: rb.cached_t_junction_rails,
            cached_flowers: Vec::new(),
            cached_beehives: Vec::new(),
            cached_turtle_eggs: Vec::new(),
            cached_entity_sensors: rb.cached_entity_sensors,
            cached_hoppers: rb.cached_hoppers,
            cached_furnaces: rb.cached_furnaces,
            cached_brewing_stands: Vec::new(),
            cached_cacti: Vec::new(),
            cached_spawners: Vec::new(),
            cached_random_tickables: rb.cached_random_tickables,
            be_cache_dirty: true,
            rt_cache_dirty: true,
            hoppers_need_wake: true,
            all_hoppers_sleeping: false,
            furnaces_need_wake: true,
            furnaces_recipes_dirty: true,
            all_furnaces_sleeping: false,
            brewing_need_wake: true,
            all_brewing_sleeping: false,
            entity_meta_flags: 0,
            entity_presence_mask: compute_entity_presence_mask(&circuit.entities),
            hopper_bbox: None,
            rail_bbox: None,
            comparator_bbox: None,
            dependent_bbox: None,
            light_cache: None,
            light_cache_dirty: true,
            scratch: rb.scratch,
            due_buf: rb.due_buf,
            newly_changed_buf: rb.newly_changed_buf,
            dust_changed_buf: rb.dust_changed_buf,
            rail_changed_buf: rb.rail_changed_buf,
            pending_vibs_buf: rb.pending_vibs_buf,
            moving_positions_buf: rb.moving_positions_buf,
            hoppers_eligible_suck_buf: Vec::new(),
            piston_changed_buf: rb.piston_changed_buf,
            piston_moved_buf: rb.piston_moved_buf,
            piston_moved_inv_buf: rb.piston_moved_inv_buf,
            piston_moved_be_buf: rb.piston_moved_be_buf,
            leaf_ch_buf: rb.leaf_ch_buf,
            phys_changed_buf: rb.phys_changed_buf,
            phys_vibs_buf: rb.phys_vibs_buf,
            phys_extra_buf: PhysicsStepExtra::default(),
            be_changed_buf: rb.be_changed_buf,
            be_inv_changed_buf: rb.be_inv_changed_buf,
            lit_at_start: Vec::new(),
            pushing_piston: None,
            held_block_events: Vec::new(),
            dep_check_buf: rb.dep_check_buf,
        };
        sim.entity_meta_flags = recompute_entity_meta_flags(&sim.entity_meta);
        // Synchronize cached block signals/counts from any slot-accurate inventories BEFORE single-pass init!
        if !sim.inventories.is_empty() {
            for (&pos, inv) in &mut sim.inventories {
                // Only a crafter has slots that can be switched off.
                if inv.locked_slots != 0 && !sim.blocks.get(&pos).is_some_and(is_crafter) {
                    inv.locked_slots = 0;
                }
                if let Some(blk) = sim.blocks.get_mut(&pos) {
                    sync_block_from_inventory(blk, inv);
                }
            }
        }
        // A wall whose state does not say how it connects takes the shape it has in the game.
        if sim.rules.has_wallstone_pillar {
            let walls: Vec<Pos> = sim
                .blocks
                .iter()
                .filter(|(_, b)| matches!(b, Block::Custom { id, props, .. }
                    if id.ends_with("_wall") && (!props.contains_key("up") || WALL_SIDES.iter().any(|s| !props.contains_key(*s)))))
                .map(|(&p, _)| p)
                .collect();
            // From the top down: a post carries on into the wall below it.
            for &p in walls.iter().rev() {
                let shape = wall_shape(&sim.blocks, p, sim.rules);
                if let Some(Block::Custom { props, .. }) = sim.blocks.get_mut(&p) {
                    WallShape::from_props(props, shape).write(props);
                }
            }
        }
        // Vanilla WetSpongeBlock.onPlace in Nether: instantly dry any initial wet_sponge!
        if sim.environment.dimension == Dimension::Nether {
            let wet_positions: Vec<Pos> = sim
                .blocks
                .iter()
                .filter_map(|(&p, b)| matches!(b, Block::Custom { id, .. } if id == "wet_sponge").then_some(p))
                .collect();
            for wp in wet_positions {
                sim.blocks.insert(wp, Block::custom("sponge", BTreeMap::new()));
            }
        }
        sim.initialize_world_fused(b, clean_fg_bounds, clean_ptb_bounds);
        if !sim.entities.is_empty() || !sim.chunk_tickets.is_empty() {
            sim.refresh_loaded_chunks();
        }
        sim
    }

    /// Zero-allocation fast reset from a pre-settled baseline `Simulator` (reuses heap allocations across vectors/trials!).
    pub fn reset_from(&mut self, base: &Simulator) {
        self.gt = base.gt;
        self.world_time = base.world_time;
        self.blocks.clone_from(&base.blocks);
        if !self.waterlogged.is_empty() || !base.waterlogged.is_empty() {
            self.waterlogged.clone_from(&base.waterlogged);
        }
        if !self.inventories.is_empty() || !base.inventories.is_empty() {
            self.inventories.clone_from(&base.inventories);
        }
        if !self.entities.is_empty() || !base.entities.is_empty() {
            self.entities.clone_from(&base.entities);
        }
        self.next_entity_id = base.next_entity_id;
        self.tick_queue.clear();
        if !base.tick_queue.is_empty() {
            self.tick_queue.extend(base.tick_queue.iter().cloned());
        }
        let mut wm = self.tick_wheel_mask | base.tick_wheel_mask;
        while wm != 0 {
            let s = wm.trailing_zeros() as usize;
            wm &= wm - 1;
            self.tick_wheel[s].clone_from(&base.tick_wheel[s]);
            self.tick_wheel_max_due[s] = base.tick_wheel_max_due[s];
        }
        self.tick_wheel_mask = base.tick_wheel_mask;
        self.pending_ticks.clear();
        if !base.pending_ticks.is_empty() {
            self.pending_ticks.extend(base.pending_ticks.iter().copied());
        }
        if self.fast_grid_valid
            && base.fast_grid_valid
            && self.pending_tick_bits.same_bounds_as(&base.pending_tick_bits)
        {
            self.pending_tick_bits.copy_from_slice(base.pending_tick_bits.as_slice());
        } else {
            self.pending_tick_bits = base.pending_tick_bits.clone();
        }
        if !self.pending_tick_causes.is_empty() || !base.pending_tick_causes.is_empty() {
            self.pending_tick_causes.clone_from(&base.pending_tick_causes);
        }
        self.block_events.clear();
        if !base.block_events.is_empty() {
            self.block_events.extend(base.block_events.iter().copied());
        }
        self.pending_block_events_overflow = base.pending_block_events_overflow.clone();
        if !self.pending_be_causes.is_empty() || !base.pending_be_causes.is_empty() {
            self.pending_be_causes.clone_from(&base.pending_be_causes);
        }
        if !self.retracting_pistons.is_empty() || !base.retracting_pistons.is_empty() {
            self.retracting_pistons.clone_from(&base.retracting_pistons);
        }
        self.next_seq = base.next_seq;
        if !self.torch_toggles.is_empty() || !base.torch_toggles.is_empty() {
            self.torch_toggles.clone_from(&base.torch_toggles);
        }
        self.burned_out_torches.clear();
        if !base.burned_out_torches.is_empty() {
            self.burned_out_torches.extend(base.burned_out_torches.iter().copied());
        }
        self.crafter_powered.clear();
        if !base.crafter_powered.is_empty() {
            self.crafter_powered.extend(base.crafter_powered.iter().copied());
        }
        self.door_powered.clear();
        if !base.door_powered.is_empty() {
            self.door_powered.extend(base.door_powered.iter().copied());
        }
        if !self.moving_entries.is_empty() || !base.moving_entries.is_empty() {
            self.moving_entries.clone_from(&base.moving_entries);
        }
        if !self.moving_inventories.is_empty() || !base.moving_inventories.is_empty() {
            self.moving_inventories.0.clone_from(&base.moving_inventories.0);
        }
        if !self.moving_furnace_state.is_empty() || !base.moving_furnace_state.is_empty() {
            self.moving_furnace_state.0.clone_from(&base.moving_furnace_state.0);
        }
        if !self.moving_furnace_recipe.is_empty() || !base.moving_furnace_recipe.is_empty() {
            self.moving_furnace_recipe.0.clone_from(&base.moving_furnace_recipe.0);
        }
        if !self.moving_brewing_state.is_empty() || !base.moving_brewing_state.is_empty() {
            self.moving_brewing_state.0.clone_from(&base.moving_brewing_state.0);
        }
        if !self.moving_crafter_powered.is_empty() || !base.moving_crafter_powered.is_empty() {
            self.moving_crafter_powered.0.clone_from(&base.moving_crafter_powered.0);
        }
        if !self.furnace_state.is_empty() || !base.furnace_state.is_empty() {
            self.furnace_state.0.clone_from(&base.furnace_state.0);
        }
        if !self.brewing_state.is_empty() || !base.brewing_state.is_empty() {
            self.brewing_state.clone_from(&base.brewing_state);
        }
        if !self.campfire_state.is_empty() || !base.campfire_state.is_empty() {
            self.campfire_state.clone_from(&base.campfire_state);
        }
        if !self.spawner_delay.is_empty() || !base.spawner_delay.is_empty() {
            self.spawner_delay.clone_from(&base.spawner_delay);
        }
        if !self.jukebox_state.is_empty() || !base.jukebox_state.is_empty() {
            self.jukebox_state.clone_from(&base.jukebox_state);
        }
        self.end_portal_transfers.clear();
        self.dragon_respawn_timer = base.dragon_respawn_timer;
        self.dragon_respawns = base.dragon_respawns;
        self.player_mending_damage = base.player_mending_damage;
        self.player_xp_collected = base.player_xp_collected;
        self.bell_states.clone_from(&base.bell_states);
        self.trader_spawner = base.trader_spawner;
        self.bedrock_villages.clone_from(&base.bedrock_villages);
        self.conduit_targets.clone_from(&base.conduit_targets);
        self.last_note_played = base.last_note_played;
        self.player_regeneration_ticks = base.player_regeneration_ticks;
        self.player_mining_fatigue_ticks = base.player_mining_fatigue_ticks;
        self.shrieker_warnings = base.shrieker_warnings;
        if !self.shrieker_cooldown.is_empty() || !base.shrieker_cooldown.is_empty() {
            self.shrieker_cooldown.clone_from(&base.shrieker_cooldown);
        }
        self.warden_deaf_until.clone_from(&base.warden_deaf_until);
        self.pending_vibrations.clear();
        if !base.pending_vibrations.is_empty() {
            self.pending_vibrations.extend_from_slice(&base.pending_vibrations);
        }
        if !self.sensor_hold_until.is_empty() || !base.sensor_hold_until.is_empty() {
            self.sensor_hold_until.clone_from(&base.sensor_hold_until);
        }
        self.events.clear();
        self.explosions.clear();
        self.water_floods.clear();
        self.pearl_teleports.clear();
        if !self.loaded_chunks.is_empty() || !base.loaded_chunks.is_empty() {
            self.loaded_chunks.clone_from(&base.loaded_chunks);
        }
        if !self.chunk_tickets.is_empty() || !base.chunk_tickets.is_empty() {
            self.chunk_tickets.clone_from(&base.chunk_tickets);
        }
        if !self.entity_meta.is_empty() || !base.entity_meta.is_empty() {
            self.entity_meta.clone_from(&base.entity_meta);
        }
        if !self.active_effects.is_empty() || !base.active_effects.is_empty() {
            self.active_effects.clone_from(&base.active_effects);
        }
        if !self.sculk_cursors.is_empty() || !base.sculk_cursors.is_empty() {
            self.sculk_cursors.clone_from(&base.sculk_cursors);
        }
        if !self.trial_spawner_state.is_empty() || !base.trial_spawner_state.is_empty() {
            self.trial_spawner_state.clone_from(&base.trial_spawner_state);
        }
        if !self.vault_rewarded.is_empty() || !base.vault_rewarded.is_empty() {
            self.vault_rewarded.clone_from(&base.vault_rewarded);
        }
        if !self.vault_state.is_empty() || !base.vault_state.is_empty() {
            self.vault_state.clone_from(&base.vault_state);
        }
        self.trace.clear();
        self.current_subtick = base.current_subtick;
        self.subtick_stage = base.subtick_stage;
        self.pending_subtick_tiles.clear();
        if !base.pending_subtick_tiles.is_empty() {
            self.pending_subtick_tiles.extend(base.pending_subtick_tiles.iter().cloned());
        }
        self.subtick_be_guard = base.subtick_be_guard;
        self.burnout_count = base.burnout_count;
        self.piston_blocked_count = base.piston_blocked_count;
        self.items_lost = base.items_lost;
        self.bedrock_rng_state = base.bedrock_rng_state;
        self.world_rng_state = base.world_rng_state;
        self.has_moving_pistons = base.has_moving_pistons;
        self.track_dirty = false;
        self.dirty_orig.clear();
        self.defer_block_sync = false;
        self.defer_b36_progress = false;
        self.dirty_sync_indices.clear();
        self.rail_direct_mask = base.rail_direct_mask;
        self.rail_direct_mask_valid = base.rail_direct_mask_valid;
        self.has_campfires = base.has_campfires;
        self.has_end_portal = base.has_end_portal;
        self.has_sponges = base.has_sponges;
        self.has_zero_tick_plants = base.has_zero_tick_plants;
        self.has_pale_garden_blocks = base.has_pale_garden_blocks;
        self.has_vaults = base.has_vaults;
        self.has_dependents = base.has_dependents;
        self.has_slippery_blocks = base.has_slippery_blocks;
        self.has_grass_block = base.has_grass_block;
        if self.fast_grid_valid
            && base.fast_grid_valid
            && self.fast_grid.same_bounds_as(&base.fast_grid)
        {
            self.fast_grid.copy_from_slice(base.fast_grid.as_slice());
        } else {
            self.fast_grid = base.fast_grid.clone();
            self.fast_grid_valid = base.fast_grid_valid;
        }
        if self.dust_graph_dirty || base.dust_graph_dirty {
            self.dust_graph = base.dust_graph.clone();
            self.cached_powered_rails.clone_from(&base.cached_powered_rails);
            self.cached_t_junction_rails.clone_from(&base.cached_t_junction_rails);
            self.cached_flowers.clone_from(&base.cached_flowers);
            self.cached_beehives.clone_from(&base.cached_beehives);
            self.cached_turtle_eggs.clone_from(&base.cached_turtle_eggs);
            self.cached_entity_sensors.clone_from(&base.cached_entity_sensors);
            self.dust_graph_dirty = base.dust_graph_dirty;
            self.dust_positions_dirty = base.dust_positions_dirty;
        } else {
            self.dust_graph.prev_powers.copy_from_slice(&base.dust_graph.prev_powers);
            if !self.dust_graph.last_shape_changed.is_empty() {
                self.dust_graph.last_shape_changed.clear();
            }
            self.dust_positions_dirty = false;
        }
        self.rail_cache_dirty = base.rail_cache_dirty;
        self.physics_cache_dirty = base.physics_cache_dirty;
        self.be_cache_dirty = base.be_cache_dirty;
        self.rt_cache_dirty = base.rt_cache_dirty;
        self.hoppers_need_wake = true;
        self.all_hoppers_sleeping = false;
        self.furnaces_need_wake = true;
        self.furnaces_recipes_dirty = true;
        self.all_furnaces_sleeping = false;
        self.brewing_need_wake = true;
        self.all_brewing_sleeping = false;
        self.entity_meta_flags = base.entity_meta_flags;
        self.entity_presence_mask = base.entity_presence_mask;
        self.hopper_bbox = base.hopper_bbox;
        self.rail_bbox = base.rail_bbox;
        self.comparator_bbox = base.comparator_bbox;
        self.dependent_bbox = base.dependent_bbox;
        self.has_redstone_ore = base.has_redstone_ore;
        self.light_cache_dirty = true;
    }

    /// Ultra-lightweight snapshot clone for `Timeline::store_keyframe`: skips cloning ALL rebuildable caches
    /// AND skips empty hash tables & inactive timing-wheel slots!
    pub fn clone_snapshot(&self) -> Self {
        let mut wheel: [Vec<ScheduledTick>; 32] = std::array::from_fn(|_| Vec::new());
        let mut wm = self.tick_wheel_mask;
        while wm != 0 {
            let s = wm.trailing_zeros() as usize;
            wm &= wm - 1;
            wheel[s] = self.tick_wheel[s].clone();
        }
        Self {
            gt: self.gt,
            version: self.version,
            rules: self.rules,
            world_time: self.world_time,
            environment: self.environment.clone(),
            blocks: self.blocks.clone(),
            waterlogged: if self.waterlogged.is_empty() { BTreeSet::new() } else { self.waterlogged.clone() },
            inventories: if self.inventories.is_empty() { BTreeMap::new() } else { self.inventories.clone() },
            entities: if self.entities.is_empty() { Vec::new() } else { self.entities.clone() },
            next_entity_id: self.next_entity_id,
            fluid_bounds: self.fluid_bounds,
            silent_inputs: self.silent_inputs,
            inputs: self.inputs.clone(),
            outputs: self.outputs.clone(),
            tick_queue: if self.tick_queue.is_empty() { BinaryHeap::new() } else { self.tick_queue.clone() },
            tick_wheel: wheel,
            tick_wheel_max_due: self.tick_wheel_max_due,
            tick_wheel_mask: self.tick_wheel_mask,
            pending_ticks: if self.pending_ticks.is_empty() { fast_set() } else { self.pending_ticks.clone() },
            pending_tick_bits: DenseGrid3D::empty(),
            pending_tick_causes: if self.pending_tick_causes.is_empty() { fast_map() } else { self.pending_tick_causes.clone() },
            block_events: if self.block_events.is_empty() { VecDeque::new() } else { self.block_events.clone() },
            pending_block_events_overflow: self.pending_block_events_overflow.clone(),
            pending_be_causes: if self.pending_be_causes.is_empty() { fast_map() } else { self.pending_be_causes.clone() },
            retracting_pistons: if self.retracting_pistons.is_empty() { Vec::new() } else { self.retracting_pistons.clone() },
            next_seq: self.next_seq,
            torch_toggles: if self.torch_toggles.is_empty() { fast_map() } else { self.torch_toggles.clone() },
            burned_out_torches: if self.burned_out_torches.is_empty() { fast_set() } else { self.burned_out_torches.clone() },
            crafter_powered: if self.crafter_powered.is_empty() { fast_set() } else { self.crafter_powered.clone() },
            door_powered: if self.door_powered.is_empty() { fast_set() } else { self.door_powered.clone() },
            moving_entries: if self.moving_entries.is_empty() { Vec::new() } else { self.moving_entries.clone() },
            moving_inventories: if self.moving_inventories.is_empty() { SmallPosMap::new() } else { self.moving_inventories.clone() },
            moving_furnace_state: if self.moving_furnace_state.is_empty() { SmallPosMap::new() } else { self.moving_furnace_state.clone() },
            moving_furnace_recipe: if self.moving_furnace_recipe.is_empty() { SmallPosMap::new() } else { self.moving_furnace_recipe.clone() },
            moving_brewing_state: if self.moving_brewing_state.is_empty() { SmallPosMap::new() } else { self.moving_brewing_state.clone() },
            moving_crafter_powered: if self.moving_crafter_powered.is_empty() { SmallPosSet::new() } else { self.moving_crafter_powered.clone() },
            furnace_state: if self.furnace_state.is_empty() { SmallPosMap::new() } else { self.furnace_state.clone() },
            brewing_state: if self.brewing_state.is_empty() { fast_map() } else { self.brewing_state.clone() },
            campfire_state: if self.campfire_state.is_empty() { fast_map() } else { self.campfire_state.clone() },
            spawner_delay: if self.spawner_delay.is_empty() { fast_map() } else { self.spawner_delay.clone() },
            jukebox_state: if self.jukebox_state.is_empty() { fast_map() } else { self.jukebox_state.clone() },
            end_portal_transfers: if self.end_portal_transfers.is_empty() { Vec::new() } else { self.end_portal_transfers.clone() },
            dragon_respawn_timer: self.dragon_respawn_timer,
            dragon_respawns: self.dragon_respawns,
            player_mending_damage: self.player_mending_damage,
            player_xp_collected: self.player_xp_collected,
            bell_states: self.bell_states.clone(),
            trader_spawner: self.trader_spawner,
            bedrock_villages: self.bedrock_villages.clone(),
            conduit_targets: self.conduit_targets.clone(),
            last_note_played: self.last_note_played,
            player_regeneration_ticks: self.player_regeneration_ticks,
            player_mining_fatigue_ticks: self.player_mining_fatigue_ticks,
            shrieker_warnings: self.shrieker_warnings,
            shrieker_cooldown: if self.shrieker_cooldown.is_empty() { fast_map() } else { self.shrieker_cooldown.clone() },
            warden_deaf_until: self.warden_deaf_until.clone(),
            pending_vibrations: if self.pending_vibrations.is_empty() { Vec::new() } else { self.pending_vibrations.clone() },
            sensor_hold_until: if self.sensor_hold_until.is_empty() { fast_map() } else { self.sensor_hold_until.clone() },
            events: Vec::new(),
            explosions: if self.explosions.is_empty() { Vec::new() } else { self.explosions.clone() },
            water_floods: if self.water_floods.is_empty() { Vec::new() } else { self.water_floods.clone() },
            pearl_teleports: if self.pearl_teleports.is_empty() { Vec::new() } else { self.pearl_teleports.clone() },
            loaded_chunks: if self.loaded_chunks.is_empty() { fast_set() } else { self.loaded_chunks.clone() },
            chunk_tickets: if self.chunk_tickets.is_empty() { Vec::new() } else { self.chunk_tickets.clone() },
            entity_meta: if self.entity_meta.is_empty() { fast_map() } else { self.entity_meta.clone() },
            active_effects: if self.active_effects.is_empty() { Vec::new() } else { self.active_effects.clone() },
            sculk_cursors: if self.sculk_cursors.is_empty() { Vec::new() } else { self.sculk_cursors.clone() },
            trial_spawner_state: if self.trial_spawner_state.is_empty() { fast_map() } else { self.trial_spawner_state.clone() },
            vault_rewarded: if self.vault_rewarded.is_empty() { fast_map() } else { self.vault_rewarded.clone() },
            vault_state: if self.vault_state.is_empty() { fast_map() } else { self.vault_state.clone() },
            record_events: self.record_events,
            record_trace: self.record_trace,
            trace: Vec::new(),
            current_subtick: self.current_subtick,
            subtick_stage: self.subtick_stage,
            pending_subtick_tiles: if self.pending_subtick_tiles.is_empty() { VecDeque::new() } else { self.pending_subtick_tiles.clone() },
            subtick_be_guard: self.subtick_be_guard,
            burnout_count: self.burnout_count,
            piston_blocked_count: self.piston_blocked_count,
            items_lost: self.items_lost,
            bedrock_rng_state: self.bedrock_rng_state,
            world_rng_state: self.world_rng_state,
            has_falling: self.has_falling,
            has_fluids: self.has_fluids,
            has_bubble_bases: self.has_bubble_bases,
            has_entity_sensors: self.has_entity_sensors,
            has_hoppers: self.has_hoppers,
            has_sculk_sensors: self.has_sculk_sensors,
            has_powered_rails: self.has_powered_rails,
            has_moving_pistons: self.has_moving_pistons,
            has_daylight_detectors: self.has_daylight_detectors,
            has_random_tickables: self.has_random_tickables,
            has_furnaces: self.has_furnaces,
            has_brewing_stands: self.has_brewing_stands,
            has_wallstone: self.has_wallstone,
            has_observers: self.has_observers,
            has_qc_blocks: self.has_qc_blocks,
            has_comparators: self.has_comparators,
            has_chests: self.has_chests,
            has_dirt: self.has_dirt,
            has_grass_block: self.has_grass_block,
            has_cactus: self.has_cactus,
            has_dust: self.has_dust,
            has_nether_portal: self.has_nether_portal,
            has_end_portal: self.has_end_portal,
            has_beacons: self.has_beacons,
            has_conduits: self.has_conduits,
            has_sculk_catalysts: self.has_sculk_catalysts,
            has_big_dripleaves: self.has_big_dripleaves,
            has_trial_spawners: self.has_trial_spawners,
            has_tripwire_hooks: self.has_tripwire_hooks,
            has_redstone_ore: self.has_redstone_ore,
            has_campfires: self.has_campfires,
            has_sponges: self.has_sponges,
            has_zero_tick_plants: self.has_zero_tick_plants,
            has_pale_garden_blocks: self.has_pale_garden_blocks,
            has_vaults: self.has_vaults,
            has_dependents: self.has_dependents,
            has_slippery_blocks: self.has_slippery_blocks,
            dust_graph: DustGraph::default(),
            dust_graph_dirty: true,
            dust_positions_dirty: true,
            rail_cache_dirty: true,
            physics_cache_dirty: true,
            fast_grid: DenseGrid3D::empty(),
            fast_grid_valid: false,
            defer_block_sync: false,
            defer_b36_progress: false,
            dirty_sync_indices: Vec::new(),
            rail_direct_mask: 0,
            rail_direct_mask_valid: false,
            track_dirty: false,
            dirty_orig: fast_map(),
            cached_powered_rails: Vec::new(),
            cached_t_junction_rails: Vec::new(),
            cached_flowers: Vec::new(),
            cached_beehives: Vec::new(),
            cached_turtle_eggs: Vec::new(),
            cached_entity_sensors: Vec::new(),
            cached_hoppers: Vec::new(),
            cached_furnaces: Vec::new(),
            cached_brewing_stands: Vec::new(),
            cached_cacti: Vec::new(),
            cached_spawners: Vec::new(),
            cached_random_tickables: Vec::new(),
            be_cache_dirty: true,
            rt_cache_dirty: true,
            hoppers_need_wake: true,
            all_hoppers_sleeping: false,
            furnaces_need_wake: true,
            furnaces_recipes_dirty: true,
            all_furnaces_sleeping: false,
            brewing_need_wake: true,
            all_brewing_sleeping: false,
            entity_meta_flags: self.entity_meta_flags,
            entity_presence_mask: self.entity_presence_mask,
            hopper_bbox: None,
            rail_bbox: None,
            comparator_bbox: self.comparator_bbox,
            dependent_bbox: self.dependent_bbox,
            light_cache: None,
            light_cache_dirty: true,
            scratch: PowerScratch::default(),
            due_buf: Vec::new(),
            newly_changed_buf: Vec::new(),
            dust_changed_buf: Vec::new(),
            rail_changed_buf: Vec::new(),
            pending_vibs_buf: Vec::new(),
            moving_positions_buf: Vec::new(),
            hoppers_eligible_suck_buf: Vec::new(),
            piston_changed_buf: Vec::new(),
            piston_moved_buf: Vec::new(),
            piston_moved_inv_buf: Vec::new(),
            piston_moved_be_buf: Vec::new(),
            leaf_ch_buf: Vec::new(),
            phys_changed_buf: Vec::new(),
            phys_vibs_buf: Vec::new(),
            phys_extra_buf: PhysicsStepExtra::default(),
            be_changed_buf: Vec::new(),
            be_inv_changed_buf: Vec::new(),
            lit_at_start: Vec::new(),
            pushing_piston: None,
            held_block_events: Vec::new(),
            dep_check_buf: Vec::new(),
        }
    }

    /// Rebuild derived L1 caches after hydrating from a lightweight `clone_snapshot()` keyframe!
    pub fn restore_derived_caches(&mut self) {
        self.entity_meta_flags = recompute_entity_meta_flags(&self.entity_meta);
        self.entity_presence_mask = compute_entity_presence_mask(&self.entities);
        self.dust_graph_dirty = true;
        self.dust_positions_dirty = true;
        self.rail_cache_dirty = true;
        self.physics_cache_dirty = true;
        self.be_cache_dirty = true;
        self.rt_cache_dirty = true;
        self.light_cache_dirty = true;
        self.hoppers_need_wake = true;
        self.all_hoppers_sleeping = false;
        self.furnaces_need_wake = true;
        self.furnaces_recipes_dirty = true;
        self.all_furnaces_sleeping = false;
        self.brewing_need_wake = true;
        self.all_brewing_sleeping = false;
        self.rebuild_dust_and_rail_caches();
        if self.fast_grid_valid {
            self.scratch = PowerScratch::with_dirty_bounds_padded(self.fast_grid.bounds(), 0);
        }
    }

    #[inline(always)]
    fn has_phase3_static(&self) -> bool {
        ((self.has_moving_pistons as u8)
            | (self.has_hoppers as u8)
            | (self.has_furnaces as u8)
            | (self.has_brewing_stands as u8))
            != 0
    }

    #[inline(always)]
    fn has_phase4_static(&self) -> bool {
        ((self.has_falling as u8)
            | (self.has_fluids as u8)
            | (self.has_entity_sensors as u8)
            | (self.has_random_tickables as u8)
            | (self.has_daylight_detectors as u8)
            | (self.has_beacons as u8)
            | (self.has_conduits as u8)
            | (self.environment.trader_spawning as u8)
            | (self.has_trial_spawners as u8)
            | (self.has_pale_garden_blocks as u8)
            | (self.has_vaults as u8))
            != 0
    }

    #[inline(always)]
    fn has_phase4_dynamic(&self) -> bool {
        (self.entities.len()
            | self.chunk_tickets.len()
            | self.sculk_cursors.len()
            | self.bell_states.len()
            | self.active_effects.len())
            != 0
    }

    #[inline(always)]
    fn has_phase3_work(&self) -> bool {
        if !self.has_phase3_static()
            && self.retracting_pistons.is_empty()
            && self.campfire_state.is_empty()
            && self.jukebox_state.is_empty()
        {
            return false;
        }
        self.has_moving_pistons
            || !self.retracting_pistons.is_empty()
            || !self.campfire_state.is_empty()
            || !self.jukebox_state.is_empty()
            || (self.has_hoppers
                && (!self.all_hoppers_sleeping
                    || self.hoppers_need_wake
                    || self.be_cache_dirty
                    || (self.entity_presence_mask & (EPM_ITEM | EPM_CONTAINER_ENT)) != 0))
            || (self.has_furnaces && (!self.all_furnaces_sleeping || self.furnaces_need_wake || self.be_cache_dirty))
            || (self.has_brewing_stands && (!self.all_brewing_sleeping || self.brewing_need_wake || self.be_cache_dirty))
    }

    /// O(1) check whether Phases 3 or 4 have any pending work (used by `step_tick` odd-tick fast return & `is_completely_idle`).
    #[inline(always)]
    fn has_phase34_work(&self) -> bool {
        if self.has_phase4_static() || self.has_phase4_dynamic() {
            return true;
        }
        self.has_phase3_work()
    }

    /// Exact O(1) quiescence predicate: true iff `step_tick()` is guaranteed to perform zero state changes!
    #[inline]
    pub fn is_completely_idle(&self) -> bool {
        self.subtick_stage == SubTickStage::Idle
            && self.pending_vibrations.is_empty()
            && self.tick_wheel_mask == 0
            && self.tick_queue.is_empty()
            && self.block_events.is_empty()
            && !self.has_phase34_work()
    }

    #[inline]
    pub fn pending_tick_count(&self) -> usize {
        let wheel_cnt: usize = if self.tick_wheel_mask == 0 {
            0
        } else {
            let mut m = self.tick_wheel_mask;
            let mut sum = 0usize;
            while m != 0 {
                let s = m.trailing_zeros() as usize;
                m &= m - 1;
                sum += self.tick_wheel[s].len();
            }
            sum
        };
        self.tick_queue.len() + wheel_cnt
    }

    #[inline(always)]
    pub(crate) fn note_dirty_before(&mut self, pos: Pos) {
        if self.track_dirty {
            if self.fast_grid_valid {
                if let Some(cell) = self.fast_grid.get_mut(pos) {
                    if cell.is_timeline_dirty() {
                        return;
                    }
                    *cell = cell.with_timeline_dirty(true);
                }
            }
            self.dirty_orig
                .entry(pos)
                .or_insert_with(|| self.blocks.get(&pos).cloned());
        }
    }

    /// Clear `FC_BIT_TIMELINE_DIRTY` bits on all tracked positions and clear `dirty_orig` (O(K)!).
    #[inline]
    pub fn clear_timeline_dirty_bits(&mut self) {
        if self.fast_grid_valid && !self.dirty_orig.is_empty() {
            for &p in self.dirty_orig.keys() {
                if let Some(cell) = self.fast_grid.get_mut(p) {
                    *cell = cell.with_timeline_dirty(false);
                }
            }
        }
    }

    /// Flush any deferred `fast_grid`-only state mutations (Dust/Repeater/Lever/Lamp/etc.) and B36 progress back into `self.blocks`.
    #[inline]
    pub fn flush_fast_grid_to_blocks(&mut self) {
        if (self.defer_block_sync || self.defer_b36_progress) && !self.moving_entries.is_empty() {
            for me in &self.moving_entries {
                if let Some(Block::MovingPiston { progress, .. }) = self.blocks.get_mut(&me.pos) {
                    *progress = me.progress;
                }
            }
        }
        if self.dirty_sync_indices.is_empty() {
            return;
        }
        let fg_len = self.fast_grid.len();
        for &idx_u32 in &self.dirty_sync_indices {
            let idx = idx_u32 as usize;
            if idx >= fg_len {
                continue;
            }
            let c = self.fast_grid.get_idx_copy(idx);
            *self.fast_grid.get_idx_mut(idx) = c.with_sync_dirty(false);
            let pos = self.fast_grid.pos_of(idx);
            if let Some(blk) = self.blocks.get_mut(&pos) {
                match (c.tag(), blk) {
                    (FC_DUST, Block::Dust { power, .. }) => *power = c.sig(),
                    (FC_REPEATER, Block::Repeater { powered, locked, .. }) => {
                        *powered = c.b0();
                        *locked = c.b1();
                    }
                    (FC_LEVER, Block::Lever { powered, .. }) => *powered = c.b0(),
                    (FC_LAMP, Block::Lamp { lit }) => *lit = c.b0(),
                    (FC_TORCH, Block::Torch { lit, .. }) => *lit = c.b0(),
                    (FC_COMPARATOR, Block::Comparator { output, .. }) => *output = c.sig(),
                    (FC_OBSERVER, Block::Observer { powered, .. }) => *powered = c.b0(),
                    (FC_BULB, Block::CopperBulb { lit, powered }) => {
                        *lit = c.b0();
                        *powered = c.b1();
                    }
                    (FC_NOTEBLOCK, Block::NoteBlock { powered, .. }) => *powered = c.b0(),
                    (FC_RAIL, Block::Rail { powered, .. }) => *powered = c.b0(),
                    _ => {}
                }
            }
        }
        self.dirty_sync_indices.clear();
    }

    #[inline(always)]
    fn write_fast_cell_deferred(&mut self, pos: Pos, new_cell: FastCell) -> bool {
        if let Some(idx) = self.fast_grid.index_of(pos) {
            let prev = self.fast_grid.get_idx_copy(idx);
            if !prev.is_sync_dirty() {
                self.dirty_sync_indices.push(idx as u32);
            }
            *self.fast_grid.get_idx_mut(idx) = new_cell.preserving_meta_from(prev).with_sync_dirty(true);
            true
        } else {
            false
        }
    }

    #[inline]
    pub(crate) fn sync_fast_cell_at(&mut self, pos: Pos) {
        if self.fast_grid_valid {
            let cell = match self.blocks.get(&pos) {
                Some(b) => FastCell::from_block(b, self.rules),
                None => FastCell::AIR,
            };
            if let Some(slot) = self.fast_grid.get_mut(pos) {
                *slot = cell.preserving_meta_from(*slot).with_sync_dirty(false);
            } else {
                self.fast_grid_valid = false;
                self.dust_graph_dirty = true;
            }
        }
    }

    #[inline(always)]
    fn is_piston_retracting(&self, pos: Pos) -> bool {
        !self.retracting_pistons.is_empty()
            && self.retracting_pistons.iter().any(|&(p, _)| p == pos)
    }

    #[inline(always)]
    fn set_piston_retracting(&mut self, pos: Pos, until: u64) {
        for entry in &mut self.retracting_pistons {
            if entry.0 == pos {
                entry.1 = until;
                return;
            }
        }
        self.retracting_pistons.push((pos, until));
    }

    /// Wave 16 Perf P0: In-place `Block::Piston { extended }` mutation bypassing `BTreeMap::insert` & 10 cache checks!
    #[inline]
    fn set_piston_extended_fast(&mut self, pos: Pos, ext: bool) {
        self.note_dirty_before(pos);
        if let Some(blk) = self.blocks.get_mut(&pos) {
            if let Block::Piston { extended, .. } = blk {
                *extended = ext;
                if self.fast_grid_valid {
                    let fc = FastCell::from_block(blk, self.rules);
                    if let Some(slot) = self.fast_grid.get_mut(pos) {
                        *slot = fc.preserving_meta_from(*slot).with_sync_dirty(false);
                    }
                }
            }
        }
    }

    #[inline(always)]
    fn pos_near_comparators(&self, pos: Pos) -> bool {
        if !self.has_comparators {
            return false;
        }
        match self.comparator_bbox {
            Some((cmin, cmax)) => {
                pos.x >= cmin.x
                    && pos.x <= cmax.x
                    && pos.y >= cmin.y
                    && pos.y <= cmax.y
                    && pos.z >= cmin.z
                    && pos.z <= cmax.z
            }
            None => true,
        }
    }

    #[inline(always)]
    fn note_comparator_bbox(&mut self, pos: Pos) {
        let pmin = pos.add(-2, -2, -2);
        let pmax = pos.add(2, 2, 2);
        self.comparator_bbox = Some(match self.comparator_bbox {
            Some((mn, mx)) => (
                Pos::new(mn.x.min(pmin.x), mn.y.min(pmin.y), mn.z.min(pmin.z)),
                Pos::new(mx.x.max(pmax.x), mx.y.max(pmax.y), mx.z.max(pmax.z)),
            ),
            None => (pmin, pmax),
        });
    }

    #[inline(always)]
    fn note_dependent_bbox(&mut self, pos: Pos) {
        let pmin = pos.add(-1, -1, -1);
        let pmax = pos.add(1, 1, 1);
        self.dependent_bbox = Some(match self.dependent_bbox {
            Some((mn, mx)) => (
                Pos::new(mn.x.min(pmin.x), mn.y.min(pmin.y), mn.z.min(pmin.z)),
                Pos::new(mx.x.max(pmax.x), mx.y.max(pmax.y), mx.z.max(pmax.z)),
            ),
            None => (pmin, pmax),
        });
    }

    #[inline(always)]
    fn rt_cache_insert(&mut self, pos: Pos) {
        if !self.rt_cache_dirty {
            if let Err(idx) = self.cached_random_tickables.binary_search(&pos) {
                self.cached_random_tickables.insert(idx, pos);
            }
        }
    }

    #[inline(always)]
    fn rt_cache_remove(&mut self, pos: Pos) {
        if !self.rt_cache_dirty {
            if let Ok(idx) = self.cached_random_tickables.binary_search(&pos) {
                self.cached_random_tickables.remove(idx);
            }
        }
    }

    #[inline(always)]
    fn insert_moving_entry(&mut self, mpos: Pos, owner: Pos, extending: bool) {
        for entry in &mut self.moving_entries {
            if entry.pos == mpos {
                entry.owner = owner;
                entry.progress = 0;
                entry.extending = extending;
                return;
            }
        }
        self.moving_entries.push(MovingEntry {
            pos: mpos,
            owner,
            progress: 0,
            extending,
        });
    }

    #[inline(always)]
    fn take_moving_owner(&mut self, mpos: Pos) -> Option<Pos> {
        if let Some(idx) = self.moving_entries.iter().position(|e| e.pos == mpos) {
            Some(self.moving_entries.swap_remove(idx).owner)
        } else {
            None
        }
    }

    /// Wave 17 Gap #7: Start Jukebox song timer (`song_ticks` override or vanilla `jukebox_song_duration_gt`).
    #[inline]
    fn start_jukebox_if_needed(&mut self, pos: Pos, item: &str) {
        let is_juke = matches!(self.blocks.get(&pos), Some(Block::Custom { id, .. }) if id == "jukebox");
        if !is_juke {
            return;
        }
        let custom_dur = match self.blocks.get(&pos) {
            Some(Block::Custom { props, .. }) => props.get("song_ticks").and_then(|s| s.parse::<u32>().ok()),
            _ => None,
        };
        let dur = custom_dur.unwrap_or_else(|| jukebox_song_duration_gt(item)).max(1);
        if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&pos) {
            props.insert("has_record".into(), "true".into());
            props.insert("playing".into(), "true".into());
        }
        self.jukebox_state.insert(pos, dur);
        self.sync_fast_cell_at(pos);
    }

    #[inline(always)]
    pub(crate) fn mark_dust_dirty_if_near(&mut self, pos: Pos) {
        if self.has_dust && (!self.dust_graph.has_bounds || self.dust_graph.pos_near_dust(pos)) {
            self.dust_graph_dirty = true;
        }
    }

    #[inline(always)]
    fn mark_dust_dirty_exact(&mut self, pos: Pos, old_cell: FastCell, new_cell: FastCell) {
        if !self.has_dust {
            return;
        }
        if !self.dust_graph.has_bounds {
            self.dust_graph_dirty = true;
            return;
        }
        let m = self.dust_graph.dust_adj_mask(pos);
        if m == 0 {
            return;
        }
        if (m & 0x01) != 0 {
            if old_cell.dust_topo_sig() != new_cell.dust_topo_sig()
                || old_cell.tag() == FC_FALLBACK
                || new_cell.tag() == FC_FALLBACK
            {
                self.dust_graph_dirty = true;
                return;
            }
        }
        if (m & 0x02) != 0
            && (old_cell.is_potential_strong_emitter_any()
                || new_cell.is_potential_strong_emitter_any())
        {
            self.dust_graph_dirty = true;
        }
    }

    #[inline(always)]
    fn pos_near_rails(&self, pos: Pos) -> bool {
        let Some((rmin, rmax)) = self.rail_bbox else {
            return false;
        };
        if pos.x < rmin.x
            || pos.x > rmax.x
            || pos.y < rmin.y
            || pos.y > rmax.y
            || pos.z < rmin.z
            || pos.z > rmax.z
        {
            return false;
        }
        let total = self.cached_powered_rails.len() + self.cached_t_junction_rails.len();
        if total <= 8 {
            for r in &self.cached_powered_rails {
                if (pos.x - r.pos.x).abs() + (pos.y - r.pos.y).abs() + (pos.z - r.pos.z).abs() <= 2 {
                    return true;
                }
            }
            for &(rp, _, _) in &self.cached_t_junction_rails {
                if (pos.x - rp.x).abs() + (pos.y - rp.y).abs() + (pos.z - rp.z).abs() <= 2 {
                    return true;
                }
            }
            return false;
        }
        true
    }

    #[inline(always)]
    fn wake_hoppers_if_near(&mut self, pos: Pos) {
        if !self.has_hoppers {
            return;
        }
        let near = match self.hopper_bbox {
            Some((hmin, hmax)) => {
                pos.x >= hmin.x
                    && pos.x <= hmax.x
                    && pos.y >= hmin.y
                    && pos.y <= hmax.y
                    && pos.z >= hmin.z
                    && pos.z <= hmax.z
            }
            None => true,
        };
        if near {
            self.hoppers_need_wake = true;
            self.all_hoppers_sleeping = false;
        }
    }

    #[inline]
    pub(crate) fn set_moving_piston_sync_inplace(&mut self, pos: Pos, blk: Block, already_placeholder: bool) {
        self.note_dirty_before(pos);
        let new_cell = FastCell(FC_MOVING_PISTON as u64);
        let old_cell_opt = if self.fast_grid_valid {
            self.fast_grid.get(pos).copied()
        } else {
            None
        };
        let old = if already_placeholder {
            if let Some(slot) = self.blocks.get_mut(&pos) {
                *slot = blk;
                None
            } else {
                self.blocks.insert(pos, blk)
            }
        } else {
            self.blocks.insert(pos, blk)
        };
        if self.has_dust {
            if matches!(old.as_ref(), Some(Block::Dust { .. })) {
                self.dust_graph_dirty = true;
                self.dust_positions_dirty = true;
            } else {
                let old_cell = old_cell_opt.unwrap_or_else(|| {
                    old.as_ref()
                        .map(|b| FastCell::from_block(b, self.rules))
                        .unwrap_or(FastCell::AIR)
                });
                self.mark_dust_dirty_exact(pos, old_cell, new_cell);
            }
        }
        if self.fast_grid_valid {
            if let Some(slot) = self.fast_grid.get_mut(pos) {
                *slot = new_cell.preserving_meta_from(*slot).with_sync_dirty(false);
            } else {
                self.fast_grid_valid = false;
                self.dust_graph_dirty = true;
                self.dust_positions_dirty = true;
            }
        }
        if self.rail_direct_mask_valid && self.pos_near_rails(pos) {
            self.rail_direct_mask_valid = false;
        }
    }

    #[inline]
    pub(crate) fn set_block_sync(&mut self, pos: Pos, blk: Block) {
        self.note_dirty_before(pos);
        let new_cell = FastCell::from_block(&blk, self.rules);
        if new_cell.is_dependent() {
            self.has_dependents = true;
            self.note_dependent_bbox(pos);
        }
        if is_slippery_block(&blk) {
            self.has_slippery_blocks = true;
        }
        let new_is_simple_rt = is_simple_random_tickable(&blk);
        let new_is_special_rt = matches!(&blk, Block::Custom { id, .. } if id == "cactus" || id == "spawner");
        if new_is_simple_rt || new_is_special_rt {
            self.has_random_tickables = true;
        }
        let old_cell_opt = if self.fast_grid_valid {
            self.fast_grid.get(pos).copied()
        } else {
            None
        };
        let is_new_rail_or_phys = matches!(
            &blk,
            Block::Rail { .. } | Block::PressurePlate { .. } | Block::Tripwire { .. }
        ) || matches!(&blk, Block::Custom { id, .. } if id == "beehive" || id == "bee_nest" || id == "turtle_egg");
        let is_cont_or_custom = matches!(&blk, Block::Container { .. } | Block::Custom { .. });
        let new_furn = if is_cont_or_custom { furnace_kind_flags(&blk) } else { None };
        let new_brew = matches!(&blk, Block::Custom { id, .. } if id == "brewing_stand");
        let new_is_hopper = matches!(&blk, Block::Hopper { .. });
        let is_new_be = new_is_hopper || (self.has_hoppers && is_be_or_container_block(&blk));
        let is_new_dust = matches!(&blk, Block::Dust { .. });
        if matches!(&blk, Block::Comparator { .. }) {
            self.has_comparators = true;
            self.note_comparator_bbox(pos);
        }
        if matches!(&blk, Block::Solid { material: Material::GrassBlock }) {
            self.has_grass_block = true;
            self.has_dirt = true;
        }
        if let Block::Custom { id, .. } = &blk {
            match id.as_str() {
                "grass_block" => {
                    self.has_grass_block = true;
                    self.has_dirt = true;
                }
                "creaking_heart" | "closed_eyeblossom" | "open_eyeblossom" => self.has_pale_garden_blocks = true,
                "vault" => self.has_vaults = true,
                "trial_spawner" => self.has_trial_spawners = true,
                "end_portal" => self.has_end_portal = true,
                "campfire" | "soul_campfire" => self.has_campfires = true,
                _ => {}
            }
        }
        let old = self.blocks.insert(pos, blk);
        let old_is_simple_rt = old.as_ref().map_or(false, is_simple_random_tickable);
        let old_is_special_rt = matches!(old.as_ref(), Some(Block::Custom { id, .. }) if id == "cactus" || id == "spawner");
        if new_is_special_rt || old_is_special_rt {
            self.rt_cache_dirty = true;
            if old_is_special_rt && !new_is_special_rt {
                self.spawner_delay.remove(&pos);
            }
        } else if !self.rt_cache_dirty {
            if new_is_simple_rt && !old_is_simple_rt {
                self.rt_cache_insert(pos);
            } else if !new_is_simple_rt && old_is_simple_rt {
                self.rt_cache_remove(pos);
            }
        }
        let old_is_dust = matches!(old.as_ref(), Some(Block::Dust { .. }));
        let old_cell = old_cell_opt.unwrap_or_else(|| {
            old.as_ref()
                .map(|b| FastCell::from_block(b, self.rules))
                .unwrap_or(FastCell::AIR)
        });
        if is_new_rail_or_phys
            || matches!(
                old.as_ref(),
                Some(Block::Rail { .. } | Block::PressurePlate { .. } | Block::Tripwire { .. })
            )
        {
            self.rail_cache_dirty = true;
            self.physics_cache_dirty = true;
        }
        if self.has_furnaces || new_furn.is_some() {
            let old_furn = old.as_ref().and_then(|ob| {
                if matches!(ob, Block::Container { .. } | Block::Custom { .. }) {
                    furnace_kind_flags(ob)
                } else {
                    None
                }
            });
            if new_furn != old_furn {
                if old_furn.is_some() {
                    if let Some(idx) = self.cached_furnaces.iter().position(|f| f.pos == pos) {
                        self.cached_furnaces.swap_remove(idx);
                    }
                }
                if let Some((bl, sm)) = new_furn {
                    self.has_furnaces = true;
                    if !self.be_cache_dirty && !self.cached_furnaces.iter().any(|f| f.pos == pos) {
                        self.cached_furnaces.push(CachedFurnace::new(pos, bl, sm, true, None));
                    }
                    self.furnaces_need_wake = true;
                    self.all_furnaces_sleeping = false;
                }
            }
        }
        if self.has_brewing_stands || new_brew {
            let old_brew = old.as_ref().map(is_brewing_stand_block).unwrap_or(false);
            if new_brew != old_brew {
                if old_brew {
                    if let Some(idx) = self.cached_brewing_stands.iter().position(|&p| p == pos) {
                        self.cached_brewing_stands.swap_remove(idx);
                    }
                }
                if new_brew {
                    self.has_brewing_stands = true;
                    if !self.be_cache_dirty && !self.cached_brewing_stands.contains(&pos) {
                        self.cached_brewing_stands.push(pos);
                    }
                    self.brewing_need_wake = true;
                    self.all_brewing_sleeping = false;
                }
            }
        }
        if is_new_be
            || old
                .as_ref()
                .map(|ob| {
                    matches!(ob, Block::Hopper { .. })
                        || (self.has_hoppers && is_be_or_container_block(ob))
                })
                .unwrap_or(false)
        {
            self.be_cache_dirty = true;
        }
        if self.has_hoppers {
            self.wake_hoppers_if_near(pos);
        }
        if is_new_dust || old_is_dust {
            if is_new_dust {
                self.has_dust = true;
            }
            self.dust_graph_dirty = true;
            self.dust_positions_dirty = true;
        } else if self.has_dust {
            self.mark_dust_dirty_exact(pos, old_cell, new_cell);
        }
        if self.fast_grid_valid {
            if let Some(slot) = self.fast_grid.get_mut(pos) {
                *slot = new_cell.preserving_meta_from(*slot).with_sync_dirty(false);
            } else {
                self.fast_grid_valid = false;
                self.dust_graph_dirty = true;
                self.dust_positions_dirty = true;
            }
        }
        if self.rail_direct_mask_valid && self.pos_near_rails(pos) {
            self.rail_direct_mask_valid = false;
        }
    }

    #[inline]
    pub(crate) fn remove_block_sync(&mut self, pos: Pos) -> Option<Block> {
        self.remove_block_sync_opt(pos, false)
    }

    /// Wave 17 Perf P0: when `keep_placeholder == true`, replaces `self.blocks[pos]` in-place with `Block::Air`
    /// so a subsequent `set_moving_piston_sync_inplace(pos, ..., true)` overwrites the same `BTreeMap` slot with zero rebalance!
    #[inline]
    pub(crate) fn remove_block_sync_opt(&mut self, pos: Pos, keep_placeholder: bool) -> Option<Block> {
        self.note_dirty_before(pos);
        let old = if keep_placeholder {
            self.blocks
                .get_mut(&pos)
                .map(|slot| std::mem::replace(slot, Block::Air))
        } else {
            self.blocks.remove(&pos)
        };
        if let Some(ref ob) = old {
            if !self.rt_cache_dirty {
                if is_simple_random_tickable(ob) {
                    self.rt_cache_remove(pos);
                } else if matches!(ob, Block::Custom { id, .. } if id == "cactus" || id == "spawner") {
                    self.rt_cache_dirty = true;
                }
            }
            if matches!(ob, Block::Custom { id, .. } if id == "spawner") {
                self.spawner_delay.remove(&pos);
            } else if matches!(ob, Block::Custom { id, .. } if id == "jukebox") {
                self.jukebox_state.remove(&pos);
            }
            let old_cell = if self.fast_grid_valid {
                self.fast_grid.get(pos).copied().unwrap_or_else(|| FastCell::from_block(ob, self.rules))
            } else {
                FastCell::from_block(ob, self.rules)
            };
            if matches!(ob, Block::Rail { .. } | Block::PressurePlate { .. } | Block::Tripwire { .. }) {
                self.rail_cache_dirty = true;
                self.physics_cache_dirty = true;
            }
            if self.has_furnaces
                && matches!(ob, Block::Container { .. } | Block::Custom { .. })
                && furnace_kind_flags(ob).is_some()
            {
                if let Some(idx) = self.cached_furnaces.iter().position(|f| f.pos == pos) {
                    self.cached_furnaces.swap_remove(idx);
                }
            } else if self.has_brewing_stands && is_brewing_stand_block(ob) {
                if let Some(idx) = self.cached_brewing_stands.iter().position(|&p| p == pos) {
                    self.cached_brewing_stands.swap_remove(idx);
                }
            }
            if matches!(ob, Block::Hopper { .. })
                || (self.has_hoppers && is_be_or_container_block(ob))
            {
                self.be_cache_dirty = true;
            }
            if self.has_hoppers {
                self.wake_hoppers_if_near(pos);
            }
            if matches!(ob, Block::Dust { .. }) {
                self.dust_graph_dirty = true;
                self.dust_positions_dirty = true;
            } else if self.has_dust {
                self.mark_dust_dirty_exact(pos, old_cell, FastCell::AIR);
            }
            if self.fast_grid_valid {
                if let Some(slot) = self.fast_grid.get_mut(pos) {
                    *slot = FastCell::AIR.preserving_meta_from(*slot).with_sync_dirty(false);
                }
            }
            if self.rail_direct_mask_valid && self.pos_near_rails(pos) {
                self.rail_direct_mask_valid = false;
            }
        }
        old
    }

    #[inline(always)]
    pub(crate) fn fast_view(&self) -> FastBlockView<'_> {
        FastBlockView::new_with_dust(&self.fast_grid, &self.blocks, self.fast_grid_valid, self.has_dust, self.rules)
    }

    #[cfg(test)]
    pub fn assert_fast_grid_in_sync(&self) {
        if !self.fast_grid_valid {
            return;
        }
        for (&pos, blk) in &self.blocks {
            let expected = FastCell::from_block(blk, self.rules);
            let actual = self.fast_grid.get(pos).copied().unwrap_or(FastCell::AIR);
            assert_eq!(
                FastCell(actual.0 & !FC_BIT_TIMELINE_DIRTY),
                expected,
                "FastGrid desync at {:?} for block {:?}",
                pos,
                blk
            );
        }
        let b = self.fast_grid.bounds();
        for y in b.min.y..=b.max.y {
            for z in b.min.z..=b.max.z {
                for x in b.min.x..=b.max.x {
                    let p = Pos::new(x, y, z);
                    if !self.blocks.contains_key(&p) {
                        let actual = self.fast_grid.get(p).copied().unwrap_or(FastCell::AIR);
                        assert_eq!(
                            FastCell(actual.0 & !FC_BIT_TIMELINE_DIRTY),
                            FastCell::AIR,
                            "FastGrid stale non-air cell {:?} at empty pos {:?}",
                            actual,
                            p
                        );
                    }
                }
            }
        }
    }

    pub fn with_events(mut self, enabled: bool) -> Self {
        self.record_events = enabled;
        self
    }

    pub fn with_trace(mut self, enabled: bool) -> Self {
        self.record_trace = enabled;
        self
    }

    #[inline]
    pub fn push_trace(
        &mut self,
        phase: u8,
        pos: Pos,
        kind: &str,
        detail: impl Into<String>,
        causes: Vec<Pos>,
    ) {
        if !self.record_trace {
            return;
        }
        let st = self.current_subtick;
        self.current_subtick = self.current_subtick.saturating_add(1);
        self.trace.push(SubTickEvent {
            gt: self.gt,
            subtick: st,
            phase,
            pos,
            kind: kind.to_string(),
            detail: detail.into(),
            causes,
        });
    }

    pub fn with_bedrock_seed(mut self, seed: u64) -> Self {
        self.bedrock_rng_state = seed;
        self
    }

    /// Pin the deterministic SplitMix64 world RNG seed (Dispenser/Dropper slot choice, random ticks, sapling growth, etc.).
    pub fn with_world_seed(mut self, seed: u64) -> Self {
        self.world_rng_state = seed;
        self
    }

    fn next_rand_u64(&mut self) -> u64 {
        let mut z = self.bedrock_rng_state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        self.bedrock_rng_state = z;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    #[inline]
    fn note_block_inserted(&mut self, b: &Block) {
        self.light_cache_dirty = true;
        match b {
            Block::Dust { .. } => self.has_dust = true,
            Block::Falling { .. } => self.has_falling = true,
            Block::Observer { .. } => self.has_observers = true,
            Block::Comparator { .. } => self.has_comparators = true,
            Block::Piston { .. } | Block::Dropper { .. } | Block::Dispenser { .. } => self.has_qc_blocks = true,
            Block::CopperBulb { .. } => {
                self.has_random_tickables = true;
            }
            Block::Container { kind: ContainerKind::Chest, .. } => {
                self.has_chests = true;
                if self.has_hoppers {
                    self.be_cache_dirty = true;
                }
            }
            Block::Container { kind: ContainerKind::CopperChest, .. } => {
                self.has_chests = true;
                self.has_random_tickables = true;
                if self.has_hoppers {
                    self.be_cache_dirty = true;
                }
            }
            Block::Container { kind: ContainerKind::Furnace, .. } => {
                self.has_furnaces = true;
                self.furnaces_need_wake = true;
                self.all_furnaces_sleeping = false;
                if self.has_hoppers {
                    self.be_cache_dirty = true;
                }
            }
            Block::Container { kind: ContainerKind::Cauldron, .. } => {
                self.has_random_tickables = true;
                if self.has_hoppers {
                    self.be_cache_dirty = true;
                }
            }
            Block::Container { .. } => {
                if self.has_hoppers {
                    self.be_cache_dirty = true;
                }
            }
            Block::Fluid { .. } | Block::BubbleColumn { .. } => self.has_fluids = true,
            Block::Slime => self.has_slippery_blocks = true,
            Block::Leaves { persistent: false, distance, .. } if *distance >= 7 => {
                self.has_random_tickables = true;
            }
            Block::Custom { id, props, .. } => {
                if self.has_hoppers && is_be_or_container_block(b) {
                    self.be_cache_dirty = true;
                }
                if props.get("waterlogged").map(String::as_str) == Some("true") {
                    self.has_fluids = true;
                }
                if (id == "pointed_dripstone"
                    && props.get("vertical_direction").map(String::as_str) == Some("down"))
                    || matches!(id.as_str(), "dragon_egg" | "anvil" | "chipped_anvil" | "damaged_anvil")
                    || id.ends_with("_concrete_powder")
                {
                    self.has_falling = true;
                }
                if id == "cactus" {
                    self.has_cactus = true;
                    self.has_zero_tick_plants = true;
                }
                if matches!(id.as_str(), "sugar_cane" | "bamboo") {
                    self.has_zero_tick_plants = true;
                }
                if matches!(id.as_str(), "campfire" | "soul_campfire") {
                    self.has_campfires = true;
                }
                if matches!(id.as_str(), "sponge" | "wet_sponge") {
                    self.has_sponges = true;
                }
                if id == "nether_portal" {
                    self.has_nether_portal = true;
                }
                if id == "end_portal" {
                    self.has_end_portal = true;
                }
                if id == "dirt" {
                    self.has_dirt = true;
                }
                if id == "grass_block" {
                    self.has_dirt = true;
                    self.has_grass_block = true;
                }
                if id == "daylight_detector" {
                    self.has_daylight_detectors = true;
                }
                if matches!(id.as_str(), "chest" | "trapped_chest" | "copper_chest") || id.ends_with("_copper_chest") {
                    self.has_chests = true;
                }
                if matches!(id.as_str(), "redstone_ore" | "deepslate_redstone_ore") {
                    self.has_redstone_ore = true;
                    if props.get("lit").map(String::as_str) == Some("true") {
                        self.has_random_tickables = true;
                        self.rt_cache_dirty = true;
                    }
                }
                if matches!(
                    id.as_str(),
                    "cactus" | "sugar_cane" | "wheat" | "carrots" | "potatoes" | "beetroots"
                        | "melon_stem" | "pumpkin_stem" | "snow" | "bamboo_sapling" | "bamboo"
                        | "nether_wart" | "cave_vines" | "twisting_vines" | "weeping_vines" | "vine"
                        | "farmland" | "grass_block" | "ice" | "spawner"
                        | "pointed_dripstone" | "budding_amethyst" | "nether_portal"
                        | "azalea" | "flowering_azalea" | "kelp" | "chorus_flower"
                        | "cauldron" | "water_cauldron" | "powder_snow_cauldron"
                        | "turtle_egg" | "sweet_berry_bush" | "cocoa"
                ) || id.ends_with("_sapling")
                    || b.is_decaying_leaf()
                    || (!id.starts_with("waxed_")
                        && !id.starts_with("oxidized_")
                        && (id.contains("copper") || id == "lightning_rod" || id.ends_with("_lightning_rod")))
                {
                    self.has_random_tickables = true;
                    self.rt_cache_dirty = true;
                }
                if matches!(id.as_str(), "creaking_heart" | "closed_eyeblossom" | "open_eyeblossom") {
                    self.has_pale_garden_blocks = true;
                }
                if id == "vault" {
                    self.has_vaults = true;
                }
                if id == "trial_spawner" {
                    self.has_trial_spawners = true;
                }
                if matches!(id.as_str(), "furnace" | "blast_furnace" | "smoker") {
                    self.has_furnaces = true;
                    self.furnaces_need_wake = true;
                    self.all_furnaces_sleeping = false;
                }
                if id == "brewing_stand" {
                    self.has_brewing_stands = true;
                    self.brewing_need_wake = true;
                    self.all_brewing_sleeping = false;
                }
                if matches!(id.as_str(), "sculk_shrieker" | "sculk_sensor" | "calibrated_sculk_sensor") {
                    self.has_sculk_sensors = true;
                }
                if id.ends_with("_wall") {
                    self.has_wallstone = true;
                }
                if id == "soul_sand" || id == "magma_block" {
                    self.has_bubble_bases = true;
                }
            }
            Block::Solid {
                material: Material::SoulSand | Material::MagmaBlock,
            } => self.has_bubble_bases = true,
            Block::Solid {
                material: Material::Dirt,
            } => self.has_dirt = true,
            Block::Solid {
                material: Material::GrassBlock,
            } => {
                self.has_dirt = true;
                self.has_grass_block = true;
                self.has_random_tickables = true;
                self.rt_cache_dirty = true;
            }
            Block::Solid {
                material: Material::Ice,
            } => {
                self.has_random_tickables = true;
                self.has_slippery_blocks = true;
            }
            Block::PressurePlate { .. }
            | Block::Tripwire { .. }
            | Block::Rail { kind: RailKind::Detector, .. } => {
                self.has_entity_sensors = true;
                self.physics_cache_dirty = true;
            }
            Block::Hopper { .. } => {
                self.has_hoppers = true;
                self.be_cache_dirty = true;
            }
            Block::SculkSensor { .. } => self.has_sculk_sensors = true,
            Block::Rail { kind: RailKind::Powered | RailKind::Activator, .. } => {
                self.has_powered_rails = true;
                self.rail_cache_dirty = true;
            }
            Block::Rail { .. } => {
                self.rail_cache_dirty = true;
            }
            Block::MovingPiston { .. } => self.has_moving_pistons = true,
            Block::DaylightDetector { .. } => self.has_daylight_detectors = true,
            _ => {}
        }
    }

    fn refresh_loaded_chunks(&mut self) {
        self.loaded_chunks.clear();
        for t in &self.chunk_tickets {
            if t.remaining_gt > 0 {
                let (cx, cz) = t.center;
                for dx in -t.radius..=t.radius {
                    for dz in -t.radius..=t.radius {
                        self.loaded_chunks.insert((cx + dx, cz + dz));
                    }
                }
            }
        }
        if self.rules.ender_pearl_loads_chunks {
            for e in &self.entities {
                if e.alive
                    && matches!(
                        e.kind,
                        EntityKind::Projectile {
                            kind: ProjectileKind::EnderPearl,
                            ..
                        }
                    )
                {
                    let cx = (e.pos[0].floor() as i32).div_euclid(16);
                    let cz = (e.pos[2].floor() as i32).div_euclid(16);
                    for dx in -1..=1 {
                        for dz in -1..=1 {
                            self.loaded_chunks.insert((cx + dx, cz + dz));
                        }
                    }
                }
            }
        }
    }

    /// Fused single-pass `from_circuit_version` initialization: computes ALL presence flags, allocates ±2-padded
    /// L1 `fast_grid` + `pending_tick_bits`, populates rail/physics caches, precomputes inline `CachedPoweredRail`
    /// masks, and collects initial specials/reactive targets in ONE `BTreeMap` scan instead of 8!
    fn initialize_world_fused(
        &mut self,
        b: Bounds,
        clean_fg_bounds: Option<(Pos, Pos)>,
        clean_ptb_bounds: Option<(Pos, Pos)>,
    ) {
        let mut falling = false;
        let mut fluids = !self.waterlogged.is_empty();
        let mut bubble_bases = false;
        let mut sensors = false;
        let mut hoppers = false;
        let mut sculk = false;
        let mut rails = false;
        let mut moving = false;
        let mut daylight = false;
        let mut random_tickables = false;
        let mut furnaces = false;
        let mut brewing_stands = false;
        let mut wallstone = false;
        let mut observers = false;
        let mut qc_blocks = false;
        let mut comparators = false;
        let mut chests = false;
        let mut dirt = false;
        let mut grass_block = false;
        let mut cactus = false;
        let mut dust = false;
        let mut nether_portal = false;
        let mut end_portal = false;
        let mut beacons = false;
        let mut conduits = false;
        let mut sculk_catalysts = false;
        let mut big_dripleaves = false;
        let mut trial_spawners = false;
        let mut tripwire_hooks = false;
        let mut redstone_ore = false;
        let mut campfires = false;
        let mut sponges = false;
        let mut zero_tick_plants = false;
        let mut pale_garden_blocks = false;
        let mut vaults = false;
        let mut dependents = false;
        let mut slippery = false;
        let mut any_initial_power_or_active = false;
        let mut dmin = Pos::new(i32::MAX, i32::MAX, i32::MAX);
        let mut dmax = Pos::new(i32::MIN, i32::MIN, i32::MIN);
        let mut hopper_positions: Vec<(Pos, Dir)> = Vec::new();
        let mut cmin = Pos::new(i32::MAX, i32::MAX, i32::MAX);
        let mut cmax = Pos::new(i32::MIN, i32::MIN, i32::MIN);

        if !self.blocks.is_empty() {
            let pad_min = b.min.add(-2, -2, -2);
            let pad_max = b.max.add(2, 2, 2);
            let sx = (pad_max.x as i64 - pad_min.x as i64 + 1).max(0) as u64;
            let sy = (pad_max.y as i64 - pad_min.y as i64 + 1).max(0) as u64;
            let sz = (pad_max.z as i64 - pad_min.z as i64 + 1).max(0) as u64;
            let vol = sx.saturating_mul(sy).saturating_mul(sz);
            if vol > 0 && vol <= 65_536 {
                // Wave 18 P1.1: Skip 15-24 KB memset when recycled grid was already sparse-cleared for these bounds!
                let fg_pre = clean_fg_bounds == Some((pad_min, pad_max));
                self.fast_grid.reset_bounds_precleared(pad_min, pad_max, FastCell::AIR, fg_pre);
                if !self.pending_tick_bits.is_empty() {
                    let ptb_pre = clean_ptb_bounds == Some((pad_min, pad_max));
                    self.pending_tick_bits.reset_bounds_precleared(pad_min, pad_max, 0u32, ptb_pre);
                }
                self.fast_grid_valid = true;
            } else {
                self.fast_grid = DenseGrid3D::empty();
                self.pending_tick_bits = DenseGrid3D::empty();
            }
        }

        let mut init_specials: Vec<(Pos, TickKind, u64)> = Vec::new();
        let mut all_positions = std::mem::take(&mut self.piston_changed_buf);
        all_positions.clear();
        let mut hook_positions: Vec<Pos> = Vec::new();
        let mut rmin = Pos::new(i32::MAX, i32::MAX, i32::MAX);
        let mut rmax = Pos::new(i32::MIN, i32::MIN, i32::MIN);
        let mut init_frosted_ice: Vec<Pos> = Vec::new();
        let mut init_jukeboxes: Vec<(Pos, u32)> = Vec::new();
        let mut init_corals: Vec<Pos> = Vec::new();
        let mut init_eggs: Vec<Pos> = Vec::new();

        for (&p, blk) in &self.blocks {
            let fc = FastCell::from_block(blk, self.rules);
            if fc.is_dependent() {
                dependents = true;
                dmin.x = dmin.x.min(p.x);
                dmin.y = dmin.y.min(p.y);
                dmin.z = dmin.z.min(p.z);
                dmax.x = dmax.x.max(p.x);
                dmax.y = dmax.y.max(p.y);
                dmax.z = dmax.z.max(p.z);
            }
            if is_slippery_block(blk) {
                slippery = true;
            }
            if self.fast_grid_valid {
                self.fast_grid.set_if_in_bounds(p, fc);
            }
            if !matches!(
                blk,
                Block::Air
                    | Block::Solid { .. }
                    | Block::Glass
                    | Block::TopSlab
                    | Block::Obsidian
                    | Block::GlazedTerracotta
                    | Block::Slime
                    | Block::Honey
                    | Block::Leaves { .. }
                    | Block::Fluid { .. }
                    | Block::BubbleColumn { .. }
                    | Block::Falling { .. }
                    | Block::PistonHead { .. }
                    | Block::MovingPiston { .. }
            ) {
                all_positions.push(p);
            }
            if !any_initial_power_or_active {
                any_initial_power_or_active = match blk {
                    Block::RedstoneBlock | Block::Torch { .. } | Block::Comparator { .. } | Block::DaylightDetector { .. }
                    | Block::SculkSensor { .. } | Block::Container { .. } => true,
                    Block::Lever { powered: true, .. }
                    | Block::Button { powered: true, .. }
                    | Block::Repeater { powered: true, .. }
                    | Block::Repeater { locked: true, .. }
                    | Block::Observer { powered: true, .. }
                    | Block::Lamp { lit: true }
                    | Block::CopperBulb { lit: true, .. }
                    | Block::CopperBulb { powered: true, .. }
                    | Block::Piston { extended: true, .. }
                    | Block::Door { open: true, .. }
                    | Block::Trapdoor { open: true }
                    | Block::FenceGate { open: true }
                    | Block::Hopper { locked: true, .. }
                    | Block::NoteBlock { powered: true, .. }
                    | Block::Dropper { triggered: true, .. }
                    | Block::Dispenser { triggered: true, .. }
                    | Block::Tripwire { triggered: true }
                    | Block::Rail { powered: true, .. }
                    | Block::Rail { kind: RailKind::Detector, .. } => true,
                    Block::Dust { power, .. }
                    | Block::PressurePlate { power, .. }
                    | Block::Target { power } if *power > 0 => true,
                    Block::Custom { .. } => true,
                    _ => false,
                };
            }
            match blk {
                Block::Dust { .. } => dust = true,
                Block::Falling { .. } => falling = true,
                Block::Leaves { persistent: false, distance, .. } if *distance >= 7 => {
                    random_tickables = true;
                    self.cached_random_tickables.push(p);
                }
                Block::Observer { powered, .. } => {
                    observers = true;
                    if *powered {
                        init_specials.push((p, TickKind::ObserverOff, 2));
                    }
                }
                Block::Button { powered: true, wood, .. } => {
                    init_specials.push((p, TickKind::ButtonRelease, if *wood { 30 } else { 20 }));
                }
                Block::Comparator { .. } => {
                    comparators = true;
                    cmin.x = cmin.x.min(p.x);
                    cmin.y = cmin.y.min(p.y);
                    cmin.z = cmin.z.min(p.z);
                    cmax.x = cmax.x.max(p.x);
                    cmax.y = cmax.y.max(p.y);
                    cmax.z = cmax.z.max(p.z);
                }
                Block::Piston { .. } | Block::Dropper { .. } | Block::Dispenser { .. } => qc_blocks = true,
                Block::CopperBulb { .. } => {
                    random_tickables = true;
                    self.cached_random_tickables.push(p);
                }
                Block::Container { kind: ContainerKind::Chest, .. } => chests = true,
                Block::Container { kind: ContainerKind::CopperChest, .. } => {
                    chests = true;
                    random_tickables = true;
                    self.cached_random_tickables.push(p);
                }
                Block::Container { kind: ContainerKind::Furnace, .. } => {
                    furnaces = true;
                    self.cached_furnaces.push(CachedFurnace::new(p, false, false, true, None));
                }
                Block::Container { kind: ContainerKind::Cauldron, .. } => {
                    random_tickables = true;
                    self.cached_random_tickables.push(p);
                }
                Block::Fluid { .. } | Block::BubbleColumn { .. } => fluids = true,
                Block::Solid { material: Material::SoulSand | Material::MagmaBlock } => bubble_bases = true,
                Block::Solid { material: Material::Dirt } => dirt = true,
                Block::Solid { material: Material::GrassBlock } => {
                    grass_block = true;
                    random_tickables = true;
                    self.cached_random_tickables.push(p);
                }
                Block::Solid { material: Material::Ice } => {
                    random_tickables = true;
                    self.cached_random_tickables.push(p);
                }
                Block::PressurePlate { .. } | Block::Tripwire { .. } => {
                    sensors = true;
                    self.cached_entity_sensors.push(p);
                }
                Block::Hopper { facing, .. } => {
                    hoppers = true;
                    hopper_positions.push((p, *facing));
                }
                Block::SculkSensor { .. } => sculk = true,
                Block::Rail { kind, axis, .. } => {
                    if matches!(kind, RailKind::Powered | RailKind::Activator) {
                        rails = true;
                        let fast_idx = if self.fast_grid_valid {
                            self.fast_grid.index_of(p).map(|i| i as u32).unwrap_or(u32::MAX)
                        } else {
                            u32::MAX
                        };
                        self.cached_powered_rails.push(CachedPoweredRail {
                            pos: p,
                            fast_idx,
                            kind: *kind,
                            axis: *axis,
                            reach_mask: 0,
                            adj_mask: 0,
                        });
                        rmin.x = rmin.x.min(p.x);
                        rmin.y = rmin.y.min(p.y);
                        rmin.z = rmin.z.min(p.z);
                        rmax.x = rmax.x.max(p.x);
                        rmax.y = rmax.y.max(p.y);
                        rmax.z = rmax.z.max(p.z);
                    } else if *kind == RailKind::Normal {
                        if let Some((uax, pax)) = detect_t_junction_axes(&self.blocks, p) {
                            self.cached_t_junction_rails.push((p, uax, pax));
                            rmin.x = rmin.x.min(p.x);
                            rmin.y = rmin.y.min(p.y);
                            rmin.z = rmin.z.min(p.z);
                            rmax.x = rmax.x.max(p.x);
                            rmax.y = rmax.y.max(p.y);
                            rmax.z = rmax.z.max(p.z);
                        }
                    } else if *kind == RailKind::Detector {
                        sensors = true;
                        self.cached_entity_sensors.push(p);
                    }
                }
                Block::MovingPiston { .. } => moving = true,
                Block::DaylightDetector { .. } => daylight = true,
                Block::Custom { id, props, .. } => {
                    if props.get("waterlogged").map(String::as_str) == Some("true") {
                        fluids = true;
                    }
                    match id.as_str() {
                        "pointed_dripstone" => {
                            if props.get("vertical_direction").map(String::as_str) == Some("down") {
                                falling = true;
                            }
                            random_tickables = true;
                            self.cached_random_tickables.push(p);
                        }
                        "cactus" => {
                            cactus = true;
                            zero_tick_plants = true;
                            random_tickables = true;
                            self.cached_cacti.push(p);
                            self.cached_random_tickables.push(p);
                        }
                        "bamboo" => {
                            zero_tick_plants = true;
                            random_tickables = true;
                            self.cached_random_tickables.push(p);
                        }
                        "campfire" | "soul_campfire" => campfires = true,
                        "sponge" | "wet_sponge" => sponges = true,
                        "dragon_egg" | "anvil" | "chipped_anvil" | "damaged_anvil" => falling = true,
                        "nether_portal" => {
                            nether_portal = true;
                            random_tickables = true;
                            self.cached_random_tickables.push(p);
                        }
                        "end_portal" => end_portal = true,
                        "soul_sand" | "magma_block" => bubble_bases = true,
                        "dirt" => dirt = true,
                        "daylight_detector" => daylight = true,
                        "furnace" => {
                            furnaces = true;
                            self.cached_furnaces.push(CachedFurnace::new(p, false, false, true, None));
                        }
                        "blast_furnace" => {
                            furnaces = true;
                            self.cached_furnaces.push(CachedFurnace::new(p, true, false, true, None));
                        }
                        "smoker" => {
                            furnaces = true;
                            self.cached_furnaces.push(CachedFurnace::new(p, false, true, true, None));
                        }
                        "brewing_stand" => {
                            brewing_stands = true;
                            self.cached_brewing_stands.push(p);
                        }
                        "sculk_shrieker" | "sculk_sensor" | "calibrated_sculk_sensor" => sculk = true,
                        "sculk_catalyst" => sculk_catalysts = true,
                        "big_dripleaf" => big_dripleaves = true,
                        "beacon" => beacons = true,
                        "conduit" => conduits = true,
                        "trial_spawner" => trial_spawners = true,
                        "vault" => vaults = true,
                        "creaking_heart" | "closed_eyeblossom" | "open_eyeblossom" => pale_garden_blocks = true,
                        "tripwire_hook" => {
                            tripwire_hooks = true;
                            hook_positions.push(p);
                        }
                        "beehive" | "bee_nest" => self.cached_beehives.push(p),
                        "turtle_egg" => {
                            self.cached_turtle_eggs.push(p);
                            random_tickables = true;
                            self.cached_random_tickables.push(p);
                        }
                        "sweet_berry_bush" => {
                            random_tickables = true;
                            self.cached_random_tickables.push(p);
                        }
                        "chest" | "trapped_chest" | "copper_chest" => chests = true,
                        "sugar_cane" => {
                            zero_tick_plants = true;
                            random_tickables = true;
                            self.cached_random_tickables.push(p);
                        }
                        "spawner" => {
                            random_tickables = true;
                            let mob = props.get("mob").cloned().unwrap_or_else(|| "creeper".into());
                            self.cached_spawners.push((p, mob));
                        }
                        "frosted_ice" => {
                            init_frosted_ice.push(p);
                        }
                        "jukebox" => {
                            if props.get("has_record").map(String::as_str) == Some("true")
                                && props.get("playing").map(String::as_str) != Some("false")
                            {
                                let disc = self
                                    .inventories
                                    .get(&p)
                                    .and_then(|inv| inv.slots.first().and_then(|s| s.as_ref()))
                                    .map(|s| s.item.as_str())
                                    .unwrap_or("music_disc_13");
                                let dur = props
                                    .get("song_ticks")
                                    .and_then(|s| s.parse::<u32>().ok())
                                    .unwrap_or_else(|| jukebox_song_duration_gt(disc))
                                    .max(1);
                                init_jukeboxes.push((p, dur));
                            }
                        }
                        "grass_block" => {
                            grass_block = true;
                            random_tickables = true;
                            self.cached_random_tickables.push(p);
                        }
                        "wheat" | "carrots" | "potatoes" | "beetroots"
                        | "melon_stem" | "pumpkin_stem" | "snow" | "bamboo_sapling"
                        | "nether_wart" | "cave_vines" | "twisting_vines" | "weeping_vines" | "vine"
                        | "farmland" | "ice" | "cocoa"
                        | "budding_amethyst" | "azalea" | "flowering_azalea" | "kelp" | "chorus_flower"
                        | "torchflower_crop" | "pitcher_crop"
                        | "cauldron" | "water_cauldron" | "powder_snow_cauldron" => {
                            random_tickables = true;
                            self.cached_random_tickables.push(p);
                        }
                        "redstone_ore" | "deepslate_redstone_ore" => {
                            redstone_ore = true;
                            if props.get("lit").map(String::as_str) == Some("true") {
                                random_tickables = true;
                                self.cached_random_tickables.push(p);
                            }
                        }
                        "poppy" | "dandelion" | "blue_orchid" | "allium" | "azure_bluet"
                        | "oxeye_daisy" | "cornflower" | "lily_of_the_valley" | "sunflower"
                        | "lilac" | "rose_bush" | "peony" | "wither_rose" | "torchflower" => {
                            self.cached_flowers.push(p);
                        }
                        _ => {
                            if id.ends_with("_concrete_powder") {
                                falling = true;
                            }
                            if id.ends_with("_wall") {
                                wallstone = true;
                            }
                            if id.ends_with("_copper_chest") {
                                chests = true;
                            }
                            if id.ends_with("_tulip") {
                                self.cached_flowers.push(p);
                            }
                            if is_living_coral_id(id) {
                                init_corals.push(p);
                            }
                            if id == "frogspawn" || id == "sniffer_egg" {
                                init_eggs.push(p);
                            }
                            if id.ends_with("_sapling")
                                || blk.is_decaying_leaf()
                                || (!id.starts_with("waxed_")
                                    && !id.starts_with("oxidized_")
                                    && (id.contains("copper") || id == "lightning_rod" || id.ends_with("_lightning_rod")))
                            {
                                random_tickables = true;
                                self.cached_random_tickables.push(p);
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        self.has_falling = falling;
        self.has_fluids = fluids;
        self.has_bubble_bases = bubble_bases;
        self.has_entity_sensors = sensors;
        self.has_hoppers = hoppers;
        self.has_sculk_sensors = sculk;
        self.has_powered_rails = rails;
        self.has_moving_pistons = moving;
        self.has_daylight_detectors = daylight;
        self.has_random_tickables = random_tickables;
        self.has_furnaces = furnaces;
        self.has_brewing_stands = brewing_stands;
        self.has_wallstone = wallstone;
        self.has_observers = observers;
        self.has_qc_blocks = qc_blocks;
        self.has_comparators = comparators;
        self.comparator_bbox = if comparators {
            Some((cmin.add(-2, -2, -2), cmax.add(2, 2, 2)))
        } else {
            None
        };
        self.has_chests = chests;
        self.has_dirt = dirt;
        self.has_grass_block = grass_block;
        self.has_cactus = cactus;
        self.has_dust = dust;
        self.has_nether_portal = nether_portal;
        self.has_end_portal = end_portal;
        self.has_beacons = beacons;
        self.has_conduits = conduits;
        self.has_sculk_catalysts = sculk_catalysts;
        self.has_big_dripleaves = big_dripleaves;
        self.has_trial_spawners = trial_spawners;
        self.has_tripwire_hooks = tripwire_hooks;
        self.has_redstone_ore = redstone_ore;
        self.has_campfires = campfires;
        self.has_sponges = sponges;
        self.has_zero_tick_plants = zero_tick_plants;
        self.has_pale_garden_blocks = pale_garden_blocks;
        self.has_vaults = vaults;
        self.has_dependents = dependents;
        self.has_slippery_blocks = slippery;
        self.dependent_bbox = if dependents {
            Some((dmin.add(-1, -1, -1), dmax.add(1, 1, 1)))
        } else {
            None
        };
        for (jp, jdur) in init_jukeboxes {
            self.jukebox_state.insert(jp, jdur);
        }
        for fp in init_frosted_ice {
            let dly = 20 + (splitmix64(&mut self.world_rng_state) % 21);
            init_specials.push((fp, TickKind::FrostedIceMelt, dly));
        }
        for ep in init_eggs {
            if let Some(dly) = self.hatch_delay(ep) {
                init_specials.push((ep, TickKind::EggHatch, dly));
            }
        }
        for cp in init_corals {
            if !self.is_coral_hydrated(cp) {
                let dly = 60 + (splitmix64(&mut self.world_rng_state) % 40);
                init_specials.push((cp, TickKind::CoralDry, dly));
            }
        }
        self.rail_direct_mask = 0;
        self.rail_direct_mask_valid = false;

        if !self.cached_cacti.is_empty() {
            self.cached_cacti.sort_by_key(|p| p.y);
        }
        self.rt_cache_dirty = false;
        if !hopper_positions.is_empty() {
            let mut hmin = Pos::new(i32::MAX, i32::MAX, i32::MAX);
            let mut hmax = Pos::new(i32::MIN, i32::MIN, i32::MIN);
            for (p, facing) in hopper_positions {
                let dst = p.offset(facing);
                let above = p.offset(Dir::Up);
                let dst_blk = get_block(&self.blocks, dst);
                let above_blk = get_block(&self.blocks, above);
                let (dst_slots, dst_is_shulker) = Inventory::slot_spec_for_block(dst_blk)
                    .map(|(s, sh)| (s as u8, sh))
                    .unwrap_or((0, false));
                let dst_is_chest = matches!(
                    dst_blk,
                    Block::Container { kind: ContainerKind::Chest | ContainerKind::CopperChest, .. }
                ) || matches!(dst_blk, Block::Custom { id, .. } if id == "chest" || id == "trapped_chest" || id == "copper_chest" || id.ends_with("_copper_chest"));
                let dst_is_composter = matches!(
                    dst_blk,
                    Block::Container { kind: ContainerKind::Composter, .. }
                ) || matches!(dst_blk, Block::Custom { id, .. } if id == "composter");
                let above_slots = Inventory::slot_spec_for_block(above_blk)
                    .map(|(s, _)| s as u8)
                    .unwrap_or(0);
                let above_is_furnace = matches!(
                    above_blk,
                    Block::Container { kind: ContainerKind::Furnace, .. }
                ) || matches!(above_blk, Block::Custom { id, .. } if matches!(id.as_str(), "furnace" | "blast_furnace" | "smoker"));
                let above_is_brewing = matches!(above_blk, Block::Custom { id, .. } if id == "brewing_stand");
                let above_is_bookshelf = matches!(above_blk, Block::Custom { id, .. } if id == "chiseled_bookshelf");
                let above_is_jukebox = matches!(above_blk, Block::Custom { id, .. } if id == "jukebox");
                let above_is_chest = matches!(
                    above_blk,
                    Block::Container { kind: ContainerKind::Chest | ContainerKind::CopperChest, .. }
                ) || matches!(above_blk, Block::Custom { id, .. } if id == "chest" || id == "trapped_chest" || id == "copper_chest" || id.ends_with("_copper_chest"));
                let above_is_composter = matches!(
                    above_blk,
                    Block::Container { kind: ContainerKind::Composter, .. }
                ) || matches!(above_blk, Block::Custom { id, .. } if id == "composter");
                hmin.x = hmin.x.min(p.x);
                hmin.y = hmin.y.min(p.y);
                hmin.z = hmin.z.min(p.z);
                hmax.x = hmax.x.max(p.x);
                hmax.y = hmax.y.max(p.y);
                hmax.z = hmax.z.max(p.z);
                self.cached_hoppers.push(CachedHopper {
                    pos: p,
                    facing,
                    dst,
                    above,
                    dst_slots,
                    dst_is_shulker,
                    dst_is_chest,
                    dst_is_composter,
                    above_slots,
                    above_is_furnace,
                    above_is_brewing,
                    above_is_bookshelf,
                    above_is_jukebox,
                    above_is_chest,
                    above_is_composter,
                    sleeping: false,
                });
            }
            self.hopper_bbox = Some((hmin.add(-2, -2, -2), hmax.add(2, 2, 2)));
        } else {
            self.hopper_bbox = None;
        }
        self.be_cache_dirty = false;

        if self.has_daylight_detectors {
            self.sync_daylight_detectors();
        }
        if self.has_fluids && self.has_bubble_bases {
            update_bubble_columns(&mut self.blocks, self.rules);
            if self.fast_grid_valid {
                for (&p, blk) in &self.blocks {
                    if matches!(blk, Block::BubbleColumn { .. }) {
                        self.fast_grid.set_if_in_bounds(p, FastCell::from_block(blk, self.rules));
                    }
                }
            }
        }

        if !self.cached_powered_rails.is_empty() {
            precompute_rail_masks_inplace(&mut self.cached_powered_rails);
        }
        if !self.cached_powered_rails.is_empty() || !self.cached_t_junction_rails.is_empty() {
            self.rail_bbox = Some((rmin.add(-2, -2, -2), rmax.add(2, 2, 2)));
        } else {
            self.rail_bbox = None;
        }

        if self.has_dust {
            self.dust_graph.rebuild_with_fast_opts(
                &self.blocks,
                if self.fast_grid_valid { Some(&self.fast_grid) } else { None },
                self.rules,
                true,
            );
            self.dust_graph.last_shape_changed.clear();
            let mut init_dust = Vec::new();
            self.dust_graph.recompute_dirty_fast(
                &mut self.blocks,
                Some(&mut self.fast_grid),
                self.fast_grid_valid,
                self.rules,
                &[],
                true,
                &mut init_dust,
                None,
                None,
            );
            self.lit_at_start = init_dust;
        }
        self.rail_cache_dirty = false;
        self.physics_cache_dirty = false;
        self.dust_graph_dirty = false;
        self.dust_positions_dirty = false;

        if self.has_powered_rails && !self.cached_powered_rails.is_empty() {
            let mut init_rc = Vec::new();
            recompute_all_rails_ordered_rails_v(
                &mut self.blocks,
                Some(&mut self.fast_grid),
                self.fast_grid_valid,
                self.rules,
                &[],
                &self.cached_powered_rails,
                Some(&self.dust_graph.pointing_masks),
                None,
                Some((&mut self.rail_direct_mask, &mut self.rail_direct_mask_valid)),
                &mut init_rc,
            );
        }
        if !self.cached_t_junction_rails.is_empty() {
            recompute_t_junction_rails_fast_v(
                &mut self.blocks,
                Some(&mut self.fast_grid),
                self.fast_grid_valid,
                self.rules,
                &self.cached_t_junction_rails,
                &self.dust_graph.pointing_masks,
                None,
            );
        }

        for (p, kind, delay) in init_specials {
            self.schedule_tick(p, kind, delay, 0);
        }
        // Wave 18 P1.2: Skip initial propagate_instant_internal when 0 emitters/active-reactive blocks exist at GT 0!
        if !all_positions.is_empty() && (any_initial_power_or_active || !self.entities.is_empty()) {
            self.propagate_instant_internal(&all_positions, false, false, true);
        }
        self.lit_at_start.clear();
        all_positions.clear();
        self.piston_changed_buf = all_positions;
        if !hook_positions.is_empty() {
            let mut hook_ch = Vec::new();
            for hp in hook_positions {
                self.sync_tripwire_line_from_hook(hp, &mut hook_ch, false, false);
            }
            if !hook_ch.is_empty() {
                self.propagate_instant(&hook_ch, false);
            }
        }
    }

    /// Exact Mojang `TripWireHookBlock.calculateState`: scans up to 40 contiguous string blocks
    /// from a `tripwire_hook` along its `facing` direction to find an opposing `tripwire_hook`.
    /// Updates `attached` & `powered` on BOTH hooks, schedules 10-GT `TripwireHookOff` release, and
    /// emits `VIB_ACTIVATE` (10) / `VIB_DEACTIVATE` (9).
    /// When `force_pulse_on_break` is true (non-shears break / piston / water flood), a previously
    /// attached hook whose string line broke emits a 10-GT power-15 pulse while detaching!
    fn sync_tripwire_line_from_hook(
        &mut self,
        hook_pos: Pos,
        changed: &mut Vec<Pos>,
        live: bool,
        force_pulse_on_break: bool,
    ) -> usize {
        let facing = match self.blocks.get(&hook_pos) {
            Some(Block::Custom { id, props, .. }) if id == "tripwire_hook" => {
                props.get("facing").and_then(|s| Dir::from_str(s)).unwrap_or(Dir::East)
            }
            _ => return 0,
        };
        if !facing.is_horizontal() {
            return 0;
        }
        let mut other_hook: Option<Pos> = None;
        let mut any_triggered = false;
        let mut string_count = 0usize;
        for step in 1..=41i32 {
            let p = hook_pos.offset_n(facing, step);
            let b = get_block(&self.blocks, p);
            if is_tripwire_string(b) {
                string_count += 1;
                if is_tripwire_triggered(b) {
                    any_triggered = true;
                }
            } else if let Block::Custom { id, props, .. } = b {
                if id == "tripwire_hook" {
                    let of = props.get("facing").and_then(|s| Dir::from_str(s)).unwrap_or(Dir::West);
                    if of == facing.opposite() && string_count >= 1 && string_count <= 40 {
                        other_hook = Some(p);
                    }
                }
                break;
            } else {
                break;
            }
        }

        let want_attached = other_hook.is_some();
        let want_powered = want_attached && any_triggered;
        let mut pulsed_count = 0usize;

        let targets: [Option<Pos>; 2] = [Some(hook_pos), other_hook];
        for t_opt in targets {
            let Some(hp) = t_opt else { continue };
            let (cur_att, cur_pow) = match self.blocks.get(&hp) {
                Some(Block::Custom { id, props, .. }) if id == "tripwire_hook" => (
                    props.get("attached").map(String::as_str) == Some("true"),
                    props.get("powered").map(String::as_str) == Some("true"),
                ),
                _ => continue,
            };
            let break_pulse = live && force_pulse_on_break && cur_att && !want_attached;
            let eff_want_pow = want_powered || break_pulse;
            if cur_att != want_attached || cur_pow != eff_want_pow {
                // On live release, let the 10-GT `TripwireHookOff` tick clear `powered` instead of instant off!
                let next_pow = if live && cur_pow && !eff_want_pow && want_attached {
                    self.schedule_tick(hp, TickKind::TripwireHookOff, 10, 0);
                    true
                } else {
                    eff_want_pow
                };
                if next_pow && live {
                    self.schedule_tick(hp, TickKind::TripwireHookOff, 10, 0);
                }
                if break_pulse && next_pow {
                    pulsed_count += 1;
                }
                if cur_att != want_attached || cur_pow != next_pow {
                    self.note_dirty_before(hp);
                    if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&hp) {
                        props.insert("attached".into(), if want_attached { "true" } else { "false" }.into());
                        props.insert("powered".into(), if next_pow { "true" } else { "false" }.into());
                    }
                    self.sync_fast_cell_at(hp);
                    changed.push(hp);
                    if live && cur_pow != next_pow {
                        self.emit_vibration(hp, if next_pow { VIB_ACTIVATE } else { VIB_DEACTIVATE });
                    }
                }
            } else if eff_want_pow && live {
                self.schedule_tick(hp, TickKind::TripwireHookOff, 10, 0);
            }
        }
        pulsed_count
    }

    /// Scan outward along both horizontal axes from a string/hook coordinate to sync attached hooks.
    fn sync_tripwire_hooks_for(&mut self, origin: Pos, changed: &mut Vec<Pos>, live: bool) {
        self.sync_tripwire_hooks_for_ex(origin, changed, live, false);
    }

    fn sync_tripwire_hooks_for_ex(
        &mut self,
        origin: Pos,
        changed: &mut Vec<Pos>,
        live: bool,
        force_pulse_on_break: bool,
    ) -> usize {
        if matches!(self.blocks.get(&origin), Some(Block::Custom { id, .. }) if id == "tripwire_hook") {
            return self.sync_tripwire_line_from_hook(origin, changed, live, force_pulse_on_break);
        }
        let mut pulsed = 0usize;
        for d in Dir::HORIZONTAL {
            for step in 1..=41i32 {
                let p = origin.offset_n(d, step);
                let b = get_block(&self.blocks, p);
                if is_tripwire_string(b) {
                    continue;
                }
                if matches!(b, Block::Custom { id, props, .. } if id == "tripwire_hook" && props.get("facing").and_then(|s| Dir::from_str(s)) == Some(d.opposite())) {
                    pulsed += self.sync_tripwire_line_from_hook(p, changed, live, force_pulse_on_break);
                }
                break;
            }
        }
        pulsed
    }

    /// Wave 16 Gap 9: Break a Tripwire string at `pos`:
    /// - `with_shears == true`: disarms the line cleanly (detaches both hooks with ZERO redstone pulse!)
    /// - `with_shears == false`: detaches both hooks AND emits a 10-GT power-15 pulse!
    pub fn break_tripwire(&mut self, pos: Pos, with_shears: bool) -> Result<(bool, usize), String> {
        if !is_tripwire_string(get_block(&self.blocks, pos)) {
            return Err(format!("No tripwire/string at {}", pos));
        }
        let mut hooks: Vec<Pos> = Vec::new();
        for d in Dir::HORIZONTAL {
            for step in 1..=41i32 {
                let p = pos.offset_n(d, step);
                let b = get_block(&self.blocks, p);
                if is_tripwire_string(b) {
                    continue;
                }
                if matches!(b, Block::Custom { id, props, .. } if id == "tripwire_hook" && props.get("facing").and_then(|s| Dir::from_str(s)) == Some(d.opposite())) {
                    if !hooks.contains(&p) {
                        hooks.push(p);
                    }
                }
                break;
            }
        }
        let mut changed = vec![pos];
        self.remove_block_sync(pos);
        self.waterlogged.remove(&pos);
        let mut hooks_pulsed = 0usize;
        for hp in hooks {
            hooks_pulsed += self.sync_tripwire_line_from_hook(hp, &mut changed, true, !with_shears);
        }
        self.propagate_instant(&changed, true);
        self.emit_vibration(pos, VIB_BLOCK_DESTROY);
        Ok((with_shears, hooks_pulsed))
    }

    /// Wave 16 Gap 1: When a `melon` or `pumpkin` is broken/crushed/exploded, revert any adjacent
    /// `attached_melon_stem` / `attached_pumpkin_stem` pointing at `fruit_pos` back to `age=7` stem!
    fn detach_adjacent_fruit_stems(&mut self, fruit_pos: Pos, fruit_id_opt: Option<&str>, changed: &mut Vec<Pos>) {
        for d in Dir::HORIZONTAL {
            let sp = fruit_pos.offset(d);
            let want_facing = d.opposite().as_str();
            let detach_to: Option<&'static str> = match self.blocks.get(&sp) {
                Some(Block::Custom { id, props, .. })
                    if props.get("facing").map(String::as_str) == Some(want_facing) =>
                {
                    if id == "attached_melon_stem" && fruit_id_opt.map(|f| f == "melon").unwrap_or(true) {
                        Some("melon_stem")
                    } else if id == "attached_pumpkin_stem" && fruit_id_opt.map(|f| f == "pumpkin").unwrap_or(true) {
                        Some("pumpkin_stem")
                    } else {
                        None
                    }
                }
                _ => None,
            };
            if let Some(stem_id) = detach_to {
                let mut np = BTreeMap::new();
                np.insert("age".into(), "7".into());
                self.set_block_sync(sp, Block::custom(stem_id, np));
                self.has_random_tickables = true;
                self.rt_cache_dirty = true;
                changed.push(sp);
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn rebuild_dust_and_rail_caches(&mut self) {
        let need_fast_grid = !self.fast_grid_valid;
        let need_scan = need_fast_grid || self.rail_cache_dirty || self.physics_cache_dirty;
        if !need_scan {
            if self.has_dust {
                self.dust_graph.rebuild_with_fast_opts(
                    &self.blocks,
                    if self.fast_grid_valid { Some(&self.fast_grid) } else { None },
                    self.rules,
                    self.dust_positions_dirty,
                );
            }
            self.dust_graph_dirty = false;
            self.dust_positions_dirty = false;
            return;
        }
        if self.rail_cache_dirty || need_fast_grid {
            self.cached_powered_rails.clear();
            self.cached_t_junction_rails.clear();
            self.rail_direct_mask = 0;
            self.rail_direct_mask_valid = false;
        }
        if self.physics_cache_dirty || need_fast_grid {
            self.cached_flowers.clear();
            self.cached_beehives.clear();
            self.cached_turtle_eggs.clear();
            self.cached_entity_sensors.clear();
        }
        let rebuild_rails = self.rail_cache_dirty || need_fast_grid;
        let rebuild_phys = self.physics_cache_dirty || need_fast_grid;
        let mut min_p = Pos::new(i32::MAX, i32::MAX, i32::MAX);
        let mut max_p = Pos::new(i32::MIN, i32::MIN, i32::MIN);
        for (&p, b) in &self.blocks {
            if need_fast_grid {
                min_p.x = min_p.x.min(p.x);
                min_p.y = min_p.y.min(p.y);
                min_p.z = min_p.z.min(p.z);
                max_p.x = max_p.x.max(p.x);
                max_p.y = max_p.y.max(p.y);
                max_p.z = max_p.z.max(p.z);
            }
            match b {
                Block::Rail { kind, axis, .. } => {
                    if rebuild_rails {
                        if matches!(kind, RailKind::Powered | RailKind::Activator) {
                            self.cached_powered_rails.push(CachedPoweredRail {
                                pos: p,
                                fast_idx: u32::MAX,
                                kind: *kind,
                                axis: *axis,
                                reach_mask: 0,
                                adj_mask: 0,
                            });
                        } else if *kind == RailKind::Normal {
                            if let Some((uax, pax)) = detect_t_junction_axes(&self.blocks, p) {
                                self.cached_t_junction_rails.push((p, uax, pax));
                            }
                        }
                    }
                    if rebuild_phys && *kind == RailKind::Detector {
                        self.cached_entity_sensors.push(p);
                    }
                }
                Block::PressurePlate { .. } | Block::Tripwire { .. } if rebuild_phys => {
                    self.cached_entity_sensors.push(p);
                }
                Block::Custom { id, .. } if rebuild_phys => {
                    if id == "beehive" || id == "bee_nest" {
                        self.cached_beehives.push(p);
                    } else if id == "turtle_egg" {
                        self.cached_turtle_eggs.push(p);
                    } else if matches!(
                        id.as_str(),
                        "poppy"
                            | "dandelion"
                            | "blue_orchid"
                            | "allium"
                            | "azure_bluet"
                            | "oxeye_daisy"
                            | "cornflower"
                            | "lily_of_the_valley"
                            | "sunflower"
                            | "lilac"
                            | "rose_bush"
                            | "peony"
                            | "wither_rose"
                            | "torchflower"
                    ) || id.ends_with("_tulip")
                    {
                        self.cached_flowers.push(p);
                    }
                }
                _ => {}
            }
        }
        if need_fast_grid {
            if !self.blocks.is_empty() {
                let pad_min = min_p.add(-2, -2, -2);
                let pad_max = max_p.add(2, 2, 2);
                let sx = (pad_max.x as i64 - pad_min.x as i64 + 1).max(0) as u64;
                let sy = (pad_max.y as i64 - pad_min.y as i64 + 1).max(0) as u64;
                let sz = (pad_max.z as i64 - pad_min.z as i64 + 1).max(0) as u64;
                let vol = sx.saturating_mul(sy).saturating_mul(sz);
                if vol > 0 && vol <= 65_536 {
                    self.fast_grid = DenseGrid3D::new(pad_min, pad_max, FastCell::AIR);
                    self.scratch.reset_bounds(Bounds::new(pad_min, pad_max));
                    self.pending_tick_bits = DenseGrid3D::new(pad_min, pad_max, 0u32);
                    // Re-sync any currently pending ticks into the new `pending_tick_bits` grid!
                    for t in &self.tick_queue {
                        if let Some(slot) = self.pending_tick_bits.get_mut(t.pos) {
                            *slot |= tick_kind_bit(t.kind);
                        }
                    }
                    let mut wm = self.tick_wheel_mask;
                    while wm != 0 {
                        let s = wm.trailing_zeros() as usize;
                        wm &= wm - 1;
                        for t in &self.tick_wheel[s] {
                            if let Some(slot) = self.pending_tick_bits.get_mut(t.pos) {
                                *slot |= tick_kind_bit(t.kind);
                            }
                        }
                    }
                    for (&p, b) in &self.blocks {
                        self.fast_grid
                            .set_if_in_bounds(p, FastCell::from_block(b, self.rules));
                    }
                    self.fast_grid_valid = true;
                } else {
                    self.fast_grid = DenseGrid3D::empty();
                    self.pending_tick_bits = DenseGrid3D::empty();
                    self.fast_grid_valid = false;
                }
            } else {
                self.fast_grid = DenseGrid3D::empty();
                self.pending_tick_bits = DenseGrid3D::empty();
                self.fast_grid_valid = false;
            }
        }
        if rebuild_rails {
            if self.cached_powered_rails.is_empty() && self.cached_t_junction_rails.is_empty() {
                self.rail_bbox = None;
            } else {
                for r in &mut self.cached_powered_rails {
                    r.fast_idx = if self.fast_grid_valid {
                        self.fast_grid.index_of(r.pos).map(|i| i as u32).unwrap_or(u32::MAX)
                    } else {
                        u32::MAX
                    };
                }
                precompute_rail_masks_inplace(&mut self.cached_powered_rails);
                let mut rmin = Pos::new(i32::MAX, i32::MAX, i32::MAX);
                let mut rmax = Pos::new(i32::MIN, i32::MIN, i32::MIN);
                for r in &self.cached_powered_rails {
                    let rp = r.pos;
                    rmin.x = rmin.x.min(rp.x);
                    rmin.y = rmin.y.min(rp.y);
                    rmin.z = rmin.z.min(rp.z);
                    rmax.x = rmax.x.max(rp.x);
                    rmax.y = rmax.y.max(rp.y);
                    rmax.z = rmax.z.max(rp.z);
                }
                for &(rp, _, _) in &self.cached_t_junction_rails {
                    rmin.x = rmin.x.min(rp.x);
                    rmin.y = rmin.y.min(rp.y);
                    rmin.z = rmin.z.min(rp.z);
                    rmax.x = rmax.x.max(rp.x);
                    rmax.y = rmax.y.max(rp.y);
                    rmax.z = rmax.z.max(rp.z);
                }
                self.rail_bbox = Some((rmin.add(-2, -2, -2), rmax.add(2, 2, 2)));
            }
        }
        if self.has_dust {
            self.dust_graph.rebuild_with_fast_opts(
                &self.blocks,
                if self.fast_grid_valid { Some(&self.fast_grid) } else { None },
                self.rules,
                self.dust_positions_dirty || need_fast_grid,
            );
        }
        self.rail_cache_dirty = false;
        self.physics_cache_dirty = false;
        self.dust_graph_dirty = false;
        self.dust_positions_dirty = false;
    }

    fn sync_daylight_detectors(&mut self) -> Vec<Pos> {
        let mut ch = Vec::new();
        let positions: Vec<(Pos, bool, u8, bool)> = self
            .blocks
            .iter()
            .filter_map(|(&p, b)| match b {
                Block::DaylightDetector { inverted, power } => Some((p, *inverted, *power, false)),
                Block::Custom { id, props, .. } if id == "daylight_detector" => {
                    let inv = props.get("inverted").map(String::as_str) == Some("true");
                    let cur = props
                        .get("power")
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(0);
                    Some((p, inv, cur, true))
                }
                _ => None,
            })
            .collect();
        if positions.is_empty() {
            return ch;
        }
        if self.light_cache_dirty || self.light_cache.is_none() {
            self.light_cache = Some(compute_light_grid_with_water_opacity(
                &self.blocks,
                &self.environment,
                self.rules.water_light_opacity,
            ));
            self.light_cache_dirty = false;
        }
        let updates: Vec<(Pos, u8, bool)> = {
            let light = self.light_cache.as_ref().unwrap();
            positions
                .into_iter()
                .filter_map(|(p, inv, cur, is_custom)| {
                    let sky = light.sky_light_at(p);
                    let want = daylight_detector_signal(sky, &self.environment, inv);
                    (want != cur).then_some((p, want, is_custom))
                })
                .collect()
        };
        for (p, want, is_custom) in updates {
            self.note_dirty_before(p);
            if is_custom {
                if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&p) {
                    props.insert("power".into(), want.to_string());
                }
            } else if let Some(Block::DaylightDetector { power, .. }) = self.blocks.get_mut(&p) {
                *power = want;
            }
            self.sync_fast_cell_at(p);
            ch.push(p);
        }
        ch
    }

    pub fn set_world_time(&mut self, time: u64) {
        self.world_time = time % 24000;
        self.environment.time_of_day = self.world_time as u32;
        self.light_cache_dirty = true;
        if self.has_daylight_detectors {
            let ch = self.sync_daylight_detectors();
            if !ch.is_empty() {
                self.propagate_instant(&ch, true);
            }
        }
    }

    pub fn set_environment(&mut self, env: WorldEnvironment) {
        self.world_time = (env.time_of_day % 24000) as u64;
        self.rules.movable_tile_entities = env
            .movable_block_entities
            .unwrap_or(self.version.rules().movable_tile_entities);
        self.environment = env;
        self.light_cache_dirty = true;
        if self.has_daylight_detectors {
            let ch = self.sync_daylight_detectors();
            if !ch.is_empty() {
                self.propagate_instant(&ch, true);
            }
        }
    }

    /// Mount `passenger_id` onto a Minecart or Boat `vehicle_id` (released automatically by powered Activator Rail!).
    pub fn mount_entity(&mut self, passenger_id: u32, vehicle_id: u32) -> bool {
        let has_p = self.entities.iter().any(|e| e.alive && e.id == passenger_id);
        let has_v = self.entities.iter().any(|e| {
            e.alive
                && e.id == vehicle_id
                && matches!(e.kind, EntityKind::Minecart { .. } | EntityKind::Boat { .. })
        });
        if !has_p || !has_v {
            return false;
        }
        self.entity_meta.entry(vehicle_id).or_default().passenger = Some(passenger_id);
        self.entity_meta.entry(passenger_id).or_default().vehicle = Some(vehicle_id);
        self.entity_meta_flags |= EM_HAS_PASSENGER;
        true
    }

    /// Give or clear an Allay's held filter item (authentic Java 1.19+ non-stackable item sorter API!).
    pub fn give_allay_item(&mut self, entity_id: u32, item: Option<&str>) -> bool {
        let is_allay = self.entities.iter().any(|e| {
            e.alive
                && e.id == entity_id
                && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Allay, .. })
        });
        if !is_allay {
            return false;
        }
        let clean = item
            .map(|s| s.strip_prefix("minecraft:").unwrap_or(s).to_ascii_lowercase())
            .filter(|s| !s.is_empty());
        self.entity_meta.entry(entity_id).or_default().allay_held_item = clean;
        true
    }

    /// Manually interact with / touch `redstone_ore` or `deepslate_redstone_ore` (`lit="true"`, BUD/Observer trigger with ZERO Sculk vibration!).
    pub fn interact_redstone_ore(&mut self, pos: Pos) -> bool {
        if !get_block(&self.blocks, pos).is_redstone_ore() {
            return false;
        }
        let already_lit = matches!(
            self.blocks.get(&pos),
            Some(Block::Custom { props, .. }) if props.get("lit").map(String::as_str) == Some("true")
        );
        if already_lit {
            return false;
        }
        self.note_dirty_before(pos);
        if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&pos) {
            props.insert("lit".into(), "true".into());
        }
        self.sync_fast_cell_at(pos);
        self.light_cache_dirty = true;
        self.has_redstone_ore = true;
        self.has_random_tickables = true;
        self.rt_cache_dirty = true;
        self.propagate_instant(&[pos], true);
        true
    }

    /// Detonate a Creeper entity using exact vanilla power (`6.0` if `charged`, else `3.0`)!
    /// Charged Creeper blasts that kill a Zombie, Skeleton, Creeper, or Piglin drop 1 matching mob head!
    pub fn detonate_creeper(&mut self, entity_id: u32) -> bool {
        let Some(ci) = self.entities.iter().position(|e| {
            e.alive
                && e.id == entity_id
                && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Creeper, .. })
        }) else {
            return false;
        };
        let charged = self.entity_meta.get(&entity_id).map(|m| m.charged).unwrap_or(false);
        let status_cloud = if self.rules.has_lingering_potion {
            self.entity_meta.get(&entity_id).and_then(crate::physics::creeper_status_cloud_effect)
        } else {
            None
        };
        let center = [
            self.entities[ci].pos[0],
            self.entities[ci].pos[1] + 0.5,
            self.entities[ci].pos[2],
        ];
        self.entities[ci].alive = false;
        // Track alive head-eligible mobs before the blast so charged kills drop authentic mob heads!
        let pre_mobs: Vec<(u32, MobKind, [f64; 3])> = if charged {
            self.entities
                .iter()
                .filter_map(|e| {
                    if !e.alive || e.id == entity_id {
                        return None;
                    }
                    if let EntityKind::Mob { mob_type, .. } = e.kind {
                        if matches!(
                            mob_type,
                            MobKind::Zombie
                                | MobKind::Skeleton
                                | MobKind::WitherSkeleton
                                | MobKind::Creeper
                                | MobKind::Piglin
                        ) {
                            return Some((e.id, mob_type, e.pos));
                        }
                    }
                    None
                })
                .collect()
        } else {
            Vec::new()
        };
        let power = if charged { 6.0_f32 } else { 3.0_f32 };
        let dirty_opt = if self.track_dirty { Some(&mut self.dirty_orig) } else { None };
        let (rec, changed) = execute_explosion_ex(
            self.gt,
            center,
            power,
            ExplosionOpts {
                causes_fire: false,
                drop_decay: true,
                is_wither_blue: false,
                ignore_water: false,
            },
            &mut self.world_rng_state,
            &mut self.blocks,
            &self.waterlogged,
            Some(&mut self.inventories),
            &mut self.entities,
            Some(&mut self.entity_meta),
            &mut self.next_entity_id,
            dirty_opt,
        );
        for &dp in &rec.destroyed_positions {
            self.waterlogged.remove(&dp);
        }
        // Mark fatally blasted mobs as dead (split Slime/MagmaCube immediately; preserve Trial death effects for physics!).
        let mut extra_splits: Vec<Entity> = Vec::new();
        for e in &mut self.entities {
            if e.alive {
                if let EntityKind::Mob { mob_type, health, max_health, .. } = e.kind {
                    if health <= 0.0 {
                        let has_death_fx = self.entity_meta.get(&e.id).map_or(false, |m| {
                            m.oozing_ticks > 0 || m.weaving_ticks > 0 || m.wind_charged_ticks > 0
                        });
                        if !has_death_fx {
                            e.alive = false;
                            if matches!(mob_type, MobKind::Slime | MobKind::MagmaCube) {
                                let sz = MobKind::slime_size_of(max_health, self.entity_meta.get(&e.id));
                                if sz > 1 {
                                    spawn_slime_split_children(
                                        mob_type,
                                        e.pos,
                                        sz,
                                        &mut self.next_entity_id,
                                        &mut self.entity_meta,
                                        &mut self.world_rng_state,
                                        &mut extra_splits,
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        self.entities.extend(extra_splits);
        if let Some((eff_name, half_dur)) = status_cloud {
            let cid = self.next_entity_id;
            self.next_entity_id += 1;
            self.entities.push(crate::physics::make_area_effect_cloud(
                cid,
                center,
                eff_name.into(),
                2.5,
                half_dur.max(600),
                10,
                false,
            ));
        }
        if charged {
            for (mid, mk, mpos) in pre_mobs {
                let died = self.entities.iter().any(|e| {
                    e.id == mid
                        && (!e.alive
                            || matches!(e.kind, EntityKind::Mob { health, .. } if health <= 0.0))
                });
                if died {
                    let head = match mk {
                        MobKind::Zombie => "zombie_head",
                        MobKind::Skeleton => "skeleton_skull",
                        MobKind::WitherSkeleton => "wither_skeleton_skull",
                        MobKind::Creeper => "creeper_head",
                        MobKind::Piglin => "piglin_head",
                        _ => continue,
                    };
                    let hid = self.next_entity_id;
                    self.next_entity_id += 1;
                    self.entities.push(Entity {
                        id: hid,
                        pos: [mpos[0], mpos[1] + 0.3, mpos[2]],
                        vel: [0.0, 0.12, 0.0],
                        kind: EntityKind::Item {
                            name: head.into(),
                            count: 1,
                        },
                        age: 0,
                        on_ground: false,
                        alive: true,
                    });
                    // Java Edition: a single charged creeper blast drops at most 1 mob head; Bedrock drops heads for ALL killed eligible mobs!
                    if !self.rules.charged_creeper_multi_head {
                        break;
                    }
                }
            }
        }
        if self.record_events {
            self.events.push(SimEvent::Explosion {
                gt: rec.gt,
                pos: rec.pos,
                blocks_destroyed: rec.blocks_destroyed,
                entities_pushed: rec.entities_pushed,
            });
        }
        self.explosions.push(rec);
        self.entity_presence_mask = compute_entity_presence_mask(&self.entities);
        if !changed.is_empty() {
            for &cp in &changed {
                self.sync_fast_cell_at(cp);
                self.mark_dust_dirty_if_near(cp);
            }
            self.light_cache_dirty = true;
            self.propagate_instant(&changed, true);
        }
        let cpos = Pos::new(center[0].floor() as i32, center[1].floor() as i32, center[2].floor() as i32);
        self.emit_vibration(cpos, VIB_EXPLOSION);
        true
    }

    /// Right-click a Bed block: safe in Overworld (`Ok(false)`), detonates with power 5.0 + `causes_fire = true`
    /// in Nether & End (removing both bed halves first, exact Mojang `BedBlock.useWithoutItem`).
    pub fn interact_bed(&mut self, pos: Pos) -> Result<bool, String> {
        let partner = match self.blocks.get(&pos) {
            Some(Block::Custom { id, props, .. }) if id == "bed" || id.ends_with("_bed") => {
                let facing = props.get("facing").and_then(|s| Dir::from_str(s)).unwrap_or(Dir::North);
                let part = props.get("part").map(String::as_str).unwrap_or("foot");
                let pdir = if part == "head" { facing.opposite() } else { facing };
                let cand = pos.offset(pdir);
                let is_partner = matches!(
                    self.blocks.get(&cand),
                    Some(Block::Custom { id: pid, .. }) if pid == "bed" || pid.ends_with("_bed")
                );
                is_partner.then_some(cand)
            }
            _ => return Err(format!("No bed block at {}", pos)),
        };
        if self.environment.dimension == Dimension::Overworld {
            return Ok(false);
        }
        let mut all_changed = vec![pos];
        self.remove_block_sync(pos);
        self.waterlogged.remove(&pos);
        if let Some(pp) = partner {
            self.remove_block_sync(pp);
            self.waterlogged.remove(&pp);
            all_changed.push(pp);
        }
        let center = [pos.x as f64 + 0.5, pos.y as f64 + 0.5, pos.z as f64 + 0.5];
        let dirty_opt = if self.track_dirty { Some(&mut self.dirty_orig) } else { None };
        let (rec, exp_changed) = execute_explosion_ex(
            self.gt,
            center,
            5.0,
            ExplosionOpts {
                causes_fire: true,
                drop_decay: true,
                is_wither_blue: false,
                ignore_water: false,
            },
            &mut self.world_rng_state,
            &mut self.blocks,
            &self.waterlogged,
            Some(&mut self.inventories),
            &mut self.entities,
            Some(&mut self.entity_meta),
            &mut self.next_entity_id,
            dirty_opt,
        );
        for &dp in &rec.destroyed_positions {
            self.waterlogged.remove(&dp);
        }
        all_changed.extend(exp_changed);
        if self.record_events {
            self.events.push(SimEvent::Explosion {
                gt: rec.gt,
                pos: rec.pos,
                blocks_destroyed: rec.blocks_destroyed,
                entities_pushed: rec.entities_pushed,
            });
        }
        self.explosions.push(rec);
        self.entity_presence_mask = compute_entity_presence_mask(&self.entities);
        for &cp in &all_changed {
            self.sync_fast_cell_at(cp);
            self.mark_dust_dirty_if_near(cp);
        }
        self.light_cache_dirty = true;
        self.propagate_instant(&all_changed, true);
        self.emit_vibration(pos, VIB_EXPLOSION);
        Ok(true)
    }

    /// Right-click a Respawn Anchor: requires Java 1.16+ / Bedrock (`rules.has_respawn_anchor`).
    /// If `charges == 0` or in Nether, safe (`Ok(false)`). In Overworld/End with `charges > 0`,
    /// detonates with power 5.0 + `causes_fire = true` (exact Mojang `RespawnAnchorBlock.explode`).
    pub fn interact_respawn_anchor(&mut self, pos: Pos) -> Result<bool, String> {
        if !self.rules.has_respawn_anchor {
            return Err("respawn_anchor not available in this Minecraft version".into());
        }
        let charges = match self.blocks.get(&pos) {
            Some(Block::Custom { id, props, .. }) if id == "respawn_anchor" => {
                props.get("charges").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0)
            }
            _ => return Err(format!("No respawn_anchor at {}", pos)),
        };
        if charges == 0 || self.environment.dimension == Dimension::Nether {
            return Ok(false);
        }
        self.remove_block_sync(pos);
        self.waterlogged.remove(&pos);
        let center = [pos.x as f64 + 0.5, pos.y as f64 + 0.5, pos.z as f64 + 0.5];
        let dirty_opt = if self.track_dirty { Some(&mut self.dirty_orig) } else { None };
        let (rec, exp_changed) = execute_explosion_ex(
            self.gt,
            center,
            5.0,
            ExplosionOpts {
                causes_fire: true,
                drop_decay: true,
                is_wither_blue: false,
                ignore_water: false,
            },
            &mut self.world_rng_state,
            &mut self.blocks,
            &self.waterlogged,
            Some(&mut self.inventories),
            &mut self.entities,
            Some(&mut self.entity_meta),
            &mut self.next_entity_id,
            dirty_opt,
        );
        for &dp in &rec.destroyed_positions {
            self.waterlogged.remove(&dp);
        }
        let mut all_changed = vec![pos];
        all_changed.extend(exp_changed);
        if self.record_events {
            self.events.push(SimEvent::Explosion {
                gt: rec.gt,
                pos: rec.pos,
                blocks_destroyed: rec.blocks_destroyed,
                entities_pushed: rec.entities_pushed,
            });
        }
        self.explosions.push(rec);
        self.entity_presence_mask = compute_entity_presence_mask(&self.entities);
        for &cp in &all_changed {
            self.sync_fast_cell_at(cp);
            self.mark_dust_dirty_if_near(cp);
        }
        self.light_cache_dirty = true;
        self.propagate_instant(&all_changed, true);
        self.emit_vibration(pos, VIB_EXPLOSION);
        Ok(true)
    }

    /// Click/attack a Dragon Egg: exact Mojang `DragonEggBlock.teleport` — up to 1000 deterministic
    /// SplitMix64 trials within `dx in -15..=15, dy in -7..=7, dz in -15..=15` into an Air cell (`y >= -64`),
    /// triggering Observers + `VIB_TELEPORT` + enabling gravity on the destination.
    pub fn interact_dragon_egg(&mut self, pos: Pos) -> Option<Pos> {
        let is_egg = matches!(
            self.blocks.get(&pos),
            Some(Block::Custom { id, .. }) if id == "dragon_egg"
        ) || matches!(
            self.blocks.get(&pos),
            Some(Block::Falling { kind: GravityKind::DragonEgg })
        );
        if !is_egg {
            return None;
        }
        for _ in 0..1000 {
            let rx = (crate::physics::splitmix64(&mut self.world_rng_state) % 31) as i32 - 15;
            let ry = (crate::physics::splitmix64(&mut self.world_rng_state) % 15) as i32 - 7;
            let rz = (crate::physics::splitmix64(&mut self.world_rng_state) % 31) as i32 - 15;
            let dst = pos.add(rx, ry, rz);
            if dst != pos && dst.y >= -64 && get_block(&self.blocks, dst).is_air() {
                self.remove_block_sync(pos);
                self.set_block_sync(dst, Block::custom("dragon_egg", BTreeMap::new()));
                self.has_falling = true;
                self.light_cache_dirty = true;
                self.mark_dust_dirty_if_near(pos);
                self.mark_dust_dirty_if_near(dst);
                self.propagate_instant(&[pos, dst], true);
                self.emit_vibration(pos, VIB_TELEPORT);
                self.emit_vibration(dst, VIB_TELEPORT);
                return Some(dst);
            }
        }
        None
    }

    /// Set horizontal paddling thrust `[tx, tz]` (`-1.0..=1.0`) on a Boat entity for Blue/Packed Ice highway simulation.
    pub fn set_boat_input(&mut self, entity_id: u32, thrust: [f32; 2]) -> Result<(), String> {
        let ok = self
            .entities
            .iter()
            .any(|e| e.alive && e.id == entity_id && matches!(e.kind, EntityKind::Boat { .. }));
        if !ok {
            return Err(format!("No alive Boat entity with id {}", entity_id));
        }
        let m = self.entity_meta.entry(entity_id).or_default();
        m.boat_thrust = [thrust[0].clamp(-1.0, 1.0), thrust[1].clamp(-1.0, 1.0)];
        Ok(())
    }

    /// Helper: step down an unwaxed copper block by 1 oxidation stage (or fully clean if `full_clean == true`).
    fn deoxidize_copper_block(blk: &Block, full_clean: bool) -> Option<Block> {
        let Block::Custom { id, props, .. } = blk else {
            return None;
        };
        if id.starts_with("waxed_") || !id.contains("copper") && !id.ends_with("_lightning_rod") {
            return None;
        }
        let clean_one = |s: &str| -> Option<String> {
            if s == "oxidized_copper" {
                Some("weathered_copper".into())
            } else if s == "weathered_copper" {
                Some("exposed_copper".into())
            } else if s == "exposed_copper" {
                Some("copper_block".into())
            } else if let Some(rest) = s.strip_prefix("oxidized_") {
                Some(format!("weathered_{}", rest))
            } else if let Some(rest) = s.strip_prefix("weathered_") {
                Some(format!("exposed_{}", rest))
            } else if let Some(rest) = s.strip_prefix("exposed_") {
                Some(rest.to_string())
            } else {
                None
            }
        };
        let make_block = |nid: String| -> Block {
            // Wave 19 Bug #5: Restore native `Block::CopperBulb` (preserving `FC_BULB`) instead of `Block::Custom("copper_bulb")`!
            if nid == "copper_bulb" {
                Block::CopperBulb {
                    lit: props.get("lit").map(String::as_str) == Some("true"),
                    powered: props.get("powered").map(String::as_str) == Some("true"),
                }
            } else {
                Block::custom(nid, props.clone())
            }
        };
        if full_clean {
            let mut cur = id.clone();
            let mut changed_any = false;
            while let Some(next) = clean_one(&cur) {
                cur = next;
                changed_any = true;
            }
            if changed_any {
                Some(make_block(cur))
            } else {
                None
            }
        } else {
            clean_one(id).map(make_block)
        }
    }

    /// Strike a Lightning Bolt at `pos`:
    /// - Redirects to nearest sky-exposed Lightning Rod within `rules.lightning_rod_radius` (128 Java / 64 Bedrock; tie-break highest Y)
    /// - Powers the struck rod (SS=15 strong to attached face, weak to all 6 neighbors) for exact 8 GT
    /// - Authentic Mojang copper de-oxidation: fully cleans anchor copper + 3–5 random walks stepping unwaxed copper down 1 stage (`waxed_*` immune)
    /// - Converts mobs within 3 blocks (`Creeper -> Charged`, `Villager -> Witch`, `Pig -> ZombifiedPiglin`, `Mooshroom red <-> brown`) + 5.0 dmg & 160-GT fire on others!
    pub fn strike_lightning(&mut self, pos: Pos) {
        let mut changed = Vec::new();
        let rad = self.rules.lightning_rod_radius;
        let mut strike_pos = pos;
        let mut struck_rod: Option<Pos> = None;
        if rad > 0 {
            let rad2 = (rad as i64) * (rad as i64);
            let mut best: Option<(i64, i32, Pos)> = None;
            for (&p, b) in &self.blocks {
                if !b.is_lightning_rod() {
                    continue;
                }
                let dx = (p.x - pos.x) as i64;
                let dy = (p.y - pos.y) as i64;
                let dz = (p.z - pos.z) as i64;
                let d2 = dx * dx + dy * dy + dz * dz;
                if d2 <= rad2 && can_see_sky(&self.blocks, p) {
                    let cand = (d2, -p.y, p);
                    if best.map(|cur| cand < cur).unwrap_or(true) {
                        best = Some(cand);
                    }
                }
            }
            if let Some((_, _, rp)) = best {
                strike_pos = rp;
                struck_rod = Some(rp);
            }
        }
        if let Some(rp) = struck_rod {
            self.note_dirty_before(rp);
            if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&rp) {
                props.insert("powered".into(), "true".into());
            }
            self.sync_fast_cell_at(rp);
            self.schedule_tick(rp, TickKind::LightningRodOff, 8, 0);
            changed.push(rp);
        }

        // Authentic Mojang `LightningBolt.clearCopperOnLightningStrike`:
        // Anchor is the block attached behind the struck rod (default Down), or `strike_pos` itself.
        let anchor = if let Some(rp) = struck_rod {
            let attach_dir = match self.blocks.get(&rp) {
                Some(Block::Custom { props, .. }) => props
                    .get("facing")
                    .and_then(|s| Dir::from_str(s))
                    .map(Dir::opposite)
                    .unwrap_or(Dir::Down),
                _ => Dir::Down,
            };
            rp.offset(attach_dir)
        } else {
            strike_pos
        };
        if let Some(cleaned_anchor) = Self::deoxidize_copper_block(get_block(&self.blocks, anchor), true) {
            self.set_block_sync(anchor, cleaned_anchor);
            changed.push(anchor);
        }
        // Also fully clean the rod itself if it is an unwaxed oxidized lightning rod!
        if let Some(rp) = struck_rod {
            if let Some(cleaned_rod) = Self::deoxidize_copper_block(get_block(&self.blocks, rp), true) {
                self.set_block_sync(rp, cleaned_rod);
                if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&rp) {
                    props.insert("powered".into(), "true".into());
                }
                self.sync_fast_cell_at(rp);
                changed.push(rp);
            }
        }
        // 3–5 random walks from `anchor`, stepping adjacent unwaxed copper down 1 oxidation stage per visit!
        let n_walks = 3 + (crate::physics::splitmix64(&mut self.world_rng_state) % 3) as usize;
        for _ in 0..n_walks {
            let mut cur = anchor;
            let steps = 1 + (crate::physics::splitmix64(&mut self.world_rng_state) % 10) as usize;
            for _ in 0..steps {
                let mut candidates = Vec::new();
                for ox in -1..=1 {
                    for oy in -1..=1 {
                        for oz in -1..=1 {
                            if ox == 0 && oy == 0 && oz == 0 {
                                continue;
                            }
                            let np = cur.add(ox, oy, oz);
                            if Self::deoxidize_copper_block(get_block(&self.blocks, np), false).is_some() {
                                candidates.push(np);
                            }
                        }
                    }
                }
                if candidates.is_empty() {
                    break;
                }
                let pick_idx = crate::detmath::pick(crate::physics::splitmix64(&mut self.world_rng_state), candidates.len());
                let np = candidates[pick_idx];
                if let Some(next_blk) = Self::deoxidize_copper_block(get_block(&self.blocks, np), false) {
                    self.set_block_sync(np, next_blk);
                    changed.push(np);
                }
                cur = np;
            }
        }

        // Authentic vanilla 3-block mob conversions & lightning damage (`|dx|<=3, |dz|<=3, dy in -1..=3` around `strike_pos`)!
        let sc = strike_pos.center();
        let mut lightning_dmg_ids: Vec<u32> = Vec::new();
        for e in &mut self.entities {
            if !e.alive {
                continue;
            }
            let dx = (e.pos[0] - sc[0]).abs();
            let dz = (e.pos[2] - sc[2]).abs();
            let dy = e.pos[1] - (strike_pos.y as f64);
            if dx > 3.5 || dz > 3.5 || dy < -2.0 || dy > 3.5 {
                continue;
            }
            if let EntityKind::Mob {
                mob_type,
                health,
                max_health,
                on_fire,
                ..
            } = &mut e.kind
            {
                match *mob_type {
                    MobKind::Creeper => {
                        self.entity_meta.entry(e.id).or_default().charged = true;
                    }
                    MobKind::Villager => {
                        *mob_type = MobKind::Witch;
                        *max_health = MobKind::Witch.max_health();
                        *health = *max_health;
                    }
                    MobKind::Pig => {
                        *mob_type = MobKind::ZombifiedPiglin;
                        *max_health = MobKind::ZombifiedPiglin.max_health();
                        *health = *max_health;
                    }
                    MobKind::Mooshroom => {
                        let m = self.entity_meta.entry(e.id).or_default();
                        m.mooshroom_brown = !m.mooshroom_brown;
                    }
                    MobKind::CopperGolem => {
                        let m = self.entity_meta.entry(e.id).or_default();
                        if !m.copper_waxed {
                            m.copper_oxidation = 0;
                            m.copper_ox_timer = 0;
                        }
                    }
                    other => {
                        if !other.immune_to_fire() {
                            *on_fire = (*on_fire).max(160);
                            lightning_dmg_ids.push(e.id);
                        }
                    }
                }
            }
        }
        // Wave 19 Bug #5: Route lightning mob damage through unified `damage_mob_ex` (respects Totem, loot, XP, Slime split, Trial effects)!
        for eid in lightning_dmg_ids {
            let _ = self.damage_mob_ex(eid, 5.0);
        }
        if !changed.is_empty() {
            for &cp in &changed {
                self.mark_dust_dirty_if_near(cp);
            }
            self.propagate_instant(&changed, true);
        }
        self.emit_vibration(strike_pos, VIB_EXPLOSION);
    }

    /// Exact Mojang `SpongeBlock.removeWaterBreadthFirstSearch`: absorbs up to 65 water/bubble/kelp/seagrass/waterlogged cells
    /// within Manhattan depth <= 6, un-waterlogs without destroying host blocks, and converts `sponge -> wet_sponge`!
    fn try_absorb_sponge(&mut self, pos: Pos, changed: &mut Vec<Pos>) -> usize {
        if !matches!(self.blocks.get(&pos), Some(Block::Custom { id, .. }) if id == "sponge") {
            return 0;
        }
        let mut queue: VecDeque<(Pos, u8)> = VecDeque::new();
        let mut visited: FastSet<Pos> = fast_set();
        queue.push_back((pos, 0));
        visited.insert(pos);
        let mut absorbed = 0usize;

        while let Some((cur, depth)) = queue.pop_front() {
            if absorbed >= 65 {
                break;
            }
            for d in Dir::ALL {
                if absorbed >= 65 {
                    break;
                }
                let np = cur.offset(d);
                if !visited.insert(np) {
                    continue;
                }
                let nblk = get_block(&self.blocks, np).clone();
                let mut did_absorb = false;
                match &nblk {
                    Block::Fluid { kind: FluidKind::Water, .. } | Block::BubbleColumn { .. } => {
                        self.remove_block_sync(np);
                        changed.push(np);
                        did_absorb = true;
                    }
                    Block::Custom { id, .. }
                        if matches!(id.as_str(), "kelp" | "kelp_plant" | "seagrass" | "tall_seagrass") =>
                    {
                        self.remove_block_sync(np);
                        let iid = self.next_entity_id;
                        self.next_entity_id += 1;
                        let drop_name = if id.starts_with("kelp") { "kelp" } else { "seagrass" };
                        self.entities.push(Entity {
                            id: iid,
                            pos: [np.x as f64 + 0.5, np.y as f64 + 0.25, np.z as f64 + 0.5],
                            vel: [0.0, 0.06, 0.0],
                            kind: EntityKind::Item {
                                name: drop_name.into(),
                                count: 1,
                            },
                            age: 0,
                            on_ground: false,
                            alive: true,
                        });
                        changed.push(np);
                        did_absorb = true;
                    }
                    _ => {
                        if self.waterlogged.remove(&np) {
                            changed.push(np);
                            did_absorb = true;
                        } else if nblk.is_waterlogged() {
                            self.note_dirty_before(np);
                            if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&np) {
                                props.insert("waterlogged".into(), "false".into());
                            }
                            self.sync_fast_cell_at(np);
                            changed.push(np);
                            did_absorb = true;
                        }
                    }
                }
                if did_absorb {
                    absorbed += 1;
                    if depth < 6 {
                        queue.push_back((np, depth + 1));
                    }
                }
            }
        }

        if absorbed > 0 {
            self.set_block_sync(pos, Block::custom("wet_sponge", BTreeMap::new()));
            self.has_fluids = true;
            changed.push(pos);
        }
        absorbed
    }

    /// Vanilla `WetSpongeBlock.onPlace` in `Dimension::Nether`: instantaneously dries `wet_sponge -> sponge`!
    fn try_dry_wet_sponge_nether(&mut self, pos: Pos, changed: &mut Vec<Pos>) -> bool {
        if self.environment.dimension == Dimension::Nether
            && matches!(self.blocks.get(&pos), Some(Block::Custom { id, .. }) if id == "wet_sponge")
        {
            self.set_block_sync(pos, Block::custom("sponge", BTreeMap::new()));
            changed.push(pos);
            return true;
        }
        false
    }

    /// Sync `campfire`/`soul_campfire` `signal_fire` property when `hay_block` beneath changes!
    fn sync_campfire_signal_fire(&mut self, pos: Pos, changed: &mut Vec<Pos>) {
        for cand in [pos, pos.offset(Dir::Up)] {
            let is_camp = matches!(
                self.blocks.get(&cand),
                Some(Block::Custom { id, .. }) if matches!(id.as_str(), "campfire" | "soul_campfire")
            );
            if !is_camp {
                continue;
            }
            let below = get_block(&self.blocks, cand.offset(Dir::Down));
            let has_hay = matches!(below, Block::Solid { material: Material::HayBlock })
                || matches!(below, Block::Custom { id, .. } if id == "hay_block");
            let want = if has_hay { "true" } else { "false" };
            let cur_same = matches!(
                self.blocks.get(&cand),
                Some(Block::Custom { props, .. }) if props.get("signal_fire").map(String::as_str) == Some(want)
            );
            if !cur_same {
                self.note_dirty_before(cand);
                if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&cand) {
                    props.insert("signal_fire".into(), want.into());
                }
                self.sync_fast_cell_at(cand);
                changed.push(cand);
            }
        }
    }

    /// Break a `kelp`/`kelp_plant` column starting at `base_pos`: replaces EVERY cell with Water Source (`level = 0`) and drops `1x kelp` per cell!
    fn break_kelp_column_to_water(&mut self, base_pos: Pos, drop_base_item: bool, changed: &mut Vec<Pos>) {
        self.set_block_sync(base_pos, Block::Fluid { kind: FluidKind::Water, level: 0 });
        self.has_fluids = true;
        changed.push(base_pos);
        if drop_base_item {
            let iid = self.next_entity_id;
            self.next_entity_id += 1;
            self.entities.push(Entity {
                id: iid,
                pos: [base_pos.x as f64 + 0.5, base_pos.y as f64 + 0.25, base_pos.z as f64 + 0.5],
                vel: [0.0, 0.06, 0.0],
                kind: EntityKind::Item { name: "kelp".into(), count: 1 },
                age: 0,
                on_ground: false,
                alive: true,
            });
        }
        let mut up = base_pos.offset(Dir::Up);
        for _ in 0..32 {
            if get_block(&self.blocks, up).is_kelp() {
                self.set_block_sync(up, Block::Fluid { kind: FluidKind::Water, level: 0 });
                let uid = self.next_entity_id;
                self.next_entity_id += 1;
                self.entities.push(Entity {
                    id: uid,
                    pos: [up.x as f64 + 0.5, up.y as f64 + 0.25, up.z as f64 + 0.5],
                    vel: [0.0, 0.06, 0.0],
                    kind: EntityKind::Item { name: "kelp".into(), count: 1 },
                    age: 0,
                    on_ground: false,
                    alive: true,
                });
                changed.push(up);
                up = up.offset(Dir::Up);
            } else {
                break;
            }
        }
    }

    /// Pre-1.16 Java 0-tick forced plant growth (`MC-113809`, `rules.zero_tick_crop_growth == true`) vs Java 1.16+/Bedrock break!
    fn handle_zero_tick_plant_soil_shift(&mut self, soil_pos: Pos, changed: &mut Vec<Pos>) {
        let plant_pos = soil_pos.offset(Dir::Up);
        let plant_id = match get_block(&self.blocks, plant_pos) {
            Block::Custom { id, .. } if matches!(id.as_str(), "sugar_cane" | "cactus" | "bamboo") => id.clone(),
            _ => return,
        };
        if self.rules.zero_tick_crop_growth {
            let cap: i32 = if plant_id == "bamboo" { 12 } else { 3 };
            let mut top = plant_pos;
            let mut height = 1i32;
            while height < cap
                && matches!(get_block(&self.blocks, top.offset(Dir::Up)), Block::Custom { id, .. } if id == &plant_id)
            {
                top = top.offset(Dir::Up);
                height += 1;
            }
            if height < cap {
                let next_up = top.offset(Dir::Up);
                if get_block(&self.blocks, next_up).is_air() {
                    self.set_block_sync(next_up, Block::custom(plant_id.clone(), BTreeMap::new()));
                    changed.push(next_up);
                }
            }
        } else {
            // Java 1.16+ & Bedrock: moving supporting soil breaks the plant column!
            let mut cur = plant_pos;
            for _ in 0..16 {
                let b = get_block(&self.blocks, cur).clone();
                if matches!(&b, Block::Custom { id, .. } if id == &plant_id) {
                    self.remove_block_sync(cur);
                    if let Some((ui, uc)) = b.harvest_item_drop() {
                        let uid = self.next_entity_id;
                        self.next_entity_id += 1;
                        self.entities.push(Entity {
                            id: uid,
                            pos: [cur.x as f64 + 0.5, cur.y as f64 + 0.25, cur.z as f64 + 0.5],
                            vel: [0.0, 0.06, 0.0],
                            kind: EntityKind::Item { name: ui.into(), count: uc },
                            age: 0,
                            on_ground: false,
                            alive: true,
                        });
                    }
                    changed.push(cur);
                    cur = cur.offset(Dir::Up);
                } else {
                    break;
                }
            }
        }
    }

    pub fn state_hash(&self) -> u64 {
        let mut h = FastHasher::new();
        self.environment.time_of_day.hash(&mut h);
        self.environment.weather.hash(&mut h);
        self.environment.dimension.hash(&mut h);
        for (p, b) in &self.blocks {
            p.hash(&mut h);
            b.hash(&mut h);
        }
        if !self.waterlogged.is_empty() {
            for p in &self.waterlogged {
                p.hash(&mut h);
            }
        }
        for (p, inv) in &self.inventories {
            p.hash(&mut h);
            inv.hash(&mut h);
        }
        for e in &self.entities {
            e.kind_name().hash(&mut h);
            e.block_pos().hash(&mut h);
        }
        let mut ticks: Vec<(u64, i8, Pos, TickKind)> = self
            .tick_queue
            .iter()
            .map(|t| (t.trigger_gt.saturating_sub(self.gt), t.priority, t.pos, t.kind))
            .collect();
        let mut wm = self.tick_wheel_mask;
        while wm != 0 {
            let s = wm.trailing_zeros() as usize;
            wm &= wm - 1;
            for t in &self.tick_wheel[s] {
                ticks.push((t.trigger_gt.saturating_sub(self.gt), t.priority, t.pos, t.kind));
            }
        }
        ticks.sort_by_key(|t| (t.0, t.1, t.2));
        ticks.hash(&mut h);
        let events: Vec<BlockEvent> = self.block_events.iter().copied().collect();
        events.hash(&mut h);
        let mut burned: Vec<Pos> = self.burned_out_torches.iter().copied().collect();
        burned.sort();
        burned.hash(&mut h);
        h.finish()
    }

    pub fn is_quiescent(&self) -> bool {
        if self.subtick_stage != SubTickStage::Idle || !self.pending_subtick_tiles.is_empty() {
            return false;
        }
        if self.tick_wheel_mask != 0
            || !self.tick_queue.is_empty()
            || !self.block_events.is_empty()
            || !self.pending_vibrations.is_empty()
            || !self.retracting_pistons.is_empty()
        {
            return false;
        }
        if self.has_moving_pistons
            || !self.sensor_hold_until.is_empty()
            || !self.cached_spawners.is_empty()
            || !self.jukebox_state.is_empty()
            || !self.bell_states.is_empty()
        {
            return false;
        }
        // Moving physics entities (falling sand, primed TNT, flying projectiles, rolling minecarts, burning mobs) keep simulation active!
        if self.entities.iter().any(|e| {
            e.alive
                && match e.kind {
                    EntityKind::PrimedTnt { .. } | EntityKind::FallingBlock { .. } => true,
                    EntityKind::Arrow { stuck } | EntityKind::Projectile { stuck, .. } => !stuck,
                    EntityKind::Minecart { fuse: Some(_), .. } => true,
                    EntityKind::Mob { on_fire, .. } if on_fire > 0 => true,
                    EntityKind::Mob { .. }
                        if self
                            .entity_meta
                            .get(&e.id)
                            .map(|m| {
                                m.wither_ticks > 0
                                    || m.freeze_ticks > 0
                                    || m.barter_timer > 0
                                    || m.camel_dash_cooldown > 0
                                    || m.drink_timer > 0
                                    || m.door_break_ticks > 0
                            })
                            .unwrap_or(false) =>
                    {
                        true
                    }
                    _ => (e.vel[0].abs() + e.vel[1].abs() + e.vel[2].abs()) > 1e-3,
                }
        }) {
            return false;
        }
        true
    }

    fn schedule_tick(&mut self, pos: Pos, kind: TickKind, delay_gt: u64, priority: i8) {
        self.schedule_tick_caused(pos, kind, delay_gt, priority, None);
    }

    #[inline(always)]
    fn clear_pending_tick(&mut self, pos: Pos, kind: TickKind) {
        if self.fast_grid_valid {
            if let Some(bits) = self.pending_tick_bits.get_mut(pos) {
                *bits &= !tick_kind_bit(kind);
                return;
            }
        }
        self.pending_ticks.remove(&(pos, kind));
    }

    fn schedule_tick_caused(
        &mut self,
        pos: Pos,
        kind: TickKind,
        delay_gt: u64,
        priority: i8,
        cause: Option<Pos>,
    ) {
        if self.fast_grid_valid {
            if self.pending_tick_bits.is_empty() {
                let fb = self.fast_grid.bounds();
                self.pending_tick_bits = DenseGrid3D::new(fb.min, fb.max, 0u32);
            }
            if let Some(bits) = self.pending_tick_bits.get_mut(pos) {
                let bit = tick_kind_bit(kind);
                if (*bits & bit) != 0 {
                    return;
                }
                *bits |= bit;
            } else if !self.pending_ticks.insert((pos, kind)) {
                return;
            }
        } else if !self.pending_ticks.insert((pos, kind)) {
            return;
        }
        if self.record_trace {
            if let Some(c) = cause {
                self.pending_tick_causes.insert((pos, kind), c);
            }
        }
        let seq = self.next_seq;
        self.next_seq = self.next_seq.wrapping_add(1);
        let trigger_gt = self.gt + delay_gt;
        let st = ScheduledTick {
            trigger_gt,
            priority,
            seq,
            pos,
            kind,
        };
        if delay_gt < 32 {
            let slot = (trigger_gt & 31) as usize;
            self.tick_wheel[slot].push(st);
            self.tick_wheel_mask |= 1u32 << slot;
            if trigger_gt > self.tick_wheel_max_due[slot] {
                self.tick_wheel_max_due[slot] = trigger_gt;
            }
        } else {
            self.tick_queue.push(st);
        }
    }

    fn queue_block_event_caused(&mut self, ev: BlockEvent, cause: Option<Pos>) {
        let dup = if let Some(ref mut set) = self.pending_block_events_overflow {
            !set.insert(ev)
        } else if self.block_events.len() <= 16 {
            self.block_events.iter().any(|&x| x == ev)
        } else {
            let mut set = fast_set();
            for &existing in &self.block_events {
                set.insert(existing);
            }
            let is_dup = !set.insert(ev);
            self.pending_block_events_overflow = Some(set);
            is_dup
        };
        if !dup {
            if self.record_trace {
                if let Some(c) = cause {
                    self.pending_be_causes.insert(ev, c);
                }
            }
            self.block_events.push_back(ev);
        }
    }

    /// Emit a Sculk vibration at `src` with frequency `freq` (1..15), respecting Wool occlusion,
    /// Calibrated filtering, exact vanilla `floor(dist)` GT vibration travel delay, Amethyst Block
    /// wireless resonance chains, and Sculk Shrieker 4-warning Warden summoning!
    pub fn emit_vibration(&mut self, src: Pos, freq: u8) {
        self.emit_vibration_from(src, freq, None);
    }

    /// [`Self::emit_vibration`] with the entity that caused it, so that a Warden gets angry at that one.
    fn emit_vibration_from(&mut self, src: Pos, freq: u8, source: Option<u32>) {
        if !self.rules.has_sculk {
            return;
        }
        // Vanilla Java 1.19+ Allay rising-edge Note Block binding (16-block Euclidean radius, wool-occluded, 600-GT timer!)
        // Runs BEFORE `!self.has_sculk_sensors` so Allay sorters work without any Sculk Sensor in the build!
        let has_mobs = (self.entity_presence_mask & EPM_MOB) != 0;
        if freq == VIB_NOTE_BLOCK && has_mobs {
            let src_c = src.center();
            for e in &self.entities {
                if !e.alive || !matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Allay, .. }) {
                    continue;
                }
                let d2 = (e.pos[0] - src_c[0]).powi(2)
                    + (e.pos[1] - src_c[1]).powi(2)
                    + (e.pos[2] - src_c[2]).powi(2);
                if d2 <= 256.0 && !is_wool_occluded(&self.blocks, src_c, e.pos) {
                    let meta = self.entity_meta.entry(e.id).or_default();
                    meta.allay_note_pos = Some(src);
                    meta.allay_note_timer = 600;
                }
            }
        }
        // Vanilla Java 1.19+ Warden hearing (16-block radius from the head, wool-occluded). The vibration travels
        // 1 block per tick and is picked up one tick after it was made, like in the 1.21.4 recordings.
        let from_warden = source.map_or(false, |id| {
            self.entities.iter().any(|e| e.id == id && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Warden, .. }))
        });
        if has_mobs && !from_warden {
            let src_c = src.center();
            for e in &self.entities {
                if !e.alive || !matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Warden, .. }) {
                    continue;
                }
                let ear = [e.pos[0], e.pos[1] + WARDEN_EAR_HEIGHT, e.pos[2]];
                let dist = dist2(ear, [src_c[0], src.y as f64, src_c[2]]).sqrt();
                let deaf = self.warden_deaf_until.iter().any(|&(id, t)| id == e.id && self.gt < t);
                if deaf || dist > 16.0 || is_wool_occluded(&self.blocks, src_c, e.pos) {
                    continue;
                }
                let pv = PendingVibration {
                    emitted_gt: self.gt,
                    dist,
                    arrival_gt: self.gt + dist.floor() as u64 + 1,
                    src,
                    target: src,
                    freq,
                    direct_power: 0,
                    calibrated: false,
                    warden: Some((e.id, source)),
                };
                match self.pending_vibrations.iter_mut().find(|x| x.warden.map(|w| w.0) == Some(e.id)) {
                    Some(old) if old.gives_way_to(&pv) => *old = pv,
                    Some(_) => {}
                    None => self.pending_vibrations.push(pv),
                }
            }
        }
        if !self.has_sculk_sensors {
            return;
        }
        // Vanilla `#minecraft:dampenable_vibrations`: wool/carpet beneath source ONLY silences step & projectile landing!
        if is_dampenable_vibration(freq) {
            let src_below = get_block(&self.blocks, src.offset(Dir::Down));
            if src_below.is_wool_or_carpet() {
                return;
            }
        }
        let sensors: Vec<(Pos, bool, Dir, u8, u8)> = self
            .blocks
            .iter()
            .filter_map(|(&p, b)| match b {
                Block::SculkSensor {
                    calibrated,
                    facing,
                    power,
                    cooldown,
                    ..
                } => Some((p, *calibrated, *facing, *power, *cooldown)),
                Block::Custom { id, props, .. }
                    if id == "sculk_sensor" || id == "calibrated_sculk_sensor" =>
                {
                    let calibrated = id == "calibrated_sculk_sensor";
                    let facing = props
                        .get("facing")
                        .and_then(|s| Dir::from_str(s))
                        .unwrap_or(Dir::North);
                    let power = props
                        .get("power")
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(0);
                    let phase = props
                        .get("sculk_sensor_phase")
                        .map(String::as_str)
                        .unwrap_or("inactive");
                    let cooldown = if phase == "cooldown" { 10 } else { 0 };
                    Some((p, calibrated, facing, power, cooldown))
                }
                _ => None,
            })
            .collect();

        let src_c = src.center();

        for (spos, calibrated, facing, power, cooldown) in sensors {
            if spos == src || power > 0 || cooldown > 0 {
                continue;
            }
            let sc = spos.center();
            let dist = ((sc[0] - src_c[0]).powi(2)
                + (sc[1] - src_c[1]).powi(2)
                + (sc[2] - src_c[2]).powi(2))
            .sqrt();
            let radius = if calibrated { 16.0 } else { 8.0 };
            if dist > radius {
                continue;
            }
            if calibrated {
                let filter_sig = diode_rear_signal_v(&self.blocks, spos, facing, self.rules);
                if filter_sig > 0 && filter_sig != freq {
                    continue;
                }
            }
            if is_wool_occluded(&self.blocks, src_c, sc) {
                continue;
            }
            // It is chosen on the next tick and then needs one tick per block.
            let delay_gt = (dist.floor() as u64).max(1);
            let direct_power = (15.0 - (15.0 / radius * dist).floor()).clamp(1.0, 15.0) as u8;
            let pv = PendingVibration {
                emitted_gt: self.gt,
                dist,
                arrival_gt: self.gt + delay_gt,
                src,
                target: spos,
                freq: freq.clamp(1, 15),
                direct_power,
                calibrated,
                warden: None,
            };
            match self.pending_vibrations.iter_mut().find(|x| x.warden.is_none() && x.target == spos) {
                Some(old) if old.gives_way_to(&pv) => *old = pv,
                Some(_) => {}
                None => self.pending_vibrations.push(pv),
            }
        }

        // Sculk Shrieker within 8 blocks of vibration -> requires `can_summon != "false"` & 90-GT shriek cooldown; 4 warnings summon a Warden!
        let shriekers: Vec<Pos> = self
            .blocks
            .iter()
            .filter_map(|(&p, b)| match b {
                Block::Custom { id, props, .. }
                    if id == "sculk_shrieker"
                        && props.get("can_summon").map(String::as_str) != Some("false") =>
                {
                    Some(p)
                }
                _ => None,
            })
            .collect();
        for shpos in shriekers {
            if self
                .shrieker_cooldown
                .get(&shpos)
                .map(|&until| self.gt < until)
                .unwrap_or(false)
            {
                continue;
            }
            let shc = shpos.center();
            let d2 = (shc[0] - src_c[0]).powi(2)
                + (shc[1] - src_c[1]).powi(2)
                + (shc[2] - src_c[2]).powi(2);
            if d2 <= 64.0 && !is_wool_occluded(&self.blocks, src_c, shc) {
                self.shrieker_cooldown.insert(shpos, self.gt + 90);
                self.shrieker_warnings = self.shrieker_warnings.saturating_add(1);
                if self.shrieker_warnings >= 4 {
                    self.shrieker_warnings = 0;
                    let wid = self.next_entity_id;
                    self.next_entity_id += 1;
                    self.entities.push(Entity::new_mob(
                        wid,
                        [shpos.x as f64 + 0.5, shpos.y as f64 + 1.05, shpos.z as f64 + 0.5],
                        [0.0, 0.0, 0.0],
                        MobKind::Warden,
                    ));
                }
                break;
            }
        }
    }

    /// +35 anger (+10 for a projectile). At 80 the Warden picks a target and roars, which adds 20 more.
    fn warden_hears(&mut self, wid: u32, source: Option<u32>, src: Pos, freq: u8) {
        let Some(wpos) = self.entities.iter().find(|e| e.alive && e.id == wid).map(|e| e.pos) else { return };
        self.warden_deaf_until.retain(|&(id, t)| id != wid && t > self.gt);
        self.warden_deaf_until.push((wid, self.gt + 40));
        let meta = self.entity_meta.entry(wid).or_default();
        meta.warden_anger = (meta.warden_anger + if freq == VIB_PROJECTILE_LAND { 10 } else { 35 }).min(WARDEN_MAX_ANGER);
        meta.warden_calm_ticks = 0;
        let had_target = meta.warden_target.is_some();
        self.entity_meta_flags |= EM_HAS_STATUS;
        if self.entity_meta[&wid].warden_anger < 80 {
            return;
        }
        let src_c = src.center();
        let target = self
            .entities
            .iter()
            .filter(|e| {
                e.alive
                    && e.id != wid
                    && matches!(e.kind, EntityKind::Mob { mob_type, .. } if mob_type != MobKind::Warden)
                    && !(matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Creaking, .. })
                        && self.entity_meta.get(&e.id).and_then(|m| m.creaking_heart_pos).is_some())
                    && dist2(e.pos, wpos) <= 400.0
            })
            .min_by(|a, b| {
                // What it heard comes first, then whatever stands nearest to the sound.
                let rank = |e: &Entity| (Some(e.id) != source, dist2(e.pos, src_c));
                let (ra, rb) = (rank(a), rank(b));
                ra.0.cmp(&rb.0).then(ra.1.total_cmp(&rb.1))
            })
            .map(|e| e.id);
        if let (Some(tid), Some(meta)) = (target, self.entity_meta.get_mut(&wid)) {
            meta.warden_target = Some(tid);
            if !had_target {
                meta.warden_anger = (meta.warden_anger + 20).min(WARDEN_MAX_ANGER);
            }
        }
    }

    /// `deliver_vibrations`; on Java the pistons this moves wait for the next tick (recorded on 1.21.4).
    fn vibrations_arrive(&mut self, arrivals: Vec<PendingVibration>) {
        let waiting = self.block_events.len();
        self.deliver_vibrations(arrivals);
        if !self.rules.version.is_bedrock() {
            self.held_block_events.extend(self.block_events.drain(waiting..));
        }
    }

    /// The block events of this tick are done: what sculk sensors asked for comes first in the next.
    fn release_held_block_events(&mut self) {
        for ev in self.held_block_events.drain(..).rev() {
            self.block_events.push_front(ev);
        }
    }

    fn deliver_vibrations(&mut self, arrivals: Vec<PendingVibration>) {
        let mut all_triggered = Vec::new();
        let mut amethyst_reemit: Vec<(Pos, u8)> = Vec::new();

        for pv in arrivals {
            if let Some((wid, source)) = pv.warden {
                self.warden_hears(wid, source, pv.src, pv.freq);
                continue;
            }
            let spos = pv.target;
            let (calibrated, is_custom) = match self.blocks.get(&spos) {
                Some(&Block::SculkSensor { calibrated, power, cooldown, .. }) => {
                    if power > 0 || cooldown > 0 {
                        continue;
                    }
                    (calibrated, false)
                }
                Some(Block::Custom { id, props, .. })
                    if id == "sculk_sensor" || id == "calibrated_sculk_sensor" =>
                {
                    let power = props.get("power").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
                    let phase = props.get("sculk_sensor_phase").map(String::as_str).unwrap_or("inactive");
                    if power > 0 || phase == "cooldown" {
                        continue;
                    }
                    (id == "calibrated_sculk_sensor", true)
                }
                _ => continue,
            };
            self.note_dirty_before(spos);
            if is_custom {
                if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&spos) {
                    props.insert("power".into(), pv.direct_power.to_string());
                    props.insert("frequency".into(), pv.freq.to_string());
                    props.insert("sculk_sensor_phase".into(), "active".into());
                }
            } else if let Some(Block::SculkSensor {
                power: p,
                frequency: f,
                ..
            }) = self.blocks.get_mut(&spos)
            {
                // Exact vanilla Java 1.19–1.21+: direct redstone power is distance-based; comparator output is vibration frequency!
                *p = pv.direct_power;
                *f = pv.freq;
            }
            self.sync_fast_cell_at(spos);
            let active_gt = if calibrated { 10 } else { 30 };
            self.schedule_tick(spos, TickKind::SculkOff, active_gt, 0);
            if self.record_events {
                self.events.push(SimEvent::SculkTriggered {
                    gt: self.gt,
                    pos: spos,
                    freq: pv.freq,
                });
            }
            all_triggered.push(spos);
            // Vanilla 1.20+ Amethyst Block resonance: adjacent Amethyst Block re-emits the SAME vibration frequency!
            for d in Dir::ALL {
                let ap = spos.offset(d);
                if ap == pv.src {
                    continue;
                }
                let is_amethyst = matches!(
                    get_block(&self.blocks, ap),
                    Block::Solid { material: Material::AmethystBlock }
                ) || matches!(get_block(&self.blocks, ap), Block::Custom { id, .. } if id == "amethyst_block");
                if is_amethyst {
                    amethyst_reemit.push((ap, pv.freq));
                }
            }
        }

        if !all_triggered.is_empty() {
            self.propagate_instant(&all_triggered, true);
            // A sensor also updates what surrounds the block it stands on.
            for spos in all_triggered {
                self.propagate_instant_ex(&[spos.offset(Dir::Down)], true, false);
            }
        }
        for (ap, freq) in amethyst_reemit {
            self.emit_vibration(ap, freq);
        }
    }

    /// Turn a Lectern page interactively: updates page analog signal AND emits exact vanilla 2-GT power-15 pulse
    /// (weak power 15 to all 6 neighbors + strong power 15 Down) + `VIB_BLOCK_CHANGE` (freq 11)!
    pub fn turn_lectern_page(&mut self, pos: Pos, new_page_signal: u8) -> bool {
        let mut updated = false;
        self.note_dirty_before(pos);
        match self.blocks.get_mut(&pos) {
            Some(Block::Container {
                kind: ContainerKind::Lectern,
                signal,
                items,
            }) => {
                *signal = new_page_signal.min(15);
                *items = 1; // 2-GT redstone pulse active flag for ContainerKind::Lectern
                updated = true;
            }
            Some(Block::Custom { id, props, .. }) if id == "lectern" => {
                props.insert("has_book".into(), "true".into());
                props.insert("signal".into(), new_page_signal.min(15).to_string());
                props.insert("powered".into(), "true".into());
                updated = true;
            }
            _ => {}
        }
        if updated {
            self.sync_fast_cell_at(pos);
            self.schedule_tick(pos, TickKind::LecternPulseOff, 2, 0);
            self.propagate_instant(&[pos], true);
            self.emit_vibration(pos, VIB_BLOCK_CHANGE);
        }
        updated
    }

    pub fn set_input(&mut self, name: &str, val: u8) -> Result<(), String> {
        let port = self
            .inputs
            .iter()
            .find(|p| p.name == name)
            .cloned()
            .ok_or_else(|| format!("unknown input port '{}'", name))?;
        self.set_input_port(&port, val);
        Ok(())
    }

    pub fn set_input_port(&mut self, port: &Port, val: u8) {
        let pos = port.pos;
        let mut changed = false;
        let mut vib: Option<u8> = None;
        self.note_dirty_before(pos);
        match self.blocks.get_mut(&pos) {
            Some(Block::Lever { powered, .. }) => {
                let want = val > 0;
                if *powered != want {
                    *powered = want;
                    changed = true;
                    vib = Some(if want { VIB_ACTIVATE } else { VIB_DEACTIVATE });
                }
            }
            Some(Block::Button { wood, powered, .. }) => {
                if val > 0 && !*powered {
                    *powered = true;
                    let dur = if *wood { 30 } else { 20 };
                    self.schedule_tick(pos, TickKind::ButtonRelease, dur, 0);
                    changed = true;
                    vib = Some(VIB_ACTIVATE);
                } else if val == 0 && *powered {
                    *powered = false;
                    changed = true;
                }
            }
            Some(Block::Container { kind, signal, items }) => {
                let want = val.min(kind.max_signal());
                if *signal != want {
                    *signal = want;
                    *items = 0;
                    changed = true;
                }
            }
            Some(Block::RedstoneBlock) if val == 0 => {
                self.blocks.remove(&pos);
                self.dust_graph_dirty = true;
                changed = true;
                vib = Some(VIB_BLOCK_DESTROY);
            }
            None if val > 0 && port.kind == PortKind::BlockState => {
                self.blocks.insert(pos, Block::RedstoneBlock);
                self.dust_graph_dirty = true;
                changed = true;
                vib = Some(VIB_BLOCK_PLACE);
            }
            Some(Block::Comparator { output, .. }) => {
                let want = val.min(15);
                if *output != want {
                    *output = want;
                    changed = true;
                }
            }
            _ => {
                if port.kind == PortKind::Analog {
                    let want = val.min(15);
                    self.blocks.insert(
                        pos,
                        Block::Container {
                            kind: ContainerKind::Lectern,
                            signal: want,
                            items: 0,
                        },
                    );
                    if self.has_dust {
                        self.dust_graph_dirty = true;
                    }
                    changed = true;
                } else {
                    self.blocks.insert(
                        pos,
                        Block::Lever {
                            attached: Dir::Down,
                            powered: val > 0,
                        },
                    );
                    if self.has_dust {
                        self.dust_graph_dirty = true;
                    }
                    changed = true;
                }
            }
        }
        if changed {
            self.sync_fast_cell_at(pos);
            trace_sim!(self, 
                0,
                pos,
                "input",
                format!("{} = {}", port.name, val),
                vec![],
            );
            self.propagate_instant(&[pos], true);
            if let Some(f) = vib.filter(|_| !self.silent_inputs) {
                self.emit_vibration(pos, f);
            }
        }
    }

    pub fn trigger_block_update(&mut self, pos: Pos) {
        trace_sim!(self, 0, pos, "update", "manual block update", vec![]);
        self.propagate_instant(&[pos], true);
    }

    pub fn set_block_live(&mut self, pos: Pos, blk: Block) {
        let old = self.blocks.get(&pos).cloned().unwrap_or(Block::Air);
        if old == blk {
            return;
        }
        let is_break = blk.is_air();
        let detail = format!("{} -> {}", old.kind_name(), blk.kind_name());
        if is_break {
            if old.is_kelp() {
                let mut kch = Vec::new();
                self.break_kelp_column_to_water(pos, true, &mut kch);
            } else {
                self.remove_block_sync(pos);
            }
            self.waterlogged.remove(&pos);
            self.inventories.remove(&pos);
            self.furnace_state.remove(&pos);
            self.campfire_state.remove(&pos);
            self.spawner_delay.remove(&pos);
            self.jukebox_state.remove(&pos);
            self.crafter_powered.remove(&pos);
            self.light_cache_dirty = true;
        } else {
            if !blk.is_waterloggable_in(self.rules) {
                self.waterlogged.remove(&pos);
            }
            let placed_frosted = matches!(&blk, Block::Custom { id, .. } if id == "frosted_ice");
            self.note_block_inserted(&blk);
            self.set_block_sync(pos, blk);
            if placed_frosted {
                let dly = 20 + (splitmix64(&mut self.world_rng_state) % 21);
                self.schedule_tick(pos, TickKind::FrostedIceMelt, dly, 0);
            }
        }
        self.schedule_coral_dry_around(pos);
        self.schedule_hatch(pos);
        self.dust_graph_dirty = true;
        trace_sim!(self, 0, pos, "edit", detail, vec![]);
        let mut changed = vec![pos];
        if !is_break {
            self.try_dry_wet_sponge_nether(pos, &mut changed);
            self.try_absorb_sponge(pos, &mut changed);
        }
        self.sync_campfire_signal_fire(pos, &mut changed);
        if self.has_nether_portal
            && (matches!(&old, Block::Obsidian)
                || matches!(&old, Block::Custom { id, .. } if id == "obsidian" || id == "nether_portal"))
        {
            self.cascade_break_nether_portal(pos, &mut changed);
        }
        if is_break {
            if let Block::Custom { ref id, .. } = old {
                if id == "melon" || id == "pumpkin" {
                    self.detach_adjacent_fruit_stems(pos, Some(id.as_str()), &mut changed);
                }
            }
        }
        let touched_tripwire = is_tripwire_string(&old)
            || matches!(&old, Block::Custom { id, .. } if id == "tripwire_hook")
            || self.blocks.get(&pos).map(|b| is_tripwire_string(b) || matches!(b, Block::Custom { id, .. } if id == "tripwire_hook")).unwrap_or(false);
        if touched_tripwire {
            self.sync_tripwire_hooks_for_ex(pos, &mut changed, true, is_break && is_tripwire_string(&old));
        }
        if is_break {
            // Removing a strong emitter updates its formerly strongly powered block (while removing a RedstoneBlock stays BUD-safe!).
            match old {
                Block::Repeater { facing, .. } | Block::Comparator { facing, .. } => {
                    changed.push(pos.offset(facing));
                }
                Block::Observer { facing, .. } => {
                    changed.push(pos.offset(facing.opposite()));
                }
                Block::Torch { .. } => {
                    changed.push(pos.offset(Dir::Up));
                }
                Block::Lever { attached, .. } | Block::Button { attached, .. } => {
                    changed.push(pos.offset(attached));
                }
                Block::PressurePlate { .. }
                | Block::Rail {
                    kind: RailKind::Detector,
                    ..
                } => {
                    changed.push(pos.offset(Dir::Down));
                }
                Block::Dust { .. } => {
                    for d in Dir::ALL {
                        changed.push(pos.offset(d));
                    }
                }
                _ => {}
            }
        }
        // What hung on or stood on this block falls off. Blocks that were placed in the air stay where they are.
        let fallen: Vec<Pos> = Dir::ALL
            .iter()
            .map(|&d| (d, pos.offset(d)))
            .filter(|&(d, p)| {
                get_block(&self.blocks, p).support_dir_in(self.rules) == Some(d.opposite())
                    && lost_support(&self.blocks, p, self.rules)
            })
            .map(|(_, p)| p)
            .collect();
        self.drop_unsupported(fallen, &mut changed);
        if self.has_daylight_detectors {
            changed.extend(self.sync_daylight_detectors());
        }
        self.propagate_instant(&changed, true);
        self.emit_vibration(pos, if is_break { VIB_BLOCK_DESTROY } else { VIB_BLOCK_PLACE });
    }

    /// Insert typed items directly into a container/hopper/dropper/dispenser at `pos` (Storage-Tech API).
    pub fn insert_item_live(&mut self, pos: Pos, item: &str, count: u16, max_stack: u8) -> u16 {
        let Some(blk) = self.blocks.get(&pos).cloned() else {
            return 0;
        };
        let inserted = {
            let inv = self
                .inventories
                .entry(pos)
                .or_insert_with(|| Inventory::for_block(&blk).unwrap_or_else(|| Inventory::new(27)));
            let ms = if max_stack == 0 {
                default_max_stack(item)
            } else {
                max_stack.clamp(1, 64)
            };
            inv.insert_many(item, count, ms)
        };
        if inserted > 0 {
            self.hoppers_need_wake = true;
        self.all_hoppers_sleeping = false;
            self.note_dirty_before(pos);
            if let (Some(bmut), Some(inv)) = (self.blocks.get_mut(&pos), self.inventories.get(&pos)) {
                sync_block_from_inventory(bmut, inv);
            }
            let is_jukebox = matches!(self.blocks.get(&pos), Some(Block::Custom { id, .. }) if id == "jukebox");
            if is_jukebox {
                self.start_jukebox_if_needed(pos, item);
            }
            self.sync_fast_cell_at(pos);
            self.hoppers_need_wake = true;
            self.all_hoppers_sleeping = false;
            self.furnaces_need_wake = true;
            self.furnaces_recipes_dirty = true;
            self.all_furnaces_sleeping = false;
            self.brewing_need_wake = true;
            self.all_brewing_sleeping = false;
            trace_sim!(self, 
                0,
                pos,
                "insert_item",
                format!("+{}x {}", inserted, item),
                vec![],
            );
            self.propagate_instant_ex(&[pos], true, is_jukebox);
        }
        inserted
    }

    /// Spawn a live 3D dropped item entity (for Blue Ice item streams & Storage-Tech sorters!).
    pub fn spawn_item_entity(&mut self, pos: [f64; 3], vel: [f64; 3], item: &str, count: u16) -> u32 {
        let id = self.next_entity_id;
        self.next_entity_id += 1;
        self.entities.push(Entity {
            id,
            pos,
            vel,
            kind: EntityKind::Item {
                name: crate::storage::normalize_item_name(item),
                count,
            },
            age: 0,
            on_ground: false,
            alive: true,
        });
        self.entity_presence_mask |= EPM_ITEM;
        let bp = Pos::new(pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32);
        trace_sim!(self, 0, bp, "spawn_item", format!("{}x {}", count, item), vec![]);
        id
    }

    /// Spawn any live 3D Minecraft entity (Mobs, Minecart variants, Boats, ArmorStands, Projectiles, TNT, Items).
    pub fn spawn_entity_live(&mut self, mut entity: Entity) -> u32 {
        let id = self.next_entity_id;
        self.next_entity_id += 1;
        entity.id = id;
        entity.alive = true;
        let bp = entity.block_pos();
        let desc = match &entity.kind {
            EntityKind::Mob { mob_type, .. } => mob_type.as_str().to_string(),
            EntityKind::Item { name, count } => format!("{}x {}", count, name),
            _ => entity.kind_name().to_string(),
        };
        let ent_epm = match entity.kind {
            EntityKind::Item { .. } => EPM_ITEM,
            EntityKind::Mob { .. } => EPM_MOB,
            EntityKind::ItemFrame { .. } => EPM_ITEM_FRAME,
            EntityKind::Minecart {
                variant,
                ref inventory,
                ..
            } => {
                if matches!(variant, MinecartKind::Chest | MinecartKind::Hopper) && inventory.is_some() {
                    EPM_MINECART | EPM_CONTAINER_ENT
                } else {
                    EPM_MINECART
                }
            }
            EntityKind::Boat { inventory: Some(_), .. } => EPM_CONTAINER_ENT,
            EntityKind::Projectile { kind: ProjectileKind::EnderPearl, .. } => EPM_ENDER_PEARL,
            EntityKind::EndCrystal { .. } => EPM_END_CRYSTAL,
            _ => 0,
        };
        self.entity_presence_mask |= ent_epm;
        self.entities.push(entity);
        trace_sim!(self, 0, bp, "spawn_entity", desc, vec![]);
        if self.has_entity_sensors {
            if self.dust_graph_dirty || self.physics_cache_dirty || !self.fast_grid_valid {
                self.rebuild_dust_and_rail_caches();
            }
            let dirty_opt = if self.track_dirty { Some(&mut self.dirty_orig) } else { None };
            let mut dirty_opt = dirty_opt;
            let mut s_ch: Vec<Pos> = Vec::new();
            for &sp in &self.cached_entity_sensors {
                if sensor_is_on(self.blocks.get(&sp)) {
                    continue;
                }
                if set_sensor(&mut self.blocks, &self.entities, Some(&self.entity_meta), sp, self.rules.version, &mut dirty_opt)
                    .is_some_and(|s| s.changed)
                {
                    s_ch.push(sp);
                }
            }
            for &p in &s_ch {
                self.sync_fast_cell_at(p);
            }
            if !s_ch.is_empty() {
                self.propagate_instant(&s_ch, true);
            }
        }
        id
    }

    #[inline]
    fn read_port_val(&self, p: &Port) -> u8 {
        if self.fast_grid_valid {
            if let Some(&c) = self.fast_grid.get(p.pos) {
                match p.kind {
                    PortKind::BlockState => {
                        if c.tag() != FC_FALLBACK {
                            return if c.tag() == FC_AIR { 0 } else { 1 };
                        }
                    }
                    PortKind::Digital => match c.tag() {
                        FC_LAMP | FC_BULB | FC_REPEATER | FC_TORCH | FC_OBSERVER | FC_LEVER
                        | FC_BUTTON | FC_TRIPWIRE | FC_NOTEBLOCK | FC_RAIL => {
                            return if c.b0() { 1 } else { 0 };
                        }
                        FC_DUST | FC_COMPARATOR | FC_PLATE | FC_SCULK | FC_DAYLIGHT => {
                            return if c.sig() > 0 { 1 } else { 0 };
                        }
                        FC_RBLOCK => return 1,
                        _ => {}
                    },
                    PortKind::Analog => match c.tag() {
                        FC_DUST | FC_COMPARATOR | FC_PLATE | FC_SCULK | FC_DAYLIGHT => {
                            return c.sig();
                        }
                        FC_LAMP | FC_BULB | FC_REPEATER | FC_TORCH | FC_OBSERVER | FC_LEVER
                        | FC_BUTTON | FC_TRIPWIRE | FC_NOTEBLOCK | FC_RAIL => {
                            return if c.b0() { 15 } else { 0 };
                        }
                        FC_RBLOCK => return 15,
                        _ => {}
                    },
                }
            }
        }
        if let Some(blk) = self.blocks.get(&p.pos) {
            if matches!(blk, Block::Custom { .. }) {
                if let Some(sig) = blk.analog_output_with_inv(self.inventories.get(&p.pos)) {
                    return match p.kind {
                        PortKind::Analog => sig,
                        PortKind::Digital | PortKind::BlockState => if sig > 0 { 1 } else { 0 },
                    };
                }
            }
        }
        read_port_value_v(&self.blocks, p, self.rules)
    }

    pub fn read_outputs(&self) -> BTreeMap<String, u8> {
        let mut map = BTreeMap::new();
        for p in &self.outputs {
            map.insert(p.name.clone(), self.read_port_val(p));
        }
        map
    }

    #[inline]
    pub fn set_input_idx(&mut self, idx: usize, val: u8) {
        if let Some(p) = self.inputs.get(idx) {
            let pos = p.pos;
            let kind = p.kind;
            if self.record_trace {
                let port = p.clone();
                self.set_input_port(&port, val);
            } else {
                self.set_input_at_fast(pos, kind, val);
            }
        }
    }

    fn set_input_at_fast(&mut self, pos: Pos, kind: PortKind, val: u8) {
        if self.defer_block_sync && self.fast_grid_valid && !self.track_dirty {
            if let Some(&c) = self.fast_grid.get(pos) {
                if c.tag() == FC_LEVER {
                    let want = val > 0;
                    if c.b0() != want {
                        self.write_fast_cell_deferred(pos, c.with_b0(want));
                        self.propagate_instant(&[pos], true);
                        if self.has_sculk_sensors && self.rules.has_sculk && !self.silent_inputs {
                            self.emit_vibration(pos, if want { VIB_ACTIVATE } else { VIB_DEACTIVATE });
                        }
                    }
                    return;
                }
            }
        }
        let mut changed = false;
        let mut vib: Option<u8> = None;
        self.note_dirty_before(pos);
        match self.blocks.get_mut(&pos) {
            Some(Block::Lever { powered, .. }) => {
                let want = val > 0;
                if *powered != want {
                    *powered = want;
                    changed = true;
                    vib = Some(if want { VIB_ACTIVATE } else { VIB_DEACTIVATE });
                }
            }
            Some(Block::Button { wood, powered, .. }) => {
                if val > 0 && !*powered {
                    *powered = true;
                    let dur = if *wood { 30 } else { 20 };
                    self.schedule_tick(pos, TickKind::ButtonRelease, dur, 0);
                    changed = true;
                    vib = Some(VIB_ACTIVATE);
                } else if val == 0 && *powered {
                    *powered = false;
                    changed = true;
                }
            }
            Some(Block::Container { kind: ckind, signal, items }) => {
                let want = val.min(ckind.max_signal());
                if *signal != want {
                    *signal = want;
                    *items = 0;
                    changed = true;
                }
            }
            Some(Block::RedstoneBlock) if val == 0 => {
                self.blocks.remove(&pos);
                self.dust_graph_dirty = true;
                changed = true;
                vib = Some(VIB_BLOCK_DESTROY);
            }
            None if val > 0 && kind == PortKind::BlockState => {
                self.blocks.insert(pos, Block::RedstoneBlock);
                self.dust_graph_dirty = true;
                changed = true;
                vib = Some(VIB_BLOCK_PLACE);
            }
            Some(Block::Comparator { output, .. }) => {
                let want = val.min(15);
                if *output != want {
                    *output = want;
                    changed = true;
                }
            }
            _ => {
                if kind == PortKind::Analog {
                    let want = val.min(15);
                    self.blocks.insert(
                        pos,
                        Block::Container {
                            kind: ContainerKind::Lectern,
                            signal: want,
                            items: 0,
                        },
                    );
                } else {
                    self.blocks.insert(
                        pos,
                        Block::Lever {
                            attached: Dir::Down,
                            powered: val > 0,
                        },
                    );
                }
                if self.has_dust {
                    self.dust_graph_dirty = true;
                }
                changed = true;
            }
        }
        if changed {
            self.sync_fast_cell_at(pos);
            self.propagate_instant(&[pos], true);
            if let Some(f) = vib {
                self.emit_vibration(pos, f);
            }
        }
    }

    #[inline]
    pub fn read_output_idx(&self, idx: usize) -> u8 {
        self.outputs
            .get(idx)
            .map(|p| self.read_port_val(p))
            .unwrap_or(0)
    }

    pub fn read_output(&self, name: &str) -> Option<u8> {
        self.outputs
            .iter()
            .find(|p| p.name == name)
            .map(|p| self.read_port_val(p))
    }

    /// Advance simulation by 1 Game Tick (50 ms):
    /// 1. Scheduled Tile Ticks (priority -3..-1..0, monotonic seq order)
    /// 2. Block Events (Pistons — exact FIFO order in Java, randomized in Bedrock when `seed != 0`)
    /// 3. Block Entities (MovingPiston B36 + Hoppers + Furnaces)
    /// 4. World Physics (Gravity/FallingBlocks, Fluids/Cobble/BubbleColumns, 3D Entities/TNT/Explosions/Minecarts, Entity Sensors)
    #[inline]
    pub fn step_tick(&mut self) {
        if self.subtick_stage != SubTickStage::Idle {
            while self.subtick_stage != SubTickStage::Idle {
                self.step_subtick();
            }
            return;
        }
        self.gt += 1;
        self.current_subtick = 0;
        let slot = (self.gt & 31) as usize;
        if (self.tick_wheel_mask & (1u32 << slot)) == 0
            && (self.tick_queue.len() | self.block_events.len() | self.pending_vibrations.len()) == 0
            && !self.has_phase34_work()
        {
            return;
        }
        self.step_tick_active();
    }

    #[inline]
    fn step_tick_active(&mut self) {
        let ent_len_before = self.entities.len();
        // === PHASE 0.5: ARRIVING SCULK VIBRATIONS (exact floor(dist) GT travel delay) ===
        if !self.pending_vibrations.is_empty() {
            let mut due_vibs = Vec::new();
            let cur_gt = self.gt;
            self.pending_vibrations.retain(|pv| {
                if pv.arrival_gt <= cur_gt {
                    due_vibs.push(*pv);
                    false
                } else {
                    true
                }
            });
            if !due_vibs.is_empty() {
                self.vibrations_arrive(due_vibs);
            }
        }

        // === PHASE 1: SCHEDULED TILE TICKS (O(1) odd-tick bypass + 32-slot bitmask timing wheel swap + monotonic skip-sort!) ===
        let slot = (self.gt & 31) as usize;
        let wheel_due = (self.tick_wheel_mask & (1u32 << slot)) != 0;
        let heap_due = self.tick_queue.peek().map_or(false, |t| t.trigger_gt <= self.gt);
        if wheel_due || heap_due {
            let mut due_now = std::mem::take(&mut self.due_buf);
            due_now.clear();
            if wheel_due {
                let wslot = &mut self.tick_wheel[slot];
                let all_due = self.tick_wheel_max_due[slot] <= self.gt;
                if all_due {
                    std::mem::swap(&mut due_now, wslot);
                    self.tick_wheel_mask &= !(1u32 << slot);
                    self.tick_wheel_max_due[slot] = 0;
                } else {
                    let mut i = 0;
                    let mut rem_max = 0u64;
                    while i < wslot.len() {
                        if wslot[i].trigger_gt <= self.gt {
                            due_now.push(wslot.swap_remove(i));
                        } else {
                            if wslot[i].trigger_gt > rem_max {
                                rem_max = wslot[i].trigger_gt;
                            }
                            i += 1;
                        }
                    }
                    self.tick_wheel_max_due[slot] = rem_max;
                    if wslot.is_empty() {
                        self.tick_wheel_mask &= !(1u32 << slot);
                    }
                }
            }
            if heap_due {
                while let Some(top) = self.tick_queue.peek() {
                    if top.trigger_gt <= self.gt {
                        due_now.push(self.tick_queue.pop().unwrap());
                    } else {
                        break;
                    }
                }
            }
            if due_now.len() > 1 {
                let already_sorted = due_now.windows(2).all(|w| {
                    (w[0].trigger_gt, w[0].priority, w[0].seq) <= (w[1].trigger_gt, w[1].priority, w[1].seq)
                });
                if !already_sorted {
                    due_now.sort_unstable_by(|a, b| {
                        a.trigger_gt
                            .cmp(&b.trigger_gt)
                            .then_with(|| a.priority.cmp(&b.priority))
                            .then_with(|| a.seq.cmp(&b.seq))
                    });
                }
            }
            let mut i = 0usize;
            while i < due_now.len() {
                let tick = due_now[i];
                // Batch consecutive `LeafDistance` ticks (using L1 `FC_LEAVES`/`FC_LOG` + in-place mutation + 1 single `propagate_instant`!)
                if tick.kind == TickKind::LeafDistance && !self.record_trace {
                    let mut leaf_ch = std::mem::take(&mut self.leaf_ch_buf);
                    leaf_ch.clear();
                    while i < due_now.len() && due_now[i].kind == TickKind::LeafDistance {
                        let lpos = due_now[i].pos;
                        self.clear_pending_tick(lpos, TickKind::LeafDistance);
                        if self.step_leaf_distance_fast(lpos) {
                            leaf_ch.push(lpos);
                        }
                        i += 1;
                    }
                    if !leaf_ch.is_empty() {
                        if self.fast_grid_valid {
                            let check_obs = self.has_observers && self.rules.has_observers;
                            for &lp in &leaf_ch {
                                for d in Dir::UPDATE_ORDER {
                                    let np = lp.offset(d);
                                    let nc = self.fast_grid.get(np).copied().unwrap_or(FastCell::AIR);
                                    let tag = nc.tag();
                                    if tag == FC_LEAVES {
                                        self.schedule_tick(np, TickKind::LeafDistance, 1, 0);
                                    } else if check_obs && tag == FC_OBSERVER && !nc.b0() && np.offset(nc.dir()) == lp {
                                        self.schedule_tick(np, TickKind::ObserverOn, 2, 0);
                                    }
                                }
                            }
                        } else {
                            self.propagate_instant(&leaf_ch, true);
                        }
                    }
                    leaf_ch.clear();
                    self.leaf_ch_buf = leaf_ch;
                    continue;
                }
                if tick.kind == TickKind::Repeater && !self.record_trace {
                    self.clear_pending_tick(tick.pos, TickKind::Repeater);
                    self.execute_repeater_tick_fast(tick.pos);
                    i += 1;
                    continue;
                }
                if matches!(tick.kind, TickKind::ObserverOn | TickKind::ObserverOff)
                    && !self.record_trace
                    && !self.record_events
                    && self.fast_grid_valid
                {
                    let turn_on = tick.kind == TickKind::ObserverOn;
                    self.clear_pending_tick(tick.pos, tick.kind);
                    self.execute_observer_tick_fast(tick.pos, turn_on);
                    i += 1;
                    continue;
                }
                self.clear_pending_tick(tick.pos, tick.kind);
                let cause = if self.record_trace {
                    self.pending_tick_causes.remove(&(tick.pos, tick.kind))
                } else {
                    None
                };
                self.execute_tile_tick(tick, cause);
                i += 1;
            }
            due_now.clear();
            self.due_buf = due_now;
        }

        // === PHASE 2: BLOCK EVENTS (PISTONS) ===
        if !self.block_events.is_empty() {
            let mut guard = 0usize;
            while !self.block_events.is_empty() && guard < 256 {
                let ev = if self.rules.bedrock_random_order
                    && self.bedrock_rng_state != 0
                    && self.block_events.len() > 1
                {
                    let idx = crate::detmath::pick(self.next_rand_u64(), self.block_events.len());
                    self.block_events.remove(idx).unwrap()
                } else {
                    self.block_events.pop_front().unwrap()
                };
                if let Some(ref mut set) = self.pending_block_events_overflow {
                    set.remove(&ev);
                    if self.block_events.is_empty() {
                        self.pending_block_events_overflow = None;
                    }
                }
                let cause = if self.record_trace {
                    self.pending_be_causes.remove(&ev)
                } else {
                    None
                };
                self.execute_block_event(ev, cause);
                guard += 1;
            }
        }
        if !self.held_block_events.is_empty() {
            self.release_held_block_events();
        }

        // Sync entity_presence_mask in O(1) if Phase 1/2 spawned items, minecarts, boats, or ender pearls!
        if self.entities.len() != ent_len_before {
            self.entity_presence_mask = compute_entity_presence_mask(&self.entities);
        }

        // === PHASE 3: BLOCK ENTITIES (B36, HOPPERS, FURNACES, BREWING STANDS) ===
        if self.has_phase3_work() {
            self.tick_block_entities();
        }

        // === PHASE 4: 3D PHYSICS, FLUIDS, ENTITIES, SENSORS, BEACONS/CONDUITS, SCULK SPREAD & TRIAL SPAWNERS ===
        if self.has_phase4_static() || self.has_phase4_dynamic() {
            self.tick_world_physics();
        }
    }

    /// Execute ONE single micro sub-tick inside the current Game Tick (1 Scheduled TileTick, OR 1 Piston BlockEvent,
    /// OR Phase 3 Block Entities, OR Phase 4 World Physics), capturing full live `SubTickEvent` trace so users can
    /// inspect 0-tick generators, rail update-order waves, and in-flight B36 states live in 3D!
    pub fn step_subtick(&mut self) -> SubTickStepOutcome {
        self.record_trace = true;
        if self.subtick_stage == SubTickStage::Idle {
            self.gt += 1;
            self.current_subtick = 0;
            self.subtick_be_guard = 0;
            // Prune trace older than 32 GT during live sub-tick sessions to keep memory tight
            if self.trace.len() > 2048 {
                let keep_gt = self.gt.saturating_sub(8);
                self.trace.retain(|e| e.gt >= keep_gt);
            }
            if !self.pending_vibrations.is_empty() {
                let mut due_vibs = Vec::new();
                let cur_gt = self.gt;
                self.pending_vibrations.retain(|pv| {
                    if pv.arrival_gt <= cur_gt {
                        due_vibs.push(*pv);
                        false
                    } else {
                        true
                    }
                });
                if !due_vibs.is_empty() {
                    self.vibrations_arrive(due_vibs);
                }
            }
            self.pending_subtick_tiles.clear();
            let mut sub_due: Vec<ScheduledTick> = Vec::new();
            let slot = (self.gt & 31) as usize;
            if (self.tick_wheel_mask & (1u32 << slot)) != 0 {
                let wslot = &mut self.tick_wheel[slot];
                let mut i = 0;
                let mut rem_max = 0u64;
                while i < wslot.len() {
                    if wslot[i].trigger_gt <= self.gt {
                        sub_due.push(wslot.swap_remove(i));
                    } else {
                        if wslot[i].trigger_gt > rem_max {
                            rem_max = wslot[i].trigger_gt;
                        }
                        i += 1;
                    }
                }
                self.tick_wheel_max_due[slot] = rem_max;
                if wslot.is_empty() {
                    self.tick_wheel_mask &= !(1u32 << slot);
                }
            }
            while let Some(top) = self.tick_queue.peek() {
                if top.trigger_gt <= self.gt {
                    sub_due.push(self.tick_queue.pop().unwrap());
                } else {
                    break;
                }
            }
            if sub_due.len() > 1 {
                sub_due.sort_unstable_by(|a, b| {
                    a.trigger_gt
                        .cmp(&b.trigger_gt)
                        .then_with(|| a.priority.cmp(&b.priority))
                        .then_with(|| a.seq.cmp(&b.seq))
                });
            }
            for t in sub_due {
                self.pending_subtick_tiles.push_back(t);
            }
            self.subtick_stage = if !self.pending_subtick_tiles.is_empty() {
                SubTickStage::TileTicks
            } else if !self.block_events.is_empty() || !self.held_block_events.is_empty() {
                SubTickStage::BlockEvents
            } else if self.has_moving_pistons
                || !self.retracting_pistons.is_empty()
                || self.has_hoppers
                || self.has_furnaces
                || self.has_brewing_stands
            {
                SubTickStage::BlockEntities
            } else {
                SubTickStage::WorldPhysics
            };
        }

        let trace_start = self.trace.len();
        let (phase, phase_name, label, pos, finished_gt, remaining) = match self.subtick_stage {
            SubTickStage::TileTicks => {
                if let Some(tick) = self.pending_subtick_tiles.pop_front() {
                    let tpos = tick.pos;
                    let tlbl = format!("{:?} ({},{},{}) [seq={}]", tick.kind, tpos.x, tpos.y, tpos.z, tick.seq);
                    self.clear_pending_tick(tick.pos, tick.kind);
                    let cause = self.pending_tick_causes.remove(&(tick.pos, tick.kind));
                    self.execute_tile_tick(tick, cause);
                    let rem = self.pending_subtick_tiles.len();
                    if rem == 0 {
                        self.subtick_stage = if !self.block_events.is_empty() {
                            SubTickStage::BlockEvents
                        } else if self.has_moving_pistons
                            || !self.retracting_pistons.is_empty()
                            || !self.jukebox_state.is_empty()
                            || self.has_hoppers
                            || self.has_furnaces
                            || self.has_brewing_stands
                        {
                            SubTickStage::BlockEntities
                        } else {
                            SubTickStage::WorldPhysics
                        };
                    }
                    (1u8, "TileTick", tlbl, Some(tpos), false, rem)
                } else {
                    self.subtick_stage = SubTickStage::BlockEvents;
                    (1u8, "TileTick", "Tile ticks complete".into(), None, false, 0)
                }
            }
            SubTickStage::BlockEvents => {
                if !self.block_events.is_empty() && self.subtick_be_guard < 256 {
                    let ev = if self.rules.bedrock_random_order
                        && self.bedrock_rng_state != 0
                        && self.block_events.len() > 1
                    {
                        let idx = crate::detmath::pick(self.next_rand_u64(), self.block_events.len());
                        self.block_events.remove(idx).unwrap()
                    } else {
                        self.block_events.pop_front().unwrap()
                    };
                    if let Some(ref mut set) = self.pending_block_events_overflow {
                        set.remove(&ev);
                        if self.block_events.is_empty() {
                            self.pending_block_events_overflow = None;
                        }
                    }
                    let cause = self.pending_be_causes.remove(&ev);
                    let (epos, elbl) = match ev {
                        BlockEvent::PistonExtend(p) => (p, format!("PistonExtend ({},{},{})", p.x, p.y, p.z)),
                        BlockEvent::PistonRetract(p) => (p, format!("PistonRetract ({},{},{})", p.x, p.y, p.z)),
                    };
                    self.execute_block_event(ev, cause);
                    self.subtick_be_guard += 1;
                    let rem = self.block_events.len();
                    if rem == 0 || self.subtick_be_guard >= 256 {
                        self.release_held_block_events();
                        self.subtick_stage = if self.has_moving_pistons
                            || !self.retracting_pistons.is_empty()
                            || !self.jukebox_state.is_empty()
                            || self.has_hoppers
                            || self.has_furnaces
                            || self.has_brewing_stands
                        {
                            SubTickStage::BlockEntities
                        } else {
                            SubTickStage::WorldPhysics
                        };
                    }
                    (2u8, "BlockEvent", elbl, Some(epos), false, rem)
                } else {
                    self.release_held_block_events();
                    self.subtick_stage = if self.has_moving_pistons
                        || !self.retracting_pistons.is_empty()
                        || !self.jukebox_state.is_empty()
                        || self.has_hoppers
                        || self.has_furnaces
                        || self.has_brewing_stands
                    {
                        SubTickStage::BlockEntities
                    } else {
                        SubTickStage::WorldPhysics
                    };
                    (2u8, "BlockEvent", "Block events complete".into(), None, false, 0)
                }
            }
            SubTickStage::BlockEntities => {
                self.tick_block_entities();
                let need_phys = self.has_phase4_static() || self.has_phase4_dynamic();
                let finished = !need_phys;
                self.subtick_stage = if need_phys {
                    SubTickStage::WorldPhysics
                } else {
                    SubTickStage::Idle
                };
                (3u8, "BlockEntity", "B36 / Hoppers / Furnaces".into(), None, finished, 0)
            }
            SubTickStage::WorldPhysics | SubTickStage::Idle => {
                self.tick_world_physics();
                self.subtick_stage = SubTickStage::Idle;
                (4u8, "Physics", format!("GT {} complete", self.gt), None, true, 0)
            }
        };

        let new_events = self.trace[trace_start..].to_vec();
        SubTickStepOutcome {
            gt: self.gt,
            phase,
            phase_name,
            label,
            pos,
            finished_gt,
            remaining_in_phase: remaining,
            stage_after: self.subtick_stage,
            new_events,
        }
    }

    pub fn step_ticks(&mut self, mut n: u64) {
        let prev_defer_b36 = self.defer_b36_progress;
        let enable_defer_b36 = n >= 2
            && !self.track_dirty
            && !self.record_trace
            && !self.record_events;
        if enable_defer_b36 {
            self.defer_b36_progress = true;
        }
        while n > 0 {
            if self.subtick_stage == SubTickStage::Idle && self.is_completely_idle() {
                self.gt += n;
                self.current_subtick = 0;
                break;
            }
            if self.environment.trader_spawning {
                let quiet = self.ticks_until_trader_check().min(n);
                if quiet > 0 {
                    self.gt += quiet;
                    self.current_subtick = 0;
                    self.trader_spawner.check_in -= quiet as u16;
                    n -= quiet;
                    continue;
                }
            }
            // Wave 16 Perf P5: Exact multi-tick passive-mob leap (bit-identical `gt`, `age`, `ai_timer`, `world_rng_state`!)
            if n >= 2
                && self.subtick_stage == SubTickStage::Idle
                && !self.record_trace
                && !self.record_events
                && !self.track_dirty
                && self.fast_grid_valid
                && self.tick_wheel_mask == 0
                && self.tick_queue.is_empty()
                && self.block_events.is_empty()
                && self.pending_vibrations.is_empty()
                && !self.has_phase3_work()
                && !self.has_falling
                && !self.has_fluids
                && !self.has_entity_sensors
                && !self.has_beacons
                && !self.has_conduits
                && !self.environment.trader_spawning
                && !self.has_trial_spawners
                && !self.has_pale_garden_blocks
                && !self.has_vaults
                && !self.has_cactus
                && !self.has_nether_portal
                && !self.has_end_portal
                && self.chunk_tickets.is_empty()
                && self.sculk_cursors.is_empty()
                && self.active_effects.is_empty()
                && self.dragon_respawn_timer == 0
                && (self.entity_meta_flags & (EM_HAS_STATUS | EM_HAS_PORTAL_CD | EM_HAS_LIVING)) == 0
                && !self.entities.is_empty()
                && self.entities.len() < 24
                && (!self.has_random_tickables
                    || (!self.rt_cache_dirty
                        && self.cached_cacti.is_empty()
                        && self.cached_spawners.is_empty()
                        && self.cached_random_tickables.len() <= 64
                        && self.environment.random_tick_speed < 4096))
            {
                let mut max_leap = n;
                if self.has_dirt {
                    let rem = 25 - (self.gt % 25);
                    max_leap = max_leap.min(rem.saturating_sub(1));
                }
                if self.has_daylight_detectors {
                    let rem = 20 - (self.gt % 20);
                    max_leap = max_leap.min(rem.saturating_sub(1));
                }
                let mut all_ok = max_leap >= 2;
                if all_ok {
                    for e in &self.entities {
                        if !e.alive {
                            continue;
                        }
                        if e.vel[0].to_bits() != 0 || e.vel[1].to_bits() != 0 || e.vel[2].to_bits() != 0 {
                            all_ok = false;
                            break;
                        }
                        let EntityKind::Mob {
                            mob_type,
                            health,
                            baby,
                            ai_timer,
                            hurt_cooldown,
                            on_fire,
                            ..
                        } = e.kind
                        else {
                            all_ok = false;
                            break;
                        };
                        if ai_timer < 2
                            || health <= 0.0
                            || on_fire != 0
                            || hurt_cooldown != 0
                            || e.pos[1] < self.rules.min_world_y as f64
                            || (baby && mob_type.grows_up())
                            || (self.rules.has_shelf_and_copper_golem && mob_type == MobKind::CopperGolem)
                            || !matches!(
                                mob_type,
                                MobKind::Bee
                                    | MobKind::Frog
                                    | MobKind::Sheep
                                    | MobKind::Cow
                                    | MobKind::Pig
                                    | MobKind::Chicken
                                    | MobKind::Cat
                                    | MobKind::Villager
                                    | MobKind::IronGolem
                                    | MobKind::CopperGolem
                                    | MobKind::Fox
                                    | MobKind::Wolf
                                    | MobKind::Turtle
                                    | MobKind::Creaking
                                    | MobKind::Creeper
                                    | MobKind::Spider
                                    | MobKind::Slime
                                    | MobKind::MagmaCube
                                    | MobKind::Breeze
                                    | MobKind::Pillager
                                    | MobKind::Evoker
                                    | MobKind::Ravager
                                    | MobKind::Endermite
                                    | MobKind::Silverfish
                            )
                        {
                            all_ok = false;
                            break;
                        }
                        let fbp = e.block_pos();
                        let h = mob_type.height();
                        let ey = e.pos[1];
                        let by = (ey - 0.05).floor() as i32;
                        let bbp = Pos::new(fbp.x, by, fbp.z);
                        let mbp = Pos::new(fbp.x, (ey + h * 0.5).floor() as i32, fbp.z);
                        let hbp = Pos::new(fbp.x, (ey + (h - 0.15).max(0.2)).floor() as i32, fbp.z);
                        let (Some(&fc), Some(&mc), Some(&hc), Some(&bc)) = (
                            self.fast_grid.get(fbp),
                            self.fast_grid.get(mbp),
                            self.fast_grid.get(hbp),
                            self.fast_grid.get(bbp),
                        ) else {
                            all_ok = false;
                            break;
                        };
                        if ((fc.0 | mc.0 | hc.0 | bc.0) & FC_ENV_CHECK_MASK) != 0 {
                            all_ok = false;
                            break;
                        }
                        let hovering_ok = matches!(mob_type, MobKind::Bee) && !fc.is_collidable();
                        let grounded_ok = e.on_ground
                            && (ey - (by as f64 + 1.0)).abs() < 1e-4
                            && (bc.is_full_cube() || bc.tag() == FC_HOPPER)
                            && !bc.is_slime();
                        if !hovering_ok && !grounded_ok {
                            all_ok = false;
                            break;
                        }
                        max_leap = max_leap.min(ai_timer as u64);
                    }
                }
                if all_ok && max_leap >= 2 {
                    let mut actual_leap = max_leap;
                    if self.has_random_tickables && self.environment.random_tick_speed > 0 {
                        let rts = self.environment.random_tick_speed as u64;
                        let n_rt = self.cached_random_tickables.len();
                        if n_rt > 0 {
                            let mut good = 0u64;
                            while good < max_leap {
                                let saved = self.world_rng_state;
                                let mut hit = false;
                                for _ in 0..n_rt {
                                    if (crate::physics::splitmix64(&mut self.world_rng_state) % 4096) < rts {
                                        hit = true;
                                        break;
                                    }
                                }
                                if hit {
                                    self.world_rng_state = saved;
                                    break;
                                }
                                good += 1;
                            }
                            actual_leap = good;
                        }
                    }
                    if actual_leap >= 2 {
                        self.gt += actual_leap;
                        self.current_subtick = 0;
                        let d_u16 = actual_leap as u16;
                        for e in &mut self.entities {
                            if !e.alive {
                                continue;
                            }
                            e.age = e.age.wrapping_add(actual_leap);
                            if let EntityKind::Mob { ref mut ai_timer, .. } = e.kind {
                                *ai_timer -= d_u16;
                            }
                        }
                        n -= actual_leap;
                        continue;
                    }
                }
            }
            self.step_tick();
            n -= 1;
        }
        self.defer_b36_progress = prev_defer_b36;
        if enable_defer_b36 && !prev_defer_b36 && !self.moving_entries.is_empty() {
            for me in &self.moving_entries {
                if let Some(Block::MovingPiston { progress, .. }) = self.blocks.get_mut(&me.pos) {
                    *progress = me.progress;
                }
            }
        }
    }

    pub fn run_until_settled(&mut self, max_ticks: u64) -> u64 {
        let mut count = 0;
        while count < max_ticks && !self.is_quiescent() {
            self.step_tick();
            count += 1;
        }
        count
    }

    /// High-throughput active-switching benchmark loop matching the exact RPC/JIT toggle pattern:
    /// toggles input 0 (`((t >> 3) & 1)`) every 8 GT for `ticks` ticks.
    /// Uses `FastRepeaterPlan` for pure static Lever/unlocked-Repeater/Dust/Lamp networks (bit-identical to `step_tick()`!)
    /// and `defer_block_sync` + single final `flush_fast_grid_to_blocks()` for all other circuits!
    pub fn bench_active_toggle(&mut self, ticks: u64) -> u64 {
        if ticks == 0 {
            return 0;
        }
        if ticks >= 32 {
            if let Some(mut plan) = FastRepeaterPlan::try_build(self) {
                let checksum = plan.run_active_toggle(self, ticks);
                return checksum;
            }
        }
        let has_in0 = !self.inputs.is_empty();
        let has_out0 = !self.outputs.is_empty();
        let prev_defer = self.defer_block_sync;
        if self.fast_grid_valid
            && !self.track_dirty
            && !self.record_trace
            && !self.record_events
            && !self.has_comparators
            && !self.has_sculk_sensors
            && !self.has_moving_pistons
            && !self.has_hoppers
            && !self.has_furnaces
            && !self.has_brewing_stands
            && self.entities.is_empty()
        {
            self.defer_block_sync = true;
        }
        let mut checksum: u64 = 0;
        for t in 0..ticks {
            if has_in0 && (t & 7) == 0 {
                self.set_input_idx(0, ((t >> 3) & 1) as u8);
            }
            self.step_tick();
            if has_out0 {
                checksum = checksum.wrapping_mul(31).wrapping_add(self.read_output_idx(0) as u64);
            }
        }
        self.defer_block_sync = prev_defer;
        self.flush_fast_grid_to_blocks();
        checksum
    }

    fn tick_world_physics(&mut self) {
        if !self.has_falling
            && !self.has_fluids
            && self.entities.is_empty()
            && !self.has_entity_sensors
            && !self.has_random_tickables
            && !self.has_daylight_detectors
            && self.chunk_tickets.is_empty()
            && self.sculk_cursors.is_empty()
            && self.active_effects.is_empty()
            && !self.has_beacons
            && !self.has_conduits
            && !self.environment.trader_spawning
            && !self.has_trial_spawners
            && !self.has_pale_garden_blocks
            && !self.has_vaults
        {
            return;
        }
        if self.environment.trader_spawning {
            self.tick_trader_spawner();
        }
        let mut changed = std::mem::take(&mut self.phys_changed_buf);
        changed.clear();
        let mut vibs = std::mem::take(&mut self.phys_vibs_buf);
        vibs.clear();

        let mut washed: Vec<Pos> = Vec::new();
        if self.has_falling {
            let dirty_opt = if self.track_dirty { Some(&mut self.dirty_orig) } else { None };
            let (hardened, unsupported) = scan_gravity_and_concrete(&mut self.blocks, &self.waterlogged, dirty_opt);
            changed.extend(hardened);
            // Blocks that floated from the start got no update yet: treat loading as the update, one tick ago.
            for p in unsupported {
                self.schedule_tick(p, TickKind::GravityFall, 1, 0);
            }
        }

        if self.has_fluids {
            if self.has_bubble_bases {
                let dirty_opt = if self.track_dirty { Some(&mut self.dirty_orig) } else { None };
                let bc_ch = update_bubble_columns_dirty(&mut self.blocks, self.rules, dirty_opt);
                changed.extend(bc_ch);
            }

            let dirty_opt = if self.track_dirty { Some(&mut self.dirty_orig) } else { None };
            let (fl_ch, floods) = tick_fluids_rules_wl(
                self.gt,
                &mut self.blocks,
                &mut self.waterlogged,
                self.fluid_bounds,
                &self.environment,
                self.rules,
                dirty_opt,
            );
            // If flowing water reached adjacent dry `sponge`, trigger Mojang 65-block water absorption!
            let mut sponge_neighbors: Vec<Pos> = Vec::new();
            if self.has_sponges {
                for &fp in &fl_ch {
                    if get_block(&self.blocks, fp).is_water() {
                        for d in Dir::ALL {
                            let sp = fp.offset(d);
                            if matches!(self.blocks.get(&sp), Some(Block::Custom { id, .. }) if id == "sponge")
                                && !sponge_neighbors.contains(&sp)
                            {
                                sponge_neighbors.push(sp);
                            }
                        }
                    }
                }
            }
            changed.extend(fl_ch);
            for sp in sponge_neighbors {
                self.try_absorb_sponge(sp, &mut changed);
            }
            for f in floods {
                washed.push(f.pos);
                // Wave 16 Gap 3 & Gap 9: Water washout drops compostable flora/snow items & triggers tripwire break pulse!
                let burnt = matches!(self.blocks.get(&f.pos), Some(Block::Fluid { kind: FluidKind::Lava, .. }));
                let wash_drop: Option<(&'static str, u16)> = match f.destroyed_kind.as_str() {
                    _ if burnt => None,
                    "moss_carpet" => Some(("moss_carpet", 1)),
                    "pale_moss_carpet" => Some(("pale_moss_carpet", 1)),
                    "azalea" => Some(("azalea", 1)),
                    "flowering_azalea" => Some(("flowering_azalea", 1)),
                    "short_grass" | "tall_grass" => Some(("wheat_seeds", 1)),
                    "snow" => Some(("snowball", 1)),
                    "wheat" => Some(("wheat_seeds", 1)),
                    "carrots" => Some(("carrot", 1)),
                    "potatoes" => Some(("potato", 1)),
                    "beetroots" => Some(("beetroot_seeds", 1)),
                    "sugar_cane" => Some(("sugar_cane", 1)),
                    "sweet_berry_bush" => Some(("sweet_berries", 1)),
                    "cocoa" => Some(("cocoa_beans", 3)),
                    _ => None,
                };
                if let Some((item_name, cnt)) = wash_drop {
                    let eid = self.next_entity_id;
                    self.next_entity_id += 1;
                    self.entities.push(Entity {
                        id: eid,
                        pos: [f.pos.x as f64 + 0.5, f.pos.y as f64 + 0.25, f.pos.z as f64 + 0.5],
                        vel: [0.0, 0.08, 0.0],
                        kind: EntityKind::Item {
                            name: item_name.into(),
                            count: cnt,
                        },
                        age: 0,
                        on_ground: false,
                        alive: true,
                    });
                    self.entity_presence_mask |= EPM_ITEM;
                }
                if self.has_tripwire_hooks && matches!(f.destroyed_kind.as_str(), "tripwire" | "string") {
                    self.sync_tripwire_hooks_for_ex(f.pos, &mut changed, true, true);
                }
                if self.record_events {
                    self.events.push(SimEvent::WaterFlood {
                        gt: f.gt,
                        pos: f.pos,
                        destroyed: f.destroyed_kind.clone(),
                    });
                }
                self.water_floods.push(f);
            }
        }

        if self.has_random_tickables {
            if self.rt_cache_dirty {
                self.cached_cacti.clear();
                self.cached_spawners.clear();
                self.cached_random_tickables.clear();
                for (&p, b) in &self.blocks {
                    match b {
                        Block::Solid {
                            material: Material::Ice | Material::GrassBlock,
                        }
                        | Block::Container {
                            kind: ContainerKind::Cauldron | ContainerKind::CopperChest,
                            ..
                        }
                        | Block::CopperBulb { .. } => self.cached_random_tickables.push(p),
                        Block::Leaves { persistent: false, distance, .. } if *distance >= 7 => {
                            self.cached_random_tickables.push(p);
                        }
                        Block::Custom { id, props, .. } => {
                            if id == "cactus" {
                                self.cached_cacti.push(p);
                                self.cached_random_tickables.push(p);
                            } else if id == "spawner" {
                                let mob = props.get("mob").cloned().unwrap_or_else(|| "creeper".into());
                                self.cached_spawners.push((p, mob));
                            } else if matches!(
                                id.as_str(),
                                "sugar_cane" | "wheat" | "carrots" | "potatoes" | "beetroots"
                                    | "melon_stem" | "pumpkin_stem" | "snow" | "bamboo_sapling" | "bamboo"
                                    | "nether_wart" | "cave_vines" | "twisting_vines" | "weeping_vines" | "vine"
                                    | "farmland" | "grass_block" | "ice" | "pointed_dripstone" | "budding_amethyst"
                                    | "nether_portal" | "azalea" | "flowering_azalea" | "kelp" | "chorus_flower"
                                    | "cauldron" | "water_cauldron" | "powder_snow_cauldron"
                                    | "turtle_egg" | "sweet_berry_bush" | "cocoa"
                            ) || (matches!(id.as_str(), "redstone_ore" | "deepslate_redstone_ore")
                                && props.get("lit").map(String::as_str) == Some("true"))
                                || id.ends_with("_sapling")
                                || b.is_decaying_leaf()
                                || (!id.starts_with("waxed_")
                                    && !id.starts_with("oxidized_")
                                    && (id.contains("copper") || id == "lightning_rod" || id.ends_with("_lightning_rod")))
                            {
                                self.cached_random_tickables.push(p);
                            }
                        }
                        _ => {}
                    }
                }
                self.cached_cacti.sort_by_key(|p| p.y);
                self.rt_cache_dirty = false;
            }
            // Wave 17 Gap #1: Authentic per-GT BaseSpawner countdown (16-blk freeze, 9x9x9 same-type 6-mob cap, 4 mid-air attempts)
            if !self.cached_spawners.is_empty() {
                if self.light_cache_dirty {
                    self.light_cache = None;
                    self.light_cache_dirty = false;
                }
                let ent_before_sp = self.entities.len();
                let spawned_sp = step_monster_spawners(
                    &self.blocks,
                    &mut self.entities,
                    &mut self.next_entity_id,
                    &mut self.world_rng_state,
                    &self.environment,
                    self.version,
                    &self.cached_spawners,
                    &mut self.spawner_delay,
                    &mut self.light_cache,
                    &mut vibs,
                );
                if spawned_sp || self.entities.len() != ent_before_sp {
                    self.entity_presence_mask = compute_entity_presence_mask(&self.entities);
                }
            }
            // Wave 16 Perf P3 + Wave 18 P5.2: exact RNG-preserving inline random-tick fast-skip when n_rt == 0 or <= 64 candidates roll 0 hits!
            let rts = self.environment.random_tick_speed;
            let n_rt = self.cached_random_tickables.len();
            let mut skip_rt = false;
            if self.cached_cacti.is_empty() && !self.rt_cache_dirty {
                if n_rt == 0 {
                    skip_rt = true;
                } else if n_rt <= 64 && rts > 0 && rts < 4096 {
                    let saved_rng = self.world_rng_state;
                    let mut any_hit = false;
                    for _ in 0..n_rt {
                        if (crate::physics::splitmix64(&mut self.world_rng_state) % 4096) < (rts as u64) {
                            any_hit = true;
                            break;
                        }
                    }
                    if !any_hit {
                        skip_rt = true;
                    } else {
                        self.world_rng_state = saved_rng;
                    }
                }
            }
            if !skip_rt {
                let dirty_opt = if self.track_dirty { Some(&mut self.dirty_orig) } else { None };
                let (rt_ch, rt_vibs) = tick_random_blocks_dirty(
                    self.gt,
                    &mut self.blocks,
                    &mut self.entities,
                    &mut self.next_entity_id,
                    &mut self.world_rng_state,
                    &self.environment,
                    self.version,
                    &self.cached_cacti,
                    &[],
                    &self.cached_random_tickables,
                    &self.waterlogged,
                    &mut self.light_cache,
                    &mut self.light_cache_dirty,
                    dirty_opt,
                );
                if !rt_ch.is_empty() {
                    self.rt_cache_dirty = true;
                }
                for &cp in &rt_ch {
                    if let Some(b) = self.blocks.get(&cp) {
                        if b.is_fluid() {
                            self.has_fluids = true;
                        }
                    }
                }
                changed.extend(rt_ch);
                vibs.extend(rt_vibs);
            }
        }

        // Tick down active timed chunk tickets (e.g. 300-GT Nether Portal chunk loader!)
        if !self.chunk_tickets.is_empty() {
            for t in &mut self.chunk_tickets {
                t.remaining_gt = t.remaining_gt.saturating_sub(1);
            }
            self.chunk_tickets.retain(|t| t.remaining_gt > 0);
        }

        // Sync any blocks changed by gravity/fluids/random-ticks into `fast_grid` BEFORE `tick_entities` probes it!
        if !changed.is_empty() && self.fast_grid_valid {
            for &cp in &changed {
                self.sync_fast_cell_at(cp);
            }
        }

        let mut inv_changed: Vec<Pos> = Vec::new();
        if !self.entities.is_empty() {
            // Wave 19 Perf P0.1: Inline stuck-Arrow + void-flight Arrow + resting-Item fast-step!
            // Eliminates ~7,000 `tick_entities_full_cached` calls in `carpet_mbe_flying` and ~4,000 in `qc_tree_farm_utf`!
            let handled_inline_arrows = if self.fast_grid_valid
                && (self.entity_meta_flags & (EM_HAS_STATUS | EM_HAS_PASSENGER | EM_HAS_PORTAL_CD | EM_HAS_LIVING)) == 0
                && !self.has_big_dripleaves
                && !self.has_redstone_ore
            {
                let fg_b = self.fast_grid.bounds();
                let fg_min = fg_b.min;
                let fg_max = fg_b.max;
                let all_arrows = self.entities.iter().all(|e| {
                    !e.alive || matches!(e.kind, EntityKind::Arrow { .. })
                });
                if all_arrows {
                    let all_fast = self.entities.iter().all(|e| {
                        if !e.alive {
                            return true;
                        }
                        match e.kind {
                            EntityKind::Arrow { stuck: true } => {
                                let bp = e.block_pos();
                                self.fast_grid.get(bp).is_some_and(|c| c.is_full_cube())
                                    || crate::physics::stuck_projectile_still_supported_fast(
                                        &self.blocks,
                                        Some(&self.fast_grid),
                                        e.pos,
                                    )
                            }
                            EntityKind::Arrow { stuck: false } => {
                                let p0 = e.pos;
                                let nx = p0[0] + e.vel[0];
                                let ny = p0[1] + (e.vel[1] - 0.05);
                                let nz = p0[2] + e.vel[2];
                                let x_lo = p0[0].min(nx).floor() as i32;
                                let x_hi = p0[0].max(nx).floor() as i32;
                                let y_lo = p0[1].min(ny).floor() as i32;
                                let y_hi = p0[1].max(ny).floor() as i32;
                                let z_lo = p0[2].min(nz).floor() as i32;
                                let z_hi = p0[2].max(nz).floor() as i32;
                                if x_hi < fg_min.x || x_lo > fg_max.x || y_hi < fg_min.y || y_lo > fg_max.y || z_hi < fg_min.z || z_lo > fg_max.z {
                                    true
                                } else if (x_hi - x_lo) <= 2 && (y_hi - y_lo) <= 2 && (z_hi - z_lo) <= 2 {
                                    // Wave 20 Perf P1.3: In-bounds air-only Arrow inline flight (zero colliders/fluids/sensors along swept AABB)!
                                    let mut all_air = true;
                                    'air_chk: for ay in y_lo..=y_hi {
                                        for az in z_lo..=z_hi {
                                            for ax in x_lo..=x_hi {
                                                let fc = self.fast_grid.get(Pos::new(ax, ay, az)).copied().unwrap_or(FastCell::AIR);
                                                if fc.tag() != FC_AIR {
                                                    all_air = false;
                                                    break 'air_chk;
                                                }
                                            }
                                        }
                                    }
                                    all_air
                                } else {
                                    false
                                }
                            }
                            _ => false,
                        }
                    });
                    if all_fast {
                        let min_kill_y = (self.rules.min_world_y as f64) - 64.0;
                        let mut any_dead = false;
                        for e in &mut self.entities {
                            if !e.alive {
                                any_dead = true;
                                continue;
                            }
                            e.age = e.age.saturating_add(1);
                            if e.age >= 1200 || e.pos[1] < min_kill_y {
                                e.alive = false;
                                any_dead = true;
                                continue;
                            }
                            if matches!(e.kind, EntityKind::Arrow { stuck: false }) {
                                e.vel[1] -= 0.05;
                                e.pos[0] += e.vel[0];
                                e.pos[1] += e.vel[1];
                                e.pos[2] += e.vel[2];
                                e.vel[0] *= 0.99;
                                e.vel[1] *= 0.99;
                                e.vel[2] *= 0.99;
                            }
                        }
                        if any_dead {
                            self.entities.retain(|e| e.alive);
                            self.entity_presence_mask = compute_entity_presence_mask(&self.entities);
                        }
                        true
                    } else {
                        false
                    }
                } else if !self.has_fluids
                    && !self.has_entity_sensors
                    && !self.has_cactus
                    && !self.has_nether_portal
                    && !self.has_end_portal
                    && !(self.has_dirt && self.has_grass_block)
                    && changed.is_empty()
                    && self.entities.len() <= 16
                    && self.entities.iter().all(|e| {
                        if !e.alive {
                            return true;
                        }
                        if !matches!(e.kind, EntityKind::Item { .. })
                            || !e.on_ground
                            || e.vel[0].abs() > 1e-6
                            || e.vel[1].abs() > 1e-6
                            || e.vel[2].abs() > 1e-6
                        {
                            return false;
                        }
                        let bp = e.block_pos();
                        let below = Pos::new(bp.x, (e.pos[1] - 0.05).floor() as i32, bp.z);
                        // Wave 20 Perf P1.3: Per-item L1 hopper-below guard unlocks resting-item fast-step even in worlds with distant hoppers (`qc_tree_farm_utf`)!
                        if self.has_hoppers {
                            let h0 = self.fast_grid.get(bp).copied().unwrap_or(FastCell::AIR).tag() == FC_HOPPER;
                            let h1 = self.fast_grid.get(bp.offset(Dir::Down)).copied().unwrap_or(FastCell::AIR).tag() == FC_HOPPER;
                            let h2 = self.fast_grid.get(Pos::new(bp.x, bp.y - 2, bp.z)).copied().unwrap_or(FastCell::AIR).tag() == FC_HOPPER;
                            if h0 || h1 || h2 {
                                return false;
                            }
                        }
                        self.fast_grid.get(bp).is_some_and(|c| !c.is_collidable() && !c.is_hazard())
                            && self.fast_grid.get(below).is_some_and(|c| c.is_full_cube() && !c.is_slime() && !c.is_hazard())
                    })
                {
                    // Ensure no pair of alive items can merge (`dist <= 1.5`)
                    let mut can_merge = false;
                    let n_e = self.entities.len();
                    'mp: for a in 0..n_e {
                        if !self.entities[a].alive { continue; }
                        for b in (a + 1)..n_e {
                            if !self.entities[b].alive { continue; }
                            let dx = self.entities[a].pos[0] - self.entities[b].pos[0];
                            let dy = self.entities[a].pos[1] - self.entities[b].pos[1];
                            let dz = self.entities[a].pos[2] - self.entities[b].pos[2];
                            if dx * dx + dy * dy + dz * dz <= 2.25 {
                                can_merge = true;
                                break 'mp;
                            }
                        }
                    }
                    if !can_merge {
                        let min_kill_y = (self.rules.min_world_y as f64) - 64.0;
                        let mut any_dead = false;
                        for e in &mut self.entities {
                            if !e.alive {
                                any_dead = true;
                                continue;
                            }
                            e.age = e.age.saturating_add(1);
                            if e.age >= 6000 || e.pos[1] < min_kill_y {
                                e.alive = false;
                                any_dead = true;
                            }
                        }
                        if any_dead {
                            self.entities.retain(|e| e.alive);
                            self.entity_presence_mask = compute_entity_presence_mask(&self.entities);
                        }
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            } else {
                false
            };
            if !handled_inline_arrows {
            if self.dust_graph_dirty || self.physics_cache_dirty || !self.fast_grid_valid {
                self.rebuild_dust_and_rail_caches();
            }
            let mut portal_triggers: Vec<(Pos, String)> = Vec::new();
            let fast_flags = WorldFastFlags {
                has_fluids: self.has_fluids,
                has_dirt: self.has_dirt,
                has_grass_block: self.has_grass_block,
                has_cactus: self.has_cactus,
                has_nether_portal: self.has_nether_portal,
                has_end_portal: self.has_end_portal,
                has_hoppers: self.has_hoppers,
                has_sculk_catalyst: self.has_sculk_catalysts,
                has_big_dripleaf: self.has_big_dripleaves,
                has_redstone_ore: self.has_redstone_ore,
                has_slippery_blocks: self.has_slippery_blocks,
            };
            let caches = PhysicsCaches {
                flowers: &self.cached_flowers,
                beehives: &self.cached_beehives,
                turtle_eggs: &self.cached_turtle_eggs,
                waterlogged: &self.waterlogged,
                fast_grid: if self.fast_grid_valid { Some(&self.fast_grid) } else { None },
                hoppers_eligible_suck: &self.hoppers_eligible_suck_buf,
            };
            let dirty_opt = if self.track_dirty { Some(&mut self.dirty_orig) } else { None };
            let mut phys_extra = std::mem::take(&mut self.phys_extra_buf);
            phys_extra.clear();
            let (e_ch, exps, e_vibs) = tick_entities_full_cached(
                self.gt,
                &mut self.blocks,
                &mut self.inventories,
                &mut self.entities,
                &mut self.next_entity_id,
                &mut self.items_lost,
                &self.environment,
                self.version,
                &mut self.pearl_teleports,
                &mut self.entity_meta,
                &mut portal_triggers,
                &mut inv_changed,
                fast_flags,
                Some(caches),
                &self.waterlogged,
                dirty_opt,
                &mut self.entity_meta_flags,
                Some(&mut phys_extra),
            );
            if phys_extra.entities_changed {
                self.entity_presence_mask = compute_entity_presence_mask(&self.entities);
            }
            // Process Wave 11 & Wave 15 extra hooks (Big Dripleaf, Sculk Catalyst, Fire, Portal Ignition, Scaffolding)!
            for dl_pos in phys_extra.dripleaf_proj_hit.drain(..) {
                // Vanilla Mojang: projectile hit ALWAYS forces tilt="full" for 100 GT (bypasses redstone lock)!
                self.set_big_dripleaf_tilt(dl_pos, "full", &mut changed);
                self.schedule_tick(dl_pos, TickKind::BigDripleafTilt, 100, 0);
                vibs.push((dl_pos, VIB_BLOCK_CHANGE));
            }
            for dl_pos in phys_extra.dripleaf_stepped.drain(..) {
                let locked = component_power_fast(self.fast_view(), dl_pos, None, &self.dust_graph.pointing_masks) > 0;
                if !locked {
                    let is_none = matches!(
                        self.blocks.get(&dl_pos),
                        Some(Block::Custom { id, props, .. })
                            if id == "big_dripleaf" && props.get("tilt").map(String::as_str).unwrap_or("none") == "none"
                    );
                    if is_none {
                        self.set_big_dripleaf_tilt(dl_pos, "unstable", &mut changed);
                        self.schedule_tick(dl_pos, TickKind::BigDripleafTilt, 10, 0);
                        vibs.push((dl_pos, VIB_BLOCK_CHANGE));
                    }
                }
            }
            for (cat_pos, death_bp, xp) in phys_extra.catalyst_kills.drain(..) {
                self.trigger_sculk_catalyst(cat_pos, death_bp, xp, &mut changed);
            }
            if !phys_extra.redstone_ore_lit.is_empty() {
                self.light_cache_dirty = true;
                self.has_random_tickables = true;
                self.rt_cache_dirty = true;
                for op in phys_extra.redstone_ore_lit.drain(..) {
                    self.sync_fast_cell_at(op);
                }
            }
            for lp in phys_extra.lightning_strikes.drain(..) {
                self.strike_lightning(lp);
            }
            for (bp, is_wood) in phys_extra.wind_pressed_buttons.drain(..) {
                let dur = if is_wood { 30 } else { 20 };
                self.schedule_tick(bp, TickKind::ButtonRelease, dur, 0);
            }
            for pp in phys_extra.portal_ignitions.drain(..) {
                let saved = self.blocks.remove(&pp);
                if self.try_ignite_nether_portal(pp, &mut changed) {
                    // Portal lit!
                } else if let Some(sb) = saved {
                    self.blocks.insert(pp, sb);
                    self.sync_fast_cell_at(pp);
                }
            }
            for fp in phys_extra.fire_ticks.drain(..) {
                if matches!(self.blocks.get(&fp), Some(Block::Custom { id, .. }) if id == "fire") {
                    self.schedule_tick(fp, TickKind::FireTick, 30, 0);
                }
            }
            for sp in phys_extra.scaffolding_ticks.drain(..) {
                self.schedule_tick(sp, TickKind::ScaffoldingTick, 1, 0);
            }
            for (ep, ek) in phys_extra.end_portal_transfers.drain(..) {
                self.end_portal_transfers.push((ep, ek));
            }
            if !phys_extra.campfires_lit.is_empty() {
                self.light_cache_dirty = true;
                for cp in phys_extra.campfires_lit.drain(..) {
                    self.sync_fast_cell_at(cp);
                }
            }
            if !phys_extra.frosted_ice_places.is_empty() {
                self.has_slippery_blocks = true;
                self.light_cache_dirty = true;
                for fp in phys_extra.frosted_ice_places.drain(..) {
                    self.sync_fast_cell_at(fp);
                    let dly = 60 + (splitmix64(&mut self.world_rng_state) % 61);
                    self.schedule_tick(fp, TickKind::FrostedIceMelt, dly, 0);
                }
            }
            if phys_extra.xp_collected > 0 {
                let mut xp = phys_extra.xp_collected;
                if self.player_mending_damage > 0 {
                    let repair = (self.player_mending_damage as u32).min(xp.saturating_mul(2));
                    let xp_used = (repair + 1) / 2;
                    self.player_mending_damage = self.player_mending_damage.saturating_sub(repair as u16);
                    xp = xp.saturating_sub(xp_used);
                }
                self.player_xp_collected = self.player_xp_collected.saturating_add(xp);
            }
            if phys_extra.axolotl_assist_regen > 0 {
                self.player_regeneration_ticks = self
                    .player_regeneration_ticks
                    .saturating_add(phys_extra.axolotl_assist_regen)
                    .min(2400);
            }
            if phys_extra.axolotl_cleared_fatigue {
                self.player_mining_fatigue_ticks = 0;
            }
            self.phys_extra_buf = phys_extra;
            // Schedule automatic release for any Button activated by a Wind Charge AND Target Block auto-reset (20 GT arrow/trident, 8 GT other)!
            for &bp in &e_ch {
                match self.blocks.get(&bp) {
                    Some(Block::Button { wood, powered: true, .. }) => {
                        let dur = if *wood { 30 } else { 20 };
                        self.schedule_tick(bp, TickKind::ButtonRelease, dur, 0);
                    }
                    Some(Block::Target { power }) if *power > 0 => {
                        let tc = bp.center();
                        let arrow_or_trident = self.entities.iter().any(|e| {
                            e.alive
                                && matches!(
                                    e.kind,
                                    EntityKind::Arrow { stuck: true }
                                        | EntityKind::Projectile {
                                            kind: ProjectileKind::Trident,
                                            stuck: true
                                        }
                                )
                                && (e.pos[0] - tc[0]).powi(2)
                                    + (e.pos[1] - tc[1]).powi(2)
                                    + (e.pos[2] - tc[2]).powi(2)
                                    <= 2.25
                        });
                        let dur = if arrow_or_trident { 20 } else { 8 };
                        self.schedule_tick(bp, TickKind::TargetOff, dur, 0);
                    }
                    _ => {}
                }
            }
            // Java 1.14–26.1 Nether Portal 300-GT (15s) 3x3 chunk loader!
            if self.rules.nether_portal_loads_chunks {
                for (pp, _ekind) in portal_triggers {
                    let center = (pp.x.div_euclid(16), pp.z.div_euclid(16));
                    if let Some(existing) = self.chunk_tickets.iter_mut().find(|t| t.center == center) {
                        existing.remaining_gt = existing.remaining_gt.max(300);
                    } else {
                        self.chunk_tickets.push(ChunkTicket {
                            center,
                            radius: 1,
                            remaining_gt: 300,
                        });
                    }
                }
            }
            changed.extend(e_ch);
            vibs.extend(e_vibs);
            for ex in exps {
                for &dp in &ex.destroyed_positions {
                    self.waterlogged.remove(&dp);
                    self.campfire_state.remove(&dp);
                    if self.has_nether_portal {
                        self.cascade_break_nether_portal(dp, &mut changed);
                    }
                    self.detach_adjacent_fruit_stems(dp, None, &mut changed);
                }
                if self.record_events {
                    self.events.push(SimEvent::Explosion {
                        gt: ex.gt,
                        pos: ex.pos,
                        blocks_destroyed: ex.blocks_destroyed,
                        entities_pushed: ex.entities_pushed,
                    });
                }
                self.explosions.push(ex);
            }
            }
        }
        if !self.chunk_tickets.is_empty()
            || !self.loaded_chunks.is_empty()
            || (self.rules.ender_pearl_loads_chunks && (self.entity_presence_mask & EPM_ENDER_PEARL) != 0)
        {
            self.refresh_loaded_chunks();
        }

        if (self.entity_presence_mask & EPM_LIVE_EXTRA) != 0 || (self.entity_meta_flags & EM_HAS_LIVING) != 0 {
            self.tick_living_extras(&mut changed, &mut vibs);
        }
        if !self.bell_states.is_empty() {
            self.tick_bells();
        }
        if self.rules.bedrock_iron_golem_rules && (self.entity_presence_mask & EPM_MOB) != 0 {
            self.tick_bedrock_villages();
        }
        if !self.sculk_cursors.is_empty() {
            self.step_sculk_cursors(&mut changed);
        }
        let check_elder = (self.gt == 1 || self.gt % 1200 == 0)
            && self.entities.iter().any(|e| {
                e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::ElderGuardian, .. })
            });
        if !self.active_effects.is_empty() || self.has_beacons || self.has_conduits || check_elder {
            self.tick_beacons_and_conduits();
        }
        if self.has_trial_spawners && self.rules.has_trial_spawner {
            self.tick_trial_spawners(&mut changed);
        }
        if self.has_vaults && self.rules.has_trial_spawner {
            self.tick_vaults(&mut changed);
        }
        if self.has_pale_garden_blocks && self.rules.has_pale_garden {
            self.tick_pale_garden(&mut changed, &mut inv_changed);
        }
        if (self.entity_presence_mask & EPM_END_CRYSTAL) != 0 || self.dragon_respawn_timer > 0 {
            self.tick_exit_portal_respawn(&mut changed);
        }

        if self.has_entity_sensors {
            if self.dust_graph_dirty || self.physics_cache_dirty || !self.fast_grid_valid {
                self.rebuild_dust_and_rail_caches();
            }
            let mut dirty_opt = if self.track_dirty { Some(&mut self.dirty_orig) } else { None };
            // Whatever steps on a sensor switches it on at once. From then on it looks again only every 10 or 20 ticks,
            // counted from that moment (`TickKind::SensorCheck`).
            let mut pressed: Vec<(Pos, u64, bool)> = Vec::new();
            for &sp in &self.cached_entity_sensors {
                let was_on = sensor_is_on(self.blocks.get(&sp));
                if was_on && self.sensor_hold_until.contains_key(&sp) {
                    continue;
                }
                if let Some(st) = set_sensor(&mut self.blocks, &self.entities, Some(&self.entity_meta), sp, self.rules.version, &mut dirty_opt) {
                    if st.on || st.changed {
                        pressed.push((sp, if st.on { st.recheck_gt } else { 0 }, st.changed));
                    }
                }
            }
            for (sp, recheck, was_changed) in pressed {
                if recheck > 0 {
                    self.sensor_hold_until.insert(sp, self.gt + recheck);
                    self.schedule_tick(sp, TickKind::SensorCheck, recheck, 0);
                }
                if was_changed {
                    changed.push(sp);
                    match self.blocks.get(&sp) {
                        Some(Block::Tripwire { .. }) => {
                            self.sync_tripwire_hooks_for(sp, &mut changed, true);
                        }
                        // Only now does a comparator behind a detector rail look into the cart.
                        Some(Block::Rail { .. }) => inv_changed.push(sp),
                        _ => {}
                    }
                }
            }
        }

        if self.has_daylight_detectors && (!changed.is_empty() || self.gt % 20 == 0) {
            let dl_ch = self.sync_daylight_detectors();
            changed.extend(dl_ch);
        }

        if !changed.is_empty() {
            let mut any_near_dust = false;
            let mut any_be = false;
            let mut any_rail = false;
            let mut any_phys = false;
            let mut any_rt = false;
            for &cp in &changed {
                self.sync_fast_cell_at(cp);
                if self.has_dust && (!self.dust_graph.has_bounds || self.dust_graph.pos_near_dust(cp)) {
                    any_near_dust = true;
                }
                match self.blocks.get(&cp) {
                    None => {
                        any_be = self.has_hoppers || self.has_furnaces || self.has_brewing_stands;
                        any_rail = self.has_powered_rails || !self.cached_t_junction_rails.is_empty();
                        any_phys = !self.cached_flowers.is_empty()
                            || !self.cached_beehives.is_empty()
                            || !self.cached_turtle_eggs.is_empty()
                            || !self.cached_entity_sensors.is_empty();
                        any_rt = self.has_random_tickables;
                    }
                    Some(b) => {
                        if b.is_dirt() {
                            self.has_dirt = true;
                        }
                        if b.is_grass_block() {
                            self.has_grass_block = true;
                        }
                        if matches!(b, Block::Hopper { .. })
                            || furnace_kind_flags(b).is_some()
                            || is_brewing_stand_block(b)
                            || (self.has_hoppers && is_be_or_container_block(b))
                        {
                            any_be = true;
                        }
                        if matches!(b, Block::Rail { .. }) {
                            any_rail = true;
                        }
                        if matches!(b, Block::Rail { .. } | Block::PressurePlate { .. } | Block::Tripwire { .. })
                            || matches!(b, Block::Custom { id, .. } if id == "beehive" || id == "bee_nest" || id == "turtle_egg")
                        {
                            any_phys = true;
                        }
                        if matches!(
                            b,
                            Block::Solid { material: Material::Ice | Material::GrassBlock }
                                | Block::Container { kind: ContainerKind::Cauldron | ContainerKind::CopperChest, .. }
                                | Block::CopperBulb { .. }
                        ) || b.is_decaying_leaf()
                            || matches!(
                            b,
                            Block::Custom { id, .. }
                                if matches!(
                                    id.as_str(),
                                    "cactus" | "sugar_cane" | "wheat" | "carrots" | "potatoes" | "beetroots"
                                        | "melon_stem" | "pumpkin_stem" | "snow" | "bamboo_sapling" | "bamboo"
                                        | "nether_wart" | "cave_vines" | "twisting_vines" | "weeping_vines" | "vine"
                                        | "farmland" | "grass_block" | "ice" | "spawner"
                                        | "pointed_dripstone" | "budding_amethyst" | "nether_portal"
                                        | "azalea" | "flowering_azalea" | "kelp" | "chorus_flower"
                                        | "torchflower_crop" | "pitcher_crop"
                                        | "cauldron" | "water_cauldron" | "powder_snow_cauldron"
                                        | "turtle_egg" | "sweet_berry_bush" | "cocoa"
                                ) || id.ends_with("_sapling")
                                    || (!id.starts_with("waxed_")
                                        && !id.starts_with("oxidized_")
                                        && (id.contains("copper") || id == "lightning_rod" || id.ends_with("_lightning_rod")))
                        ) {
                            self.has_random_tickables = true;
                            any_rt = true;
                        }
                    }
                }
            }
            if any_near_dust {
                self.dust_graph_dirty = true;
            }
            if any_rail {
                self.rail_cache_dirty = true;
            }
            if any_phys {
                self.physics_cache_dirty = true;
            }
            if any_be {
                self.be_cache_dirty = true;
            }
            if self.has_hoppers {
                self.hoppers_need_wake = true;
        self.all_hoppers_sleeping = false;
            }
            self.light_cache_dirty = true;
            if any_rt {
                self.rt_cache_dirty = true;
            }
            self.propagate_instant(&changed, true);
            // What was washed away may have powered a block, and that block something else.
            for p in washed {
                self.propagate_instant_ex(&Dir::ALL.map(|d| p.offset(d)), true, false);
            }
        }
        if !inv_changed.is_empty() {
            self.hoppers_need_wake = true;
            self.all_hoppers_sleeping = false;
            self.furnaces_need_wake = true;
            self.furnaces_recipes_dirty = true;
            self.all_furnaces_sleeping = false;
            self.brewing_need_wake = true;
            self.all_brewing_sleeping = false;
            for &ip in &inv_changed {
                self.sync_fast_cell_at(ip);
            }
            // Inventory-only changes (Hopper item suction, Hopper Minecart container pulls, Copper Golem transfers)
            // update Comparators without triggering Observers!
            self.propagate_instant_ex(&inv_changed, true, false);
        }
        for (vp, freq) in vibs.drain(..) {
            self.emit_vibration(vp, freq);
        }
        changed.clear();
        self.phys_changed_buf = changed;
        self.phys_vibs_buf = vibs;
    }

    /// Wave 17 Perf P5: Dedicated fast path for `TickKind::ObserverOn` / `TickKind::ObserverOff` when
    /// tracing & events are off and `fast_grid_valid == true`.
    /// When no dust/rail/comparator/wallstone/tripwire-hook is active and every affected reactive neighbor
    /// of `pos` and `back` is strictly `FC_PISTON`, bypasses `propagate_instant_internal` entirely with 100% bit-exactness!
    #[inline]
    fn execute_observer_tick_fast(&mut self, pos: Pos, turn_on: bool) {
        let Some(idx) = self.fast_grid.index_of(pos) else {
            return;
        };
        let c = self.fast_grid.get_idx_copy(idx);
        if c.tag() != FC_OBSERVER || c.b0() == turn_on {
            return;
        }
        let obs_facing = c.dir();
        if self.defer_block_sync && !self.track_dirty {
            self.write_fast_cell_deferred(pos, c.with_b0(turn_on));
        } else {
            self.note_dirty_before(pos);
            if let Some(Block::Observer { powered, .. }) = self.blocks.get_mut(&pos) {
                *powered = turn_on;
            }
            *self.fast_grid.get_idx_mut(idx) = c.with_b0(turn_on);
        }
        if turn_on {
            self.schedule_tick(pos, TickKind::ObserverOff, 2, 0);
        }
        let back_dir = obs_facing.opposite();
        let back_pos = pos.offset(back_dir);
        // Wave 20 Perf P1.1: O(1) L1 `dust_graph.pos_near_dust` guard unlocks fast Observer ticks even when a distant dust block exists (`flying_machine_2way` ~3,000 flying Observer ticks)!
        if (!self.has_dust
            || (!self.dust_graph_dirty
                && self.dust_graph.has_bounds
                && !self.dust_graph.pos_near_dust(pos)
                && !self.dust_graph.pos_near_dust(back_pos)))
            && (!self.has_powered_rails
                || (!self.rail_cache_dirty && !self.pos_near_rails(pos) && !self.pos_near_rails(back_pos)))
            && !self.has_wallstone
            && !self.has_tripwire_hooks
            && (!self.has_comparators
                || (!self.pos_near_comparators(pos) && !self.pos_near_comparators(back_pos)))
            && !self.rules.experimental_wire_order
            && !self.rules.soft_inversion_piston_torch
        {
            let mut pistons: [(Pos, Dir, bool); 12] = [(Pos::new(0, 0, 0), Dir::North, false); 12];
            let mut p_len = 0usize;
            let mut watch_obs: [Pos; 6] = [Pos::new(0, 0, 0); 6];
            let mut w_len = 0usize;
            let mut all_pistons_only = true;
            let check_obs = self.has_observers && self.rules.has_observers;
            'scan: for d1 in Dir::UPDATE_ORDER {
                let n1 = pos.offset(d1);
                let nc = self.fast_grid.get(n1).copied().unwrap_or(FastCell::AIR);
                if check_obs && nc.tag() == FC_OBSERVER && !nc.b0() && n1.offset(nc.dir()) == pos {
                    watch_obs[w_len] = n1;
                    w_len += 1;
                }
                if nc.is_reactive() {
                    if nc.tag() == FC_PISTON {
                        if !pistons[..p_len].iter().any(|&(p, _, _)| p == n1) {
                            if p_len < 12 {
                                pistons[p_len] = (n1, nc.dir(), nc.b1());
                                p_len += 1;
                            } else {
                                all_pistons_only = false;
                                break 'scan;
                            }
                        }
                    } else {
                        all_pistons_only = false;
                        break 'scan;
                    }
                }
                if d1 == back_dir {
                    for d2 in Dir::UPDATE_ORDER {
                        let n2 = n1.offset(d2);
                        if n2 == pos {
                            continue;
                        }
                        let n2c = self.fast_grid.get(n2).copied().unwrap_or(FastCell::AIR);
                        if n2c.is_reactive() {
                            if n2c.tag() == FC_PISTON {
                                if !pistons[..p_len].iter().any(|&(p, _, _)| p == n2) {
                                    if p_len < 12 {
                                        pistons[p_len] = (n2, n2c.dir(), n2c.b1());
                                        p_len += 1;
                                    } else {
                                        all_pistons_only = false;
                                        break 'scan;
                                    }
                                }
                            } else {
                                all_pistons_only = false;
                                break 'scan;
                            }
                        }
                    }
                }
            }
            if all_pistons_only {
                for &opos in &watch_obs[..w_len] {
                    self.schedule_tick(opos, TickKind::ObserverOn, 2, 0);
                }
                for &(tpos, pf, pext) in &pistons[..p_len] {
                    let want = is_powered_with_qc_fast(
                        self.fast_view(),
                        tpos,
                        Some(pf),
                        &self.dust_graph.pointing_masks,
                    );
                    if want && !pext {
                        self.queue_block_event_caused(BlockEvent::PistonExtend(tpos), None);
                    } else if !want && pext {
                        self.queue_block_event_caused(BlockEvent::PistonRetract(tpos), None);
                    }
                }
                return;
            }
        }
        self.propagate_instant(&[pos], true);
    }

    /// Slim inline hot-path for `TickKind::Repeater` when trace recording is disabled.
    #[inline]
    fn execute_repeater_tick_fast(&mut self, pos: Pos) {
        let (facing, delay, powered, locked) = if self.fast_grid_valid {
            let c = self.fast_grid.get(pos).copied().unwrap_or(FastCell::AIR);
            if c.tag() != FC_REPEATER {
                return;
            }
            (c.dir(), c.sig(), c.b0(), c.b1())
        } else {
            match self.blocks.get(&pos) {
                Some(&Block::Repeater { facing, delay, powered, locked }) => (facing, delay, powered, locked),
                _ => return,
            }
        };
        if locked && self.rules.repeater_locking {
            return;
        }
        let has_input = diode_rear_signal_fast(
            self.fast_view(),
            pos,
            facing,
            &self.dust_graph.pointing_masks,
        ) > 0;
        if powered && !has_input {
            if self.defer_block_sync && self.fast_grid_valid && !self.track_dirty {
                if let Some(&c) = self.fast_grid.get(pos) {
                    self.write_fast_cell_deferred(pos, c.with_b0(false));
                }
            } else {
                self.note_dirty_before(pos);
                if let Some(Block::Repeater { powered: p, .. }) = self.blocks.get_mut(&pos) {
                    *p = false;
                    if self.fast_grid_valid {
                        if let Some(cell) = self.fast_grid.get_mut(pos) {
                            *cell = cell.with_b0(false);
                        }
                    }
                }
            }
            self.propagate_instant(&[pos], true);
        } else if !powered {
            if self.defer_block_sync && self.fast_grid_valid && !self.track_dirty {
                if let Some(&c) = self.fast_grid.get(pos) {
                    self.write_fast_cell_deferred(pos, c.with_b0(true));
                }
            } else {
                self.note_dirty_before(pos);
                if let Some(Block::Repeater { powered: p, .. }) = self.blocks.get_mut(&pos) {
                    *p = true;
                    if self.fast_grid_valid {
                        if let Some(cell) = self.fast_grid.get_mut(pos) {
                            *cell = cell.with_b0(true);
                        }
                    }
                }
            }
            if !has_input {
                let front_is_diode = if self.fast_grid_valid {
                    let fc = self.fast_grid.get(pos.offset(facing)).copied().unwrap_or(FastCell::AIR);
                    matches!(fc.tag(), FC_REPEATER | FC_COMPARATOR) && fc.dir() != facing
                } else {
                    match get_block(&self.blocks, pos.offset(facing)) {
                        Block::Repeater { facing: ff, .. } | Block::Comparator { facing: ff, .. } => *ff != facing,
                        _ => false,
                    }
                };
                let prio = if front_is_diode { -3 } else { -2 };
                self.schedule_tick(pos, TickKind::Repeater, (delay as u64) * 2, prio);
            }
            self.propagate_instant(&[pos], true);
        }
    }

    fn execute_tile_tick(&mut self, tick: ScheduledTick, cause: Option<Pos>) {
        let pos = tick.pos;
        let causes = if self.record_trace {
            cause.into_iter().collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        match tick.kind {
            TickKind::Repeater => {
                // Zero-BTreeMap fast decode via L1 FastCell!
                let (facing, delay, powered, locked) = if self.fast_grid_valid {
                    let c = self.fast_grid.get(pos).copied().unwrap_or(FastCell::AIR);
                    if c.tag() != FC_REPEATER {
                        return;
                    }
                    (c.dir(), c.sig(), c.b0(), c.b1())
                } else {
                    match self.blocks.get(&pos) {
                        Some(&Block::Repeater { facing, delay, powered, locked }) => (facing, delay, powered, locked),
                        _ => return,
                    }
                };
                if locked && self.rules.repeater_locking {
                    return;
                }
                let has_input = diode_rear_signal_fast(
                    self.fast_view(),
                    pos,
                    facing,
                    &self.dust_graph.pointing_masks,
                ) > 0;
                if powered && !has_input {
                    self.note_dirty_before(pos);
                    if let Some(Block::Repeater { powered: p, .. }) = self.blocks.get_mut(&pos) {
                        *p = false;
                        if self.fast_grid_valid {
                            if let Some(cell) = self.fast_grid.get_mut(pos) {
                                *cell = cell.with_b0(false);
                            }
                        }
                    }
                    trace_sim!(self, 1, pos, "repeater", "powered true -> false", causes);
                    self.propagate_instant(&[pos], true);
                } else if !powered {
                    self.note_dirty_before(pos);
                    if let Some(Block::Repeater { powered: p, .. }) = self.blocks.get_mut(&pos) {
                        *p = true;
                        if self.fast_grid_valid {
                            if let Some(cell) = self.fast_grid.get_mut(pos) {
                                *cell = cell.with_b0(true);
                            }
                        }
                    }
                    trace_sim!(self, 1, pos, "repeater", "powered false -> true", causes);
                    if !has_input {
                        // Exact Mojang `DiodeBlock.shouldPrioritize`: `-3` only when front is a diode facing a DIFFERENT direction!
                        let front_is_diode = if self.fast_grid_valid {
                            let fc = self.fast_grid.get(pos.offset(facing)).copied().unwrap_or(FastCell::AIR);
                            matches!(fc.tag(), FC_REPEATER | FC_COMPARATOR) && fc.dir() != facing
                        } else {
                            match get_block(&self.blocks, pos.offset(facing)) {
                                Block::Repeater { facing: ff, .. } | Block::Comparator { facing: ff, .. } => *ff != facing,
                                _ => false,
                            }
                        };
                        let prio = if front_is_diode { -3 } else { -2 };
                        self.schedule_tick_caused(pos, TickKind::Repeater, (delay as u64) * 2, prio, Some(pos));
                    }
                    self.propagate_instant(&[pos], true);
                }
            }
            TickKind::Comparator => {
                let Some(&Block::Comparator {
                    facing,
                    mode,
                    output,
                }) = self.blocks.get(&pos)
                else {
                    return;
                };
                let desired = comparator_desired_output_fast(
                    self.fast_view(),
                    Some(&self.inventories),
                    Some(&self.entities),
                    (self.entity_presence_mask & EPM_MINECART) != 0,
                    (self.entity_presence_mask & EPM_ITEM_FRAME) != 0,
                    &self.dust_graph.pointing_masks,
                    pos,
                    facing,
                    mode,
                );
                if desired != output {
                    let blockstate_changed = (output > 0) != (desired > 0);
                    self.note_dirty_before(pos);
                    if let Some(Block::Comparator { output: o, .. }) = self.blocks.get_mut(&pos) {
                        *o = desired;
                    }
                    if self.fast_grid_valid {
                        if let Some(cell) = self.fast_grid.get_mut(pos) {
                            *cell = cell.with_sig(desired);
                        }
                    }
                    trace_sim!(self, 
                        1,
                        pos,
                        "comparator",
                        format!("output {} -> {}", output, desired),
                        causes,
                    );
                    self.propagate_instant_ex(&[pos], true, blockstate_changed);
                }
            }
            TickKind::Torch => {
                let Some(&Block::Torch { attached, lit }) = self.blocks.get(&pos) else {
                    return;
                };
                let sup_pow = torch_support_powered_fast(
                    self.fast_view(),
                    pos,
                    attached,
                    &self.dust_graph.pointing_masks,
                );
                if lit && sup_pow {
                    let hist = self.torch_toggles.entry(pos).or_default();
                    while let Some(&old_gt) = hist.front() {
                        if self.gt.saturating_sub(old_gt) > 60 {
                            hist.pop_front();
                        } else {
                            break;
                        }
                    }
                    hist.push_back(self.gt);
                    let burned_out = hist.len() >= 8;
                    self.note_dirty_before(pos);
                    if let Some(Block::Torch { lit: l, .. }) = self.blocks.get_mut(&pos) {
                        *l = false;
                    }
                    if self.fast_grid_valid {
                        if let Some(cell) = self.fast_grid.get_mut(pos) {
                            *cell = cell.with_b0(false);
                        }
                    }
                    self.light_cache_dirty = true;
                    trace_sim!(self, 1, pos, "torch", "lit true -> false", causes);
                    if burned_out {
                        self.burned_out_torches.insert(pos);
                        self.burnout_count += 1;
                        if self.record_events {
                            self.events.push(SimEvent::TorchBurnout { gt: self.gt, pos });
                        }
                        trace_sim!(self, 1, pos, "torch_burnout", "8 toggles in 60 GT", vec![pos]);
                        self.schedule_tick(pos, TickKind::TorchBurnoutRecover, self.rules.torch_burnout_recovery_gt, 0);
                    }
                    self.propagate_instant(&[pos], true);
                } else if !lit && !sup_pow {
                    if self.burned_out_torches.contains(&pos) {
                        return;
                    }
                    self.note_dirty_before(pos);
                    if let Some(Block::Torch { lit: l, .. }) = self.blocks.get_mut(&pos) {
                        *l = true;
                    }
                    if self.fast_grid_valid {
                        if let Some(cell) = self.fast_grid.get_mut(pos) {
                            *cell = cell.with_b0(true);
                        }
                    }
                    self.light_cache_dirty = true;
                    trace_sim!(self, 1, pos, "torch", "lit false -> true", causes);
                    self.propagate_instant(&[pos], true);
                }
            }
            TickKind::TorchBurnoutRecover => {
                self.burned_out_torches.remove(&pos);
                self.torch_toggles.remove(&pos);
                if let Some(&Block::Torch { attached, lit }) = self.blocks.get(&pos) {
                    if !lit && !torch_support_powered_fast(self.fast_view(), pos, attached, &self.dust_graph.pointing_masks) {
                        self.note_dirty_before(pos);
                        if let Some(Block::Torch { lit: l, .. }) = self.blocks.get_mut(&pos) {
                            *l = true;
                        }
                        if self.fast_grid_valid {
                            if let Some(cell) = self.fast_grid.get_mut(pos) {
                                *cell = cell.with_b0(true);
                            }
                        }
                        trace_sim!(self, 1, pos, "torch_recover", "lit false -> true", vec![pos]);
                        self.propagate_instant(&[pos], true);
                    }
                }
            }
            TickKind::ObserverOn => {
                if self.fast_grid_valid {
                    let c = self.fast_grid.get(pos).copied().unwrap_or(FastCell::AIR);
                    if c.tag() != FC_OBSERVER || c.b0() {
                        return;
                    }
                }
                self.note_dirty_before(pos);
                let mut flipped = false;
                if let Some(Block::Observer { powered, .. }) = self.blocks.get_mut(&pos) {
                    if !*powered {
                        *powered = true;
                        flipped = true;
                    }
                }
                if flipped {
                    if self.fast_grid_valid {
                        if let Some(cell) = self.fast_grid.get_mut(pos) {
                            *cell = cell.with_b0(true);
                        }
                    }
                    if self.record_events {
                        self.events.push(SimEvent::ObserverPulse { gt: self.gt, pos });
                    }
                    if self.record_trace {
                        trace_sim!(self, 1, pos, "observer", "pulse ON (2 GT)", causes);
                    }
                    self.schedule_tick_caused(pos, TickKind::ObserverOff, 2, 0, Some(pos));
                    self.propagate_instant(&[pos], true);
                }
            }
            TickKind::ObserverOff => {
                if self.fast_grid_valid {
                    let c = self.fast_grid.get(pos).copied().unwrap_or(FastCell::AIR);
                    if c.tag() != FC_OBSERVER || !c.b0() {
                        return;
                    }
                }
                self.note_dirty_before(pos);
                let mut flipped = false;
                if let Some(Block::Observer { powered, .. }) = self.blocks.get_mut(&pos) {
                    if *powered {
                        *powered = false;
                        flipped = true;
                    }
                }
                if flipped {
                    if self.fast_grid_valid {
                        if let Some(cell) = self.fast_grid.get_mut(pos) {
                            *cell = cell.with_b0(false);
                        }
                    }
                    trace_sim!(self, 1, pos, "observer", "pulse OFF", causes);
                    self.propagate_instant(&[pos], true);
                }
            }
            TickKind::LampOff => {
                if self.defer_block_sync && self.fast_grid_valid && !self.track_dirty {
                    if let Some(&c) = self.fast_grid.get(pos) {
                        if c.tag() == FC_LAMP && c.b0() {
                            if component_power_fast(self.fast_view(), pos, None, &self.dust_graph.pointing_masks) == 0 {
                                self.write_fast_cell_deferred(pos, c.with_b0(false));
                                self.light_cache_dirty = true;
                                self.propagate_instant(&[pos], true);
                            }
                            return;
                        }
                    }
                }
                match self.blocks.get(&pos) {
                    Some(Block::Lamp { lit: true }) => {
                        if component_power_fast(self.fast_view(), pos, None, &self.dust_graph.pointing_masks) == 0 {
                            self.note_dirty_before(pos);
                            if let Some(Block::Lamp { lit }) = self.blocks.get_mut(&pos) {
                                *lit = false;
                            }
                            if self.fast_grid_valid {
                                if let Some(cell) = self.fast_grid.get_mut(pos) {
                                    *cell = cell.with_b0(false);
                                }
                            }
                            self.light_cache_dirty = true;
                            trace_sim!(self, 1, pos, "lamp", "lit true -> false", causes);
                            self.propagate_instant(&[pos], true);
                        }
                    }
                    Some(Block::Custom { id, props, .. })
                        if id == "redstone_lamp" && props.get("lit").map(String::as_str) == Some("true") =>
                    {
                        if component_power_fast(self.fast_view(), pos, None, &self.dust_graph.pointing_masks) == 0 {
                            self.note_dirty_before(pos);
                            if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&pos) {
                                props.insert("lit".into(), "false".into());
                            }
                            self.sync_fast_cell_at(pos);
                            self.light_cache_dirty = true;
                            trace_sim!(self, 1, pos, "lamp", "lit true -> false", causes);
                            self.propagate_instant(&[pos], true);
                        }
                    }
                    _ => {}
                }
            }
            TickKind::ButtonRelease => {
                let mut released = false;
                match self.blocks.get(&pos) {
                    Some(Block::Button { powered: true, .. }) => {
                        self.note_dirty_before(pos);
                        if let Some(Block::Button { powered, .. }) = self.blocks.get_mut(&pos) {
                            *powered = false;
                        }
                        released = true;
                    }
                    Some(Block::Custom { id, props, .. })
                        if id.ends_with("_button") && props.get("powered").map(String::as_str) == Some("true") =>
                    {
                        self.note_dirty_before(pos);
                        if let Some(Block::Custom { props: mp, .. }) = self.blocks.get_mut(&pos) {
                            mp.insert("powered".into(), "false".into());
                        }
                        released = true;
                    }
                    _ => {}
                }
                if released {
                    self.sync_fast_cell_at(pos);
                    trace_sim!(self, 1, pos, "button", "released", vec![pos]);
                    self.propagate_instant(&[pos], true);
                    self.emit_vibration(pos, VIB_DEACTIVATE);
                }
            }
            _ => {
                self.execute_rare_tile_tick(tick, causes);
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn execute_rare_tile_tick(&mut self, tick: ScheduledTick, causes: Vec<Pos>) {
        let pos = tick.pos;
        match tick.kind {
            TickKind::DropperFire => {
                let Some(Block::Dropper { facing, items, .. }) = self.blocks.get(&pos).cloned()
                else {
                    return;
                };
                let dst = pos.offset(facing);
                // Slot-accurate inventory mode if source has a typed Inventory!
                if self.inventories.contains_key(&pos) {
                    let chosen_slot = self
                        .inventories
                        .get(&pos)
                        .and_then(|inv| inv.pick_random_non_empty_slot(&mut self.world_rng_state));
                    let extracted = chosen_slot
                        .and_then(|idx| self.inventories.get_mut(&pos).and_then(|inv| inv.extract_one_at(idx)));
                    let Some(stack) = extracted else {
                        return;
                    };
                    self.note_dirty_before(pos);
                    if let (Some(blk), Some(inv)) = (self.blocks.get_mut(&pos), self.inventories.get(&pos)) {
                        sync_block_from_inventory(blk, inv);
                    }
                    let mut inserted_container = false;
                    let mut dropper_bs_changed = false;
                    let mut held_stack = Some(stack);
                    let mut notify_positions = vec![pos, dst];
                    if !chest_closed_to_hoppers(&self.blocks, dst, self.rules) {
                        let dst_default_inv = self.blocks.get(&dst).and_then(Inventory::for_block);
                        if let Some(default_inv) = dst_default_inv {
                            self.inventories.entry(dst).or_insert(default_inv);
                            let can_dst = {
                                let st_ref = held_stack.as_ref().unwrap();
                                match (self.blocks.get(&dst), self.inventories.get(&dst)) {
                                    (Some(db), Some(di)) => can_insert_worldly(db, di, facing, st_ref),
                                    _ => false,
                                }
                            };
                            if can_dst {
                                self.note_dirty_before(dst);
                                let st_val = held_stack.as_ref().unwrap().clone();
                                let st_item_name = st_val.item.clone();
                                // Exact Mojang Java: Dropper inserting into an empty Hopper does NOT set hopper cooldown = 8!
                                let (ok, bs_ch) = match (self.blocks.get_mut(&dst), self.inventories.get_mut(&dst)) {
                                    (Some(bmut), Some(dst_inv)) => insert_one_worldly(bmut, dst_inv, facing, st_val),
                                    _ => (false, false),
                                };
                                if ok {
                                    if matches!(self.blocks.get(&dst), Some(Block::Custom { id, .. }) if id == "jukebox") {
                                        self.start_jukebox_if_needed(dst, &st_item_name);
                                    }
                                    if bs_ch {
                                        dropper_bs_changed = true;
                                        self.sync_fast_cell_at(dst);
                                    }
                                    if let Some(partner) = double_chest_partner(&self.blocks, dst) {
                                        notify_positions.push(partner);
                                    }
                                    inserted_container = true;
                                }
                            } else if let Some(partner) = double_chest_partner(&self.blocks, dst) {
                                if let Some(p_default_inv) = self.blocks.get(&partner).and_then(Inventory::for_block) {
                                    self.inventories.entry(partner).or_insert(p_default_inv);
                                    self.note_dirty_before(partner);
                                    let st_val = held_stack.as_ref().unwrap().clone();
                                    let (ok, _) = match (self.blocks.get_mut(&partner), self.inventories.get_mut(&partner)) {
                                        (Some(pb), Some(pinv)) => insert_one_worldly(pb, pinv, facing, st_val),
                                        _ => (false, false),
                                    };
                                    if ok {
                                        notify_positions.push(partner);
                                        inserted_container = true;
                                    }
                                }
                            }
                            if !inserted_container {
                                // Destination container full or rejected by WorldlyContainer face rules: put item back in dropper!
                                if let (Some(src_inv), Some(st_back)) = (self.inventories.get_mut(&pos), held_stack.take()) {
                                    src_inv.insert_one_stack(st_back);
                                    if let Some(bmut) = self.blocks.get_mut(&pos) {
                                        sync_block_from_inventory(bmut, src_inv);
                                    }
                                }
                                return;
                            }
                        }
                    }
                    let stack = held_stack.unwrap();
                    // Also insert into Chest/Hopper Minecart OR Chest Boat intersecting `dst`!
                    if !inserted_container {
                        for ent in &mut self.entities {
                            if !entity_container_intersects_block(ent, dst) {
                                continue;
                            }
                            if let Some(minv) = entity_inventory_mut(ent) {
                                if minv.insert_one_stack(stack.clone()) {
                                    inserted_container = true;
                                    break;
                                }
                            }
                        }
                    }
                    if !inserted_container {
                        let (dx, dy, dz) = facing.delta();
                        // Glass / solid-block item elevator: if dst is collidable, pop item upward out of column!
                        let mut spawn_bp = dst;
                        let mut spawn_vel = [dx as f64 * 0.25, dy as f64 * 0.2 + 0.08, dz as f64 * 0.25];
                        if get_block(&self.blocks, dst).is_collidable() {
                            for step in 1..=32 {
                                let up = Pos::new(dst.x, dst.y + step, dst.z);
                                if !get_block(&self.blocks, up).is_collidable() {
                                    spawn_bp = up;
                                    spawn_vel = [0.0, 0.16, 0.0];
                                    break;
                                }
                            }
                        }
                        let id = self.next_entity_id;
                        self.next_entity_id += 1;
                        if let Some(sc) = stack.contents.clone() {
                            self.entity_meta.entry(id).or_default().shulker_contents = Some(*sc);
                        }
                        self.entities.push(Entity {
                            id,
                            pos: [spawn_bp.x as f64 + 0.5, spawn_bp.y as f64 + 0.3, spawn_bp.z as f64 + 0.5],
                            vel: spawn_vel,
                            kind: EntityKind::Item {
                                name: stack.item.clone(),
                                count: 1,
                            },
                            age: 0,
                            on_ground: false,
                            alive: true,
                        });
                    }
                    if self.record_events {
                        self.events.push(SimEvent::DropperTransfer {
                            gt: self.gt,
                            from: pos,
                            to: dst,
                        });
                    }
                    if self.record_trace {
                        trace_sim!(self, 
                            1,
                            pos,
                            "dropper",
                            format!("{} -> {}", stack.item, dst),
                            causes,
                        );
                    }
                    self.hoppers_need_wake = true;
        self.all_hoppers_sleeping = false;
                    self.propagate_instant_ex(&notify_positions, true, dropper_bs_changed);
                    return;
                }
                if items == 0 {
                    return;
                }
                let mut inserted_container = false;
                let dst_blocked = chest_closed_to_hoppers(&self.blocks, dst, self.rules);
                if !dst_blocked {
                    self.note_dirty_before(dst);
                    match self.blocks.get_mut(&dst) {
                        Some(Block::Dropper { items: dst_i, .. }) if *dst_i < 576 => {
                            *dst_i = dst_i.saturating_add(1);
                            inserted_container = true;
                        }
                        Some(Block::Dispenser { items: dst_i, .. }) if *dst_i < 576 => {
                            *dst_i = dst_i.saturating_add(1);
                            inserted_container = true;
                        }
                        Some(Block::Hopper { items: dst_i, .. }) if *dst_i < 320 => {
                            *dst_i = dst_i.saturating_add(1);
                            inserted_container = true;
                        }
                        Some(Block::Container {
                            kind:
                                ContainerKind::Barrel
                                | ContainerKind::Chest
                                | ContainerKind::CopperChest
                                | ContainerKind::ShulkerBox,
                            items: dst_i,
                            signal,
                        }) if *dst_i < 1728 => {
                            *dst_i = dst_i.saturating_add(1);
                            *signal = container_items_to_signal(*dst_i, 27);
                            inserted_container = true;
                        }
                        _ => {}
                    }
                }
                if !inserted_container {
                    // Destination container exists & is full/blocked -> vanilla Dropper keeps item inside instead of spitting through it!
                    let dst_is_full_container = matches!(
                        self.blocks.get(&dst),
                        Some(
                            Block::Dropper { .. }
                                | Block::Dispenser { .. }
                                | Block::Hopper { .. }
                                | Block::Container {
                                    kind: ContainerKind::Barrel
                                        | ContainerKind::Chest
                                        | ContainerKind::CopperChest
                                        | ContainerKind::ShulkerBox,
                                    ..
                                }
                        )
                    );
                    if dst_is_full_container {
                        return;
                    }
                    for ent in &mut self.entities {
                        if !entity_container_intersects_block(ent, dst) {
                            continue;
                        }
                        if let Some(minv) = entity_inventory_mut(ent) {
                            if minv.insert_one("stone", 64) {
                                inserted_container = true;
                                break;
                            }
                        }
                    }
                }
                if !inserted_container {
                    let (dx, dy, dz) = facing.delta();
                    let mut spawn_bp = dst;
                    let mut spawn_vel = [dx as f64 * 0.25, dy as f64 * 0.2 + 0.08, dz as f64 * 0.25];
                    if get_block(&self.blocks, dst).is_collidable() {
                        for step in 1..=32 {
                            let up = Pos::new(dst.x, dst.y + step, dst.z);
                            if !get_block(&self.blocks, up).is_collidable() {
                                spawn_bp = up;
                                spawn_vel = [0.0, 0.16, 0.0];
                                break;
                            }
                        }
                    }
                    let id = self.next_entity_id;
                    self.next_entity_id += 1;
                    self.entities.push(Entity {
                        id,
                        pos: [
                            spawn_bp.x as f64 + 0.5,
                            spawn_bp.y as f64 + 0.3,
                            spawn_bp.z as f64 + 0.5,
                        ],
                        vel: spawn_vel,
                        kind: EntityKind::Item {
                            name: "stone".into(),
                            count: 1,
                        },
                        age: 0,
                        on_ground: false,
                        alive: true,
                    });
                }
                self.note_dirty_before(pos);
                if let Some(Block::Dropper { items: src_i, .. }) = self.blocks.get_mut(&pos) {
                    *src_i = src_i.saturating_sub(1);
                }
                if self.record_events {
                    self.events.push(SimEvent::DropperTransfer {
                        gt: self.gt,
                        from: pos,
                        to: dst,
                    });
                }
                trace_sim!(self, 1, pos, "dropper", format!("item -> {}", dst), causes);
                self.hoppers_need_wake = true;
        self.all_hoppers_sleeping = false;
                self.propagate_instant_ex(&[pos, dst], true, false);
            }
            TickKind::DispenserFire => {
                let Some(Block::Dispenser {
                    facing,
                    payload,
                    items,
                    ..
                }) = self.blocks.get(&pos).cloned()
                else {
                    return;
                };
                let dst = pos.offset(facing);
                let (dx, dy, dz) = facing.delta();
                let mut changed: Vec<Pos> = Vec::new();

                // Authentic 9-slot Inventory-driven Dispenser mode (Shears, Bone Meal, Buckets, Shulker Boxes,
                // Minecarts, Boats, Armor Stands, Spawn Eggs, Projectiles, TNT, Generic Items)!
                if self.inventories.contains_key(&pos) {
                    let slot_idx_opt = self
                        .inventories
                        .get(&pos)
                        .and_then(|inv| inv.pick_random_non_empty_slot(&mut self.world_rng_state));
                    let slot_pick = slot_idx_opt.and_then(|idx| {
                        self.inventories
                            .get(&pos)
                            .and_then(|inv| inv.slots.get(idx))
                            .and_then(|s| s.as_ref())
                            .map(|st| (idx, st.item.clone(), st.contents.clone()))
                    });
                    let Some((slot_idx, item_name, shulker_contents)) = slot_pick else {
                        return;
                    };

                    let mut consume_one = false;
                    let mut replace_with: Option<&'static str> = None;
                    let mut trace_detail = format!("dispense {}", item_name);

                    match item_name.as_str() {
                        "shears" => {
                            // 1. Harvest full Beehive / Bee Nest (honey_level == 5 -> eject 3x honeycomb out its `facing` face, reset to 0!)
                            let hive_eject_dir = match get_block(&self.blocks, dst) {
                                Block::Custom { id, props, .. }
                                    if (id == "beehive" || id == "bee_nest")
                                        && props.get("honey_level").map(String::as_str) == Some("5") =>
                                {
                                    Some(
                                        props
                                            .get("facing")
                                            .and_then(|s| Dir::from_str(s))
                                            .unwrap_or(facing.opposite()),
                                    )
                                }
                                _ => None,
                            };
                            if let Some(hdir) = hive_eject_dir {
                                self.note_dirty_before(dst);
                                if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&dst) {
                                    props.insert("honey_level".into(), "0".into());
                                }
                                self.sync_fast_cell_at(dst);
                                let eject_bp = dst.offset(hdir);
                                let (ex, ey, ez) = hdir.delta();
                                let id = self.next_entity_id;
                                self.next_entity_id += 1;
                                self.entities.push(Entity {
                                    id,
                                    pos: [eject_bp.x as f64 + 0.5, eject_bp.y as f64 + 0.35, eject_bp.z as f64 + 0.5],
                                    vel: [ex as f64 * 0.08, ey as f64 * 0.08 + 0.08, ez as f64 * 0.08],
                                    kind: EntityKind::Item {
                                        name: "honeycomb".into(),
                                        count: 3,
                                    },
                                    age: 0,
                                    on_ground: false,
                                    alive: true,
                                });
                                changed.push(dst);
                                trace_detail = "sheared beehive -> 3x honeycomb".into();
                                self.emit_vibration(dst, VIB_SHEAR);
                            } else {
                                // 2. Shear any unsheared Sheep, SnowGolem, Mooshroom, or Bogged in front of the Dispenser!
                                let dst_c = dst.center();
                                let mut shear_drop: Option<([f64; 3], &'static str, u16, &'static str)> = None;
                                for ent in &mut self.entities {
                                    if !ent.alive {
                                        continue;
                                    }
                                    let d2 = (ent.pos[0] - dst_c[0]).powi(2)
                                        + (ent.pos[1] - (dst.y as f64)).powi(2)
                                        + (ent.pos[2] - dst_c[2]).powi(2);
                                    if ent.block_pos() == dst || d2 <= 1.44 {
                                        let eid = ent.id;
                                        if let EntityKind::Mob {
                                            mob_type,
                                            sheared,
                                            ..
                                        } = &mut ent.kind
                                        {
                                            match *mob_type {
                                                MobKind::Sheep if !*sheared => {
                                                    *sheared = true;
                                                    shear_drop = Some(([ent.pos[0], ent.pos[1] + 0.5, ent.pos[2]], "white_wool", 2, "sheared sheep -> 2x white_wool"));
                                                    break;
                                                }
                                                MobKind::SnowGolem if !*sheared => {
                                                    *sheared = true;
                                                    shear_drop = Some(([ent.pos[0], ent.pos[1] + 1.1, ent.pos[2]], "carved_pumpkin", 1, "sheared snow_golem -> carved_pumpkin"));
                                                    break;
                                                }
                                                MobKind::Mooshroom => {
                                                    let brown = self.entity_meta.get(&eid).map(|m| m.mooshroom_brown).unwrap_or(false);
                                                    *mob_type = MobKind::Cow;
                                                    let mush = if brown { "brown_mushroom" } else { "red_mushroom" };
                                                    shear_drop = Some(([ent.pos[0], ent.pos[1] + 0.8, ent.pos[2]], mush, 5, "sheared mooshroom -> cow + 5x mushroom"));
                                                    break;
                                                }
                                                MobKind::Bogged if !*sheared => {
                                                    *sheared = true;
                                                    shear_drop = Some(([ent.pos[0], ent.pos[1] + 1.0, ent.pos[2]], "brown_mushroom", 2, "sheared bogged -> 2x mushroom"));
                                                    break;
                                                }
                                                _ => {}
                                            }
                                        }
                                    }
                                }
                                if let Some((sp, d_item, d_cnt, msg)) = shear_drop {
                                    let id = self.next_entity_id;
                                    self.next_entity_id += 1;
                                    self.entities.push(Entity {
                                        id,
                                        pos: sp,
                                        vel: [0.0, 0.12, 0.0],
                                        kind: EntityKind::Item {
                                            name: d_item.into(),
                                            count: d_cnt,
                                        },
                                        age: 0,
                                        on_ground: false,
                                        alive: true,
                                    });
                                    trace_detail = msg.into();
                                    self.emit_vibration(dst, VIB_SHEAR);
                                }
                            }
                        }
                        "glass_bottle" => {
                            // Wave 19 Gap #1: Dispenser `glass_bottle` harvests Dragon Breath from nearby `AreaEffectCloud`!
                            let dc = dst.center();
                            let mut harvested_breath = false;
                            for ent in &mut self.entities {
                                if !ent.alive { continue; }
                                if let EntityKind::AreaEffectCloud { ref mut radius, is_dragon_breath: true, .. } = ent.kind {
                                    let d2 = (ent.pos[0] - dc[0]).powi(2)
                                        + (ent.pos[1] - dc[1]).powi(2)
                                        + (ent.pos[2] - dc[2]).powi(2);
                                    if d2 <= 6.25 {
                                        *radius -= 0.5;
                                        if *radius < 0.5 {
                                            ent.alive = false;
                                        }
                                        harvested_breath = true;
                                        break;
                                    }
                                }
                            }
                            if harvested_breath {
                                replace_with = Some("dragon_breath");
                                trace_detail = "bottled dragon_breath from area_effect_cloud".into();
                                self.emit_vibration(dst, VIB_ACTIVATE);
                            } else {
                            let is_full_hive = matches!(
                                get_block(&self.blocks, dst),
                                Block::Custom { id, props, .. }
                                    if (id == "beehive" || id == "bee_nest")
                                        && props.get("honey_level").map(String::as_str) == Some("5")
                            );
                            if is_full_hive {
                                self.note_dirty_before(dst);
                                if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&dst) {
                                    props.insert("honey_level".into(), "0".into());
                                }
                                self.sync_fast_cell_at(dst);
                                replace_with = Some("honey_bottle");
                                changed.push(dst);
                                trace_detail = "bottled honey_bottle from beehive".into();
                                self.emit_vibration(dst, VIB_ACTIVATE);
                            } else if get_block(&self.blocks, dst).is_water() || self.waterlogged.contains(&dst) {
                                replace_with = Some("water_bottle");
                                trace_detail = "filled water_bottle".into();
                            }
                            }
                        }
                        "water_bottle" | "potion" => {
                            // Wave 17 Gap #7: Java 1.19+ / Bedrock Dispenser water_bottle -> dirt/coarse_dirt/rooted_dirt -> mud + glass_bottle!
                            let is_mud_soil = match get_block(&self.blocks, dst) {
                                Block::Solid { material: Material::Dirt } => true,
                                Block::Custom { id, .. }
                                    if matches!(id.as_str(), "dirt" | "coarse_dirt" | "rooted_dirt") =>
                                {
                                    true
                                }
                                _ => false,
                            };
                            if is_mud_soil {
                                self.set_block_sync(dst, Block::custom("mud", BTreeMap::new()));
                                self.has_random_tickables = true;
                                self.rt_cache_dirty = true;
                                replace_with = Some("glass_bottle");
                                changed.push(dst);
                                trace_detail = "converted dirt to mud".into();
                                self.emit_vibration(dst, VIB_BLOCK_CHANGE);
                            }
                        }
                        "bone_meal" => {
                            // Grow Bamboo, Sugar Cane, Wheat/Crops, or Dirt -> Grass!
                            let target_blk = get_block(&self.blocks, dst).clone();
                            match target_blk {
                                Block::Custom { ref id, .. }
                                    if (id.ends_with("_sapling") && id != "bamboo_sapling") || id == "azalea" || id == "flowering_azalea" =>
                                {
                                    let mut tree_ch = Vec::new();
                                    let mut dirty_opt = if self.track_dirty { Some(&mut self.dirty_orig) } else { None };
                                    if let Some(msg) = crate::physics::try_grow_sapling_dirty_ex(
                                        &mut self.blocks,
                                        dst,
                                        id,
                                        &mut tree_ch,
                                        &mut self.world_rng_state,
                                        &mut dirty_opt,
                                        self.record_trace,
                                    ) {
                                        let inc_rt = !self.rt_cache_dirty;
                                        if inc_rt {
                                            self.rt_cache_remove(dst);
                                        }
                                        for &tp in &tree_ch {
                                            let mut is_leaf = false;
                                            let mut do_rt_insert = false;
                                            let old_c = if self.fast_grid_valid {
                                                self.fast_grid.get(tp).copied().unwrap_or(FastCell::AIR)
                                            } else {
                                                FastCell::AIR
                                            };
                                            let mut new_c = FastCell::AIR;
                                            if let Some(b) = self.blocks.get(&tp) {
                                                if matches!(b, Block::Leaves { .. })
                                                    || matches!(b, Block::Custom { id, .. } if id.ends_with("_leaves"))
                                                {
                                                    is_leaf = true;
                                                    if b.is_decaying_leaf() {
                                                        self.has_random_tickables = true;
                                                        do_rt_insert = inc_rt;
                                                    }
                                                }
                                                if self.fast_grid_valid {
                                                    new_c = FastCell::from_block(b, self.rules);
                                                    if let Some(slot) = self.fast_grid.get_mut(tp) {
                                                        *slot = new_c.preserving_meta_from(*slot).with_sync_dirty(false);
                                                    } else {
                                                        self.fast_grid_valid = false;
                                                        self.dust_graph_dirty = true;
                                                        self.dust_positions_dirty = true;
                                                    }
                                                }
                                            } else {
                                                self.sync_fast_cell_at(tp);
                                            }
                                            if do_rt_insert {
                                                self.rt_cache_insert(tp);
                                            }
                                            if !is_leaf && self.has_dust {
                                                if self.fast_grid_valid {
                                                    self.mark_dust_dirty_exact(tp, old_c, new_c);
                                                } else {
                                                    self.mark_dust_dirty_if_near(tp);
                                                }
                                            }
                                        }
                                        self.light_cache_dirty = true;
                                        changed.extend(tree_ch);
                                        consume_one = true;
                                        if self.record_trace {
                                            trace_detail = format!("bonemeal {}", msg);
                                        }
                                    }
                                }
                                Block::Custom { ref id, .. } if id == "bamboo" || id == "bamboo_sapling" => {
                                    let mut top = dst;
                                    while matches!(
                                        get_block(&self.blocks, top.offset(Dir::Up)),
                                        Block::Custom { id: ref u, .. } if u == "bamboo"
                                    ) {
                                        top = top.offset(Dir::Up);
                                    }
                                    let mut grew = 0;
                                    for _ in 0..2 {
                                        let next_up = top.offset(Dir::Up);
                                        if next_up.y - dst.y < 6 && get_block(&self.blocks, next_up).is_air() {
                                            self.set_block_sync(next_up, Block::custom("bamboo", BTreeMap::new()));
                                            changed.push(next_up);
                                            top = next_up;
                                            grew += 1;
                                        }
                                    }
                                    if grew > 0 {
                                        consume_one = true;
                                        trace_detail = format!("bonemeal grew bamboo +{}", grew);
                                    }
                                }
                                Block::Custom { ref id, .. } if id == "sugar_cane" && self.rules.version.is_bedrock() => {
                                    let mut top = dst;
                                    while matches!(
                                        get_block(&self.blocks, top.offset(Dir::Up)),
                                        Block::Custom { id: ref u, .. } if u == "sugar_cane"
                                    ) {
                                        top = top.offset(Dir::Up);
                                    }
                                    let next_up = top.offset(Dir::Up);
                                    if next_up.y - dst.y < 3 && get_block(&self.blocks, next_up).is_air() {
                                        self.set_block_sync(next_up, Block::custom("sugar_cane", BTreeMap::new()));
                                        changed.push(next_up);
                                        consume_one = true;
                                        trace_detail = "bonemeal grew sugar_cane +1 (Bedrock)".into();
                                    }
                                }
                                Block::Custom { ref id, .. } if id == "moss_block" || id == "pale_moss_block" => {
                                    let is_pale = id == "pale_moss_block";
                                    let moss_id = if is_pale { "pale_moss_block" } else { "moss_block" };
                                    if get_block(&self.blocks, dst.offset(Dir::Up)).is_air() {
                                        let mut converted = 0usize;
                                        let mut flora_placed = 0usize;
                                        for ox in -3i32..=3 {
                                            for oz in -3i32..=3 {
                                                // Exact Mojang corner-trimmed 7x5x7 moss patch
                                                if ox.abs() == 3 && oz.abs() == 3 {
                                                    continue;
                                                }
                                                let edge_col = ox.abs() == 3 || oz.abs() == 3;
                                                if edge_col && (splitmix64(&mut self.world_rng_state) % 4) == 0 {
                                                    continue;
                                                }
                                                // Top-down vertical surface scan oy in -2..=2
                                                let mut surface: Option<Pos> = None;
                                                for oy in (-2..=2).rev() {
                                                    let cand = dst.add(ox, oy, oz);
                                                    let abv = cand.offset(Dir::Up);
                                                    if !get_block(&self.blocks, abv).is_air() {
                                                        continue;
                                                    }
                                                    let tb = get_block(&self.blocks, cand);
                                                    let is_moss_here = matches!(tb, Block::Custom { id: ref tid, .. } if tid == moss_id);
                                                    let replaceable = matches!(
                                                        tb,
                                                        Block::Solid {
                                                            material: Material::Stone | Material::Deepslate | Material::Dirt | Material::GrassBlock
                                                        }
                                                    ) || matches!(
                                                        tb,
                                                        Block::Custom { id: ref tid, .. }
                                                            if matches!(
                                                                tid.as_str(),
                                                                "stone"
                                                                    | "deepslate"
                                                                    | "dirt"
                                                                    | "grass_block"
                                                                    | "podzol"
                                                                    | "mycelium"
                                                                    | "rooted_dirt"
                                                                    | "coarse_dirt"
                                                                    | "tuff"
                                                                    | "granite"
                                                                    | "diorite"
                                                                    | "andesite"
                                                                    | "moss_block"
                                                                    | "pale_moss_block"
                                                            )
                                                    );
                                                    if is_moss_here || replaceable {
                                                        if !is_moss_here {
                                                            self.set_block_sync(cand, Block::custom(moss_id, BTreeMap::new()));
                                                            changed.push(cand);
                                                            converted += 1;
                                                        }
                                                        surface = Some(cand);
                                                        break;
                                                    }
                                                }
                                                if let Some(sp) = surface {
                                                    let above = sp.offset(Dir::Up);
                                                    if get_block(&self.blocks, above).is_air() {
                                                        let r = splitmix64(&mut self.world_rng_state) % 100;
                                                        if r < 60 {
                                                            let flora_id = if is_pale {
                                                                if r < 39 { "pale_moss_carpet" } else { "short_grass" }
                                                            } else if r < 30 {
                                                                "moss_carpet"
                                                            } else if r < 45 {
                                                                "short_grass"
                                                            } else if r < 54 {
                                                                "azalea"
                                                            } else {
                                                                "flowering_azalea"
                                                            };
                                                            self.set_block_sync(above, Block::custom(flora_id, BTreeMap::new()));
                                                            if matches!(flora_id, "azalea" | "flowering_azalea") {
                                                                self.has_random_tickables = true;
                                                                self.rt_cache_dirty = true;
                                                            }
                                                            changed.push(above);
                                                            flora_placed += 1;
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        if converted > 0 || flora_placed > 0 {
                                            consume_one = true;
                                            trace_detail = format!("bonemeal spread {} ({} blocks, {} flora)", moss_id, converted, flora_placed);
                                        }
                                    }
                                }
                                Block::Custom { ref id, ref props, .. } if id == "cocoa" => {
                                    let cur_age = props.get("age").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
                                    if cur_age < 2 {
                                        let mut np = props.clone();
                                        let next_age = cur_age + 1;
                                        np.insert("age".into(), next_age.to_string());
                                        self.set_block_sync(dst, Block::custom("cocoa", np));
                                        changed.push(dst);
                                        consume_one = true;
                                        trace_detail = format!("bonemeal grew cocoa -> age {}", next_age);
                                    }
                                }
                                Block::Custom { ref id, ref props, .. }
                                    if matches!(id.as_str(), "wheat" | "carrots" | "potatoes" | "beetroots" | "melon_stem" | "pumpkin_stem" | "sweet_berry_bush") =>
                                {
                                    let max_age: u8 = match id.as_str() {
                                        "beetroots" | "sweet_berry_bush" => 3,
                                        _ => 7,
                                    };
                                    let cur_age = props.get("age").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
                                    if cur_age < max_age {
                                        let step: u8 = if max_age == 3 { 1 } else { 3 };
                                        let mut np = props.clone();
                                        let next_age = (cur_age + step).min(max_age);
                                        np.insert("age".into(), next_age.to_string());
                                        self.set_block_sync(dst, Block::custom(id, np));
                                        changed.push(dst);
                                        consume_one = true;
                                        trace_detail = format!("bonemeal grew {} -> age {}", id, next_age);
                                    }
                                }
                                Block::Custom { ref id, .. } if id == "kelp" || id == "kelp_plant" => {
                                    let mut top = dst;
                                    while get_block(&self.blocks, top.offset(Dir::Up)).is_kelp() {
                                        top = top.offset(Dir::Up);
                                    }
                                    let next_up = top.offset(Dir::Up);
                                    if matches!(get_block(&self.blocks, next_up), Block::Fluid { kind: FluidKind::Water, .. }) {
                                        let cur_age = match get_block(&self.blocks, top) {
                                            Block::Custom { props, .. } => {
                                                props.get("age").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0)
                                            }
                                            _ => 0,
                                        };
                                        self.set_block_sync(top, Block::custom("kelp_plant", BTreeMap::new()));
                                        let mut np = BTreeMap::new();
                                        np.insert("age".into(), (cur_age + 1).min(25).to_string());
                                        self.set_block_sync(next_up, Block::custom("kelp", np));
                                        self.has_random_tickables = true;
                                        self.rt_cache_dirty = true;
                                        changed.push(top);
                                        changed.push(next_up);
                                        consume_one = true;
                                        trace_detail = "bonemeal grew kelp +1".into();
                                    }
                                }
                                Block::Custom { ref id, ref props, .. } if id == "cave_vines" || id == "cave_vines_plant" => {
                                    if props.get("berries").map(String::as_str) != Some("true") {
                                        let mut np = props.clone();
                                        np.insert("berries".into(), "true".into());
                                        self.set_block_sync(dst, Block::custom(id, np));
                                        self.light_cache_dirty = true;
                                        changed.push(dst);
                                        consume_one = true;
                                        trace_detail = "bonemeal grew glow berries".into();
                                    }
                                }
                                Block::Custom { ref id, ref props, .. } if id == "sea_pickle" => {
                                    let in_water = props.get("waterlogged").map(String::as_str) == Some("true")
                                        || self.waterlogged.contains(&dst);
                                    let cur = props.get("pickles").and_then(|s| s.parse::<u8>().ok()).unwrap_or(1);
                                    if in_water && cur < 4 {
                                        let mut np = props.clone();
                                        np.insert("pickles".into(), "4".into());
                                        self.set_block_sync(dst, Block::custom("sea_pickle", np));
                                        self.light_cache_dirty = true;
                                        changed.push(dst);
                                        // Spread to adjacent coral blocks in water
                                        for ox in -2..=2 {
                                            for oz in -2..=2 {
                                                if ox == 0 && oz == 0 { continue; }
                                                let sp = dst.add(ox, 0, oz);
                                                let below_coral = matches!(get_block(&self.blocks, sp.offset(Dir::Down)), Block::Custom { id: cid, .. } if cid.ends_with("_coral_block"));
                                                if below_coral && get_block(&self.blocks, sp).is_water() {
                                                    let mut sp_p = BTreeMap::new();
                                                    sp_p.insert("pickles".into(), "1".into());
                                                    sp_p.insert("waterlogged".into(), "true".into());
                                                    self.set_block_sync(sp, Block::custom("sea_pickle", sp_p));
                                                    changed.push(sp);
                                                }
                                            }
                                        }
                                        consume_one = true;
                                        trace_detail = "bonemeal grew sea_pickle -> 4".into();
                                    }
                                }
                                // Wave 18 Gap #10: Underwater Bonemeal (`Water(0)` -> seagrass/coral_fan; `seagrass` -> 2-tall `tall_seagrass`; Sniffer crops!)
                                Block::Fluid { kind: FluidKind::Water, level: 0 } => {
                                    let below_b = get_block(&self.blocks, dst.offset(Dir::Down)).clone();
                                    if below_b.has_sturdy_top_in(self.rules) {
                                        let is_coral = matches!(below_b, Block::Custom { ref id, .. } if id.ends_with("_coral_block"));
                                        let flora = if is_coral { "tube_coral_fan" } else { "seagrass" };
                                        let mut fp = BTreeMap::new();
                                        if is_coral {
                                            fp.insert("waterlogged".into(), "true".into());
                                        }
                                        self.set_block_sync(dst, Block::custom(flora, fp));
                                        changed.push(dst);
                                        consume_one = true;
                                        trace_detail = format!("underwater bonemeal grew {}", flora);
                                    }
                                }
                                Block::Custom { ref id, .. } if id == "seagrass" => {
                                    let up = dst.offset(Dir::Up);
                                    if matches!(get_block(&self.blocks, up), Block::Fluid { kind: FluidKind::Water, level: 0 }) {
                                        let mut lo = BTreeMap::new();
                                        lo.insert("half".into(), "lower".into());
                                        let mut hi = BTreeMap::new();
                                        hi.insert("half".into(), "upper".into());
                                        self.set_block_sync(dst, Block::custom("tall_seagrass", lo));
                                        self.set_block_sync(up, Block::custom("tall_seagrass", hi));
                                        changed.push(dst);
                                        changed.push(up);
                                        consume_one = true;
                                        trace_detail = "bonemeal grew seagrass -> tall_seagrass".into();
                                    }
                                }
                                Block::Custom { ref id, ref props, .. } if id == "torchflower_crop" => {
                                    let age = props.get("age").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
                                    if age >= 1 {
                                        self.set_block_sync(dst, Block::custom("torchflower", BTreeMap::new()));
                                        self.physics_cache_dirty = true;
                                    } else {
                                        let mut np = props.clone();
                                        np.insert("age".into(), "1".into());
                                        self.set_block_sync(dst, Block::custom("torchflower_crop", np));
                                    }
                                    changed.push(dst);
                                    consume_one = true;
                                    trace_detail = "bonemeal grew torchflower_crop".into();
                                }
                                Block::Custom { ref id, ref props, .. } if id == "pitcher_crop" => {
                                    let age = props.get("age").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
                                    if age < 4 {
                                        let next_age = (age + 1).min(4);
                                        let mut np = props.clone();
                                        np.insert("age".into(), next_age.to_string());
                                        np.insert("half".into(), "lower".into());
                                        self.set_block_sync(dst, Block::custom("pitcher_crop", np));
                                        changed.push(dst);
                                        if next_age >= 3 {
                                            let up = dst.offset(Dir::Up);
                                            if get_block(&self.blocks, up).is_air()
                                                || matches!(get_block(&self.blocks, up), Block::Custom { id: uid, .. } if uid == "pitcher_crop")
                                            {
                                                let mut up_p = BTreeMap::new();
                                                up_p.insert("age".into(), next_age.to_string());
                                                up_p.insert("half".into(), "upper".into());
                                                self.set_block_sync(up, Block::custom("pitcher_crop", up_p));
                                                changed.push(up);
                                            }
                                        }
                                        consume_one = true;
                                        trace_detail = format!("bonemeal grew pitcher_crop age={}", next_age);
                                    }
                                }
                                Block::Custom { ref id, .. } if id == "twisting_vines" || id == "twisting_vines_plant" => {
                                    let mut top = dst;
                                    while matches!(get_block(&self.blocks, top.offset(Dir::Up)), Block::Custom { id: u, .. } if u == "twisting_vines" || u == "twisting_vines_plant") {
                                        top = top.offset(Dir::Up);
                                    }
                                    let next_up = top.offset(Dir::Up);
                                    if get_block(&self.blocks, next_up).is_air() {
                                        self.set_block_sync(top, Block::custom("twisting_vines_plant", BTreeMap::new()));
                                        self.set_block_sync(next_up, Block::custom("twisting_vines", BTreeMap::new()));
                                        changed.push(top);
                                        changed.push(next_up);
                                        consume_one = true;
                                        trace_detail = "bonemeal grew twisting_vines +1".into();
                                    }
                                }
                                Block::Custom { ref id, .. } if id == "weeping_vines" || id == "weeping_vines_plant" => {
                                    let mut bot = dst;
                                    while matches!(get_block(&self.blocks, bot.offset(Dir::Down)), Block::Custom { id: u, .. } if u == "weeping_vines" || u == "weeping_vines_plant") {
                                        bot = bot.offset(Dir::Down);
                                    }
                                    let next_dn = bot.offset(Dir::Down);
                                    if get_block(&self.blocks, next_dn).is_air() {
                                        self.set_block_sync(bot, Block::custom("weeping_vines_plant", BTreeMap::new()));
                                        self.set_block_sync(next_dn, Block::custom("weeping_vines", BTreeMap::new()));
                                        changed.push(bot);
                                        changed.push(next_dn);
                                        consume_one = true;
                                        trace_detail = "bonemeal grew weeping_vines +1".into();
                                    }
                                }
                                Block::Custom { ref id, .. } if id == "netherrack" => {
                                    let mut nylium: Option<&'static str> = None;
                                    for d in Dir::HORIZONTAL {
                                        match get_block(&self.blocks, dst.offset(d)) {
                                            Block::Custom { id: nid, .. } if nid == "crimson_nylium" => { nylium = Some("crimson_nylium"); break; }
                                            Block::Custom { id: nid, .. } if nid == "warped_nylium" => { nylium = Some("warped_nylium"); break; }
                                            _ => {}
                                        }
                                    }
                                    if let Some(ny) = nylium {
                                        self.set_block_sync(dst, Block::custom(ny, BTreeMap::new()));
                                        changed.push(dst);
                                        consume_one = true;
                                        trace_detail = format!("bonemeal spread {} onto netherrack", ny);
                                    }
                                }
                                Block::Custom { ref id, .. } if id == "glow_lichen" => {
                                    // Vanilla Glow Lichen bonemeal spread to an adjacent air face backed by a sturdy block!
                                    let mut spread_pos: Option<(Pos, &'static str)> = None;
                                    'gl: for d in Dir::ALL {
                                        let cand = dst.offset(d);
                                        if !get_block(&self.blocks, cand).is_air() {
                                            continue;
                                        }
                                        for bd in Dir::ALL {
                                            if get_block(&self.blocks, cand.offset(bd)).has_sturdy_face_in(bd.opposite(), self.rules) {
                                                spread_pos = Some((cand, bd.as_str()));
                                                break 'gl;
                                            }
                                        }
                                    }
                                    if let Some((sp, face_key)) = spread_pos {
                                        let mut gp = BTreeMap::new();
                                        gp.insert(face_key.into(), "true".into());
                                        self.set_block_sync(sp, Block::custom("glow_lichen", gp));
                                        self.light_cache_dirty = true;
                                        changed.push(sp);
                                        consume_one = true;
                                        trace_detail = format!("bonemeal spread glow_lichen to {}", sp);
                                    }
                                }
                                b if b.is_grass_block() => {
                                    let above = dst.offset(Dir::Up);
                                    if get_block(&self.blocks, above).is_air() {
                                        self.set_block_sync(above, Block::custom("short_grass", BTreeMap::new()));
                                        changed.push(above);
                                        consume_one = true;
                                        trace_detail = "bonemeal spawned short_grass".into();
                                    }
                                }
                                _ => {}
                            }
                        }
                        "honeycomb" => {
                            let waxed_opt: Option<Block> = match get_block(&self.blocks, dst) {
                                Block::CopperBulb { lit, powered } => {
                                    let mut cp = BTreeMap::new();
                                    cp.insert("lit".into(), if *lit { "true" } else { "false" }.into());
                                    cp.insert("powered".into(), if *powered { "true" } else { "false" }.into());
                                    Some(Block::custom("waxed_copper_bulb", cp))
                                }
                                Block::Custom { id, props, .. }
                                    if !id.starts_with("waxed_")
                                        && (id.contains("copper") || id == "lightning_rod" || id.ends_with("_lightning_rod")) =>
                                {
                                    Some(Block::custom(format!("waxed_{}", id), props.clone()))
                                }
                                _ => None,
                            };
                            if let Some(wb) = waxed_opt {
                                self.set_block_sync(dst, wb);
                                self.rt_cache_dirty = true;
                                changed.push(dst);
                                consume_one = true;
                                trace_detail = "waxed copper block".into();
                                self.emit_vibration(dst, VIB_BLOCK_CHANGE);
                            }
                        }
                        "firework_rocket" => {
                            let id = self.next_entity_id;
                            self.next_entity_id += 1;
                            self.entities.push(Entity {
                                id,
                                pos: [dst.x as f64 + 0.5, dst.y as f64 + 0.5, dst.z as f64 + 0.5],
                                vel: [dx as f64 * 0.45, dy as f64 * 0.45 + 0.05, dz as f64 * 0.45],
                                kind: EntityKind::Projectile { kind: ProjectileKind::FireworkRocket, stuck: false },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                            let meta = self.entity_meta.entry(id).or_default();
                            meta.firework_lifetime = 20;
                            self.emit_vibration(pos, VIB_PROJECTILE_SHOOT);
                            consume_one = true;
                            trace_detail = "launched firework_rocket".into();
                        }
                        "experience_bottle" => {
                            let id = self.next_entity_id;
                            self.next_entity_id += 1;
                            self.entities.push(Entity {
                                id,
                                pos: [dst.x as f64 + 0.5, dst.y as f64 + 0.5, dst.z as f64 + 0.5],
                                vel: [dx as f64 * 0.7, dy as f64 * 0.7 + 0.1, dz as f64 * 0.7],
                                kind: EntityKind::Projectile { kind: ProjectileKind::ExperienceBottle, stuck: false },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                            self.emit_vibration(pos, VIB_PROJECTILE_SHOOT);
                            consume_one = true;
                            trace_detail = "threw experience_bottle".into();
                        }
                        "water_bucket" => {
                            if self.environment.dimension == Dimension::Nether {
                                replace_with = Some("bucket");
                                trace_detail = "water_bucket evaporated in Nether".into();
                            } else {
                            let dst_blk = get_block(&self.blocks, dst).clone();
                            let was_portal = matches!(&dst_blk, Block::Custom { id, .. } if id == "nether_portal");
                            if dst_blk.is_air() || dst_blk.is_water_breakable_in(self.rules) || was_portal {
                                self.set_block_sync(dst, Block::Fluid { kind: FluidKind::Water, level: 0 });
                                self.waterlogged.remove(&dst);
                                self.has_fluids = true;
                                replace_with = Some("bucket");
                                changed.push(dst);
                                if was_portal {
                                    self.cascade_break_nether_portal(dst, &mut changed);
                                }
                                for d in Dir::ALL {
                                    let sp = dst.offset(d);
                                    if matches!(self.blocks.get(&sp), Some(Block::Custom { id, .. }) if id == "sponge") {
                                        self.try_absorb_sponge(sp, &mut changed);
                                    }
                                }
                            } else if dst_blk.is_waterloggable_in(self.rules)
                                && !dst_blk.is_waterlogged()
                                && !self.waterlogged.contains(&dst)
                            {
                                if matches!(dst_blk, Block::Custom { .. }) {
                                    self.note_dirty_before(dst);
                                    if let Some(Block::Custom { id, props, .. }) = self.blocks.get_mut(&dst) {
                                        props.insert("waterlogged".into(), "true".into());
                                        if matches!(id.as_str(), "campfire" | "soul_campfire")
                                            && props.get("lit").map(String::as_str) != Some("false")
                                        {
                                            props.insert("lit".into(), "false".into());
                                            self.light_cache_dirty = true;
                                        }
                                    }
                                    self.sync_fast_cell_at(dst);
                                } else {
                                    self.waterlogged.insert(dst);
                                }
                                self.has_fluids = true;
                                replace_with = Some("bucket");
                                changed.push(dst);
                            }
                            }
                        }
                        "lava_bucket" => {
                            if get_block(&self.blocks, dst).is_air() {
                                self.set_block_sync(dst, Block::Fluid { kind: FluidKind::Lava, level: 0 });
                                self.has_fluids = true;
                                replace_with = Some("bucket");
                                changed.push(dst);
                            }
                        }
                        "powder_snow_bucket" => {
                            let dst_blk = get_block(&self.blocks, dst);
                            let was_portal = matches!(dst_blk, Block::Custom { id, .. } if id == "nether_portal");
                            if dst_blk.is_air() || was_portal {
                                self.set_block_sync(dst, Block::custom("powder_snow", BTreeMap::new()));
                                replace_with = Some("bucket");
                                changed.push(dst);
                                if was_portal {
                                    self.cascade_break_nether_portal(dst, &mut changed);
                                }
                                trace_detail = "placed powder_snow".into();
                            }
                        }
                        "fire_charge" => {
                            let id = self.next_entity_id;
                            self.next_entity_id += 1;
                            self.entities.push(Entity {
                                id,
                                pos: [dst.x as f64 + 0.5, dst.y as f64 + 0.5, dst.z as f64 + 0.5],
                                vel: [dx as f64 * 0.9, dy as f64 * 0.9, dz as f64 * 0.9],
                                kind: EntityKind::Projectile {
                                    kind: ProjectileKind::SmallFireball,
                                    stuck: false,
                                },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                            self.emit_vibration(pos, VIB_PROJECTILE_SHOOT);
                            consume_one = true;
                            trace_detail = "fired small_fireball".into();
                        }
                        "flint_and_steel" => {
                            let is_fc = false;
                            match get_block(&self.blocks, dst).clone() {
                                Block::Tnt => {
                                    self.remove_block_sync(dst);
                                    let id = self.next_entity_id;
                                    self.next_entity_id += 1;
                                    self.entities.push(Entity {
                                        id,
                                        pos: [dst.x as f64 + 0.5, dst.y as f64, dst.z as f64 + 0.5],
                                        vel: primed_tnt_velocity(self.world_rng_state, id),
                                        kind: EntityKind::PrimedTnt { fuse: 80 },
                                        age: 0,
                                        on_ground: false,
                                        alive: true,
                                    });
                                    changed.push(dst);
                                    if is_fc { consume_one = true; }
                                    trace_detail = "ignited TNT".into();
                                }
                                Block::Custom { id: ref cid, ref props, .. }
                                    if matches!(cid.as_str(), "campfire" | "soul_campfire" | "candle" | "candle_cake")
                                        || cid.ends_with("_candle")
                                        || cid.ends_with("_candle_cake") =>
                                {
                                    let is_wl = props.get("waterlogged").map(String::as_str) == Some("true")
                                        || self.waterlogged.contains(&dst);
                                    if !is_wl && props.get("lit").map(String::as_str) != Some("true") {
                                        self.note_dirty_before(dst);
                                        if let Some(Block::Custom { props: cp, .. }) = self.blocks.get_mut(&dst) {
                                            cp.insert("lit".into(), "true".into());
                                        }
                                        self.sync_fast_cell_at(dst);
                                        self.light_cache_dirty = true;
                                        changed.push(dst);
                                        if is_fc { consume_one = true; }
                                    }
                                }
                                Block::Air => {
                                    if self.try_ignite_nether_portal(dst, &mut changed) {
                                        trace_detail = "ignited Nether Portal frame".into();
                                    } else {
                                        let below_fire = get_block(&self.blocks, dst.offset(Dir::Down));
                                        let on_soul = self.rules.has_respawn_anchor
                                            && (below_fire.is_soul_soil()
                                                || matches!(below_fire, Block::Solid { material: Material::SoulSand })
                                                || matches!(below_fire, Block::Custom { id, .. } if id == "soul_sand"));
                                        if on_soul {
                                            self.set_block_sync(dst, Block::custom("soul_fire", BTreeMap::new()));
                                            trace_detail = "placed soul_fire".into();
                                        } else {
                                            let mut fp = BTreeMap::new();
                                            fp.insert("age".into(), "0".into());
                                            self.set_block_sync(dst, Block::custom("fire", fp));
                                            self.schedule_tick(dst, TickKind::FireTick, 30, 0);
                                            trace_detail = "placed fire".into();
                                        }
                                        self.light_cache_dirty = true;
                                        changed.push(dst);
                                    }
                                    if is_fc { consume_one = true; }
                                }
                                _ => {}
                            }
                        }
                        "axolotl_bucket" | "pufferfish_bucket" | "tadpole_bucket" => {
                            let mob_type = match item_name.as_str() {
                                "pufferfish_bucket" => MobKind::Pufferfish,
                                "tadpole_bucket" => MobKind::Tadpole,
                                _ => MobKind::Axolotl,
                            };
                            if self.environment.dimension != Dimension::Nether {
                                let dst_blk = get_block(&self.blocks, dst).clone();
                                if dst_blk.is_air() || dst_blk.is_water_breakable_in(self.rules) {
                                    self.set_block_sync(dst, Block::Fluid { kind: FluidKind::Water, level: 0 });
                                    self.waterlogged.remove(&dst);
                                    self.has_fluids = true;
                                    changed.push(dst);
                                }
                            }
                            let aid = self.next_entity_id;
                            self.next_entity_id += 1;
                            self.entities.push(Entity {
                                id: aid,
                                pos: [dst.x as f64 + 0.5, dst.y as f64 + 0.1, dst.z as f64 + 0.5],
                                vel: [0.0, 0.0, 0.0],
                                kind: EntityKind::Mob {
                                    mob_type,
                                    health: mob_type.max_health(),
                                    max_health: mob_type.max_health(),
                                    sheared: false,
                                    baby: false,
                                    ai_timer: 10,
                                    fall_distance: 0.0,
                                    hurt_cooldown: 0,
                                    on_fire: 0,
                                },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                            self.entity_presence_mask = compute_entity_presence_mask(&self.entities);
                            replace_with = Some("bucket");
                            trace_detail = format!("released {0} from {0}_bucket", mob_type.as_str());
                            self.emit_vibration(dst, VIB_ENTITY_PLACE);
                        }
                        "bucket" => {
                            let mut scooped_axolotl = false;
                            if get_block(&self.blocks, dst).is_water() || self.waterlogged.contains(&dst) {
                                let dc = dst.center();
                                for ent in &mut self.entities {
                                    if !ent.alive { continue; }
                                    if matches!(ent.kind, EntityKind::Mob { mob_type: MobKind::Axolotl, .. }) {
                                        let d2 = (ent.pos[0] - dc[0]).powi(2)
                                            + (ent.pos[1] - (dst.y as f64)).powi(2)
                                            + (ent.pos[2] - dc[2]).powi(2);
                                        if ent.block_pos() == dst || d2 <= 1.44 {
                                            ent.alive = false;
                                            scooped_axolotl = true;
                                            break;
                                        }
                                    }
                                }
                            }
                            if scooped_axolotl {
                                if matches!(get_block(&self.blocks, dst), Block::Fluid { kind: FluidKind::Water, level: 0 }) {
                                    self.remove_block_sync(dst);
                                    changed.push(dst);
                                    self.schedule_coral_dry_around(dst);
                                }
                                replace_with = Some("axolotl_bucket");
                                trace_detail = "scooped axolotl into axolotl_bucket".into();
                            } else if self.waterlogged.remove(&dst) {
                                replace_with = Some("water_bucket");
                                changed.push(dst);
                                self.schedule_coral_dry_around(dst);
                            } else {
                                match get_block(&self.blocks, dst).clone() {
                                    Block::Fluid { kind: FluidKind::Water, level: 0 } | Block::BubbleColumn { .. } => {
                                        self.remove_block_sync(dst);
                                        replace_with = Some("water_bucket");
                                        changed.push(dst);
                                        self.schedule_coral_dry_around(dst);
                                    }
                                    Block::Fluid { kind: FluidKind::Lava, level: 0 } => {
                                        self.remove_block_sync(dst);
                                        replace_with = Some("lava_bucket");
                                        changed.push(dst);
                                    }
                                    Block::Custom { id, .. } if id == "powder_snow" => {
                                        self.remove_block_sync(dst);
                                        replace_with = Some("powder_snow_bucket");
                                        changed.push(dst);
                                    }
                                    b if b.is_waterlogged() => {
                                        self.note_dirty_before(dst);
                                        if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&dst) {
                                            props.insert("waterlogged".into(), "false".into());
                                            replace_with = Some("water_bucket");
                                            changed.push(dst);
                                        }
                                        self.sync_fast_cell_at(dst);
                                        self.schedule_coral_dry_around(dst);
                                    }
                                    _ => {}
                                }
                            }
                        }
                        s if s == "shulker_box" || s.ends_with("_shulker_box") => {
                            if get_block(&self.blocks, dst).is_air() {
                                let restored_inv = shulker_contents
                                    .as_ref()
                                    .map(|b| (**b).clone())
                                    .unwrap_or_else(Inventory::shulker);
                                let mut sblk = Block::Container {
                                    kind: ContainerKind::ShulkerBox,
                                    signal: 0,
                                    items: 0,
                                };
                                sync_block_from_inventory(&mut sblk, &restored_inv);
                                self.set_block_sync(dst, sblk);
                                self.inventories.insert(dst, restored_inv);
                                changed.push(dst);
                                consume_one = true;
                            }
                        }
                        "tnt" => {
                            let id = self.next_entity_id;
                            self.next_entity_id += 1;
                            self.entities.push(Entity {
                                id,
                                pos: [dst.x as f64 + 0.5, dst.y as f64, dst.z as f64 + 0.5],
                                vel: primed_tnt_velocity(self.world_rng_state, id),
                                kind: EntityKind::PrimedTnt { fuse: 80 },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                            if self.record_events {
                                self.events.push(SimEvent::TntIgnited { gt: self.gt, pos: dst });
                            }
                            consume_one = true;
                        }
                        s if s == "arrow" || s == "spectral_arrow" || s == "tipped_arrow" || s.starts_with("tipped_arrow_") => {
                            let id = self.next_entity_id;
                            self.next_entity_id += 1;
                            self.entities.push(Entity {
                                id,
                                pos: [dst.x as f64 + 0.5, dst.y as f64 + 0.5, dst.z as f64 + 0.5],
                                vel: [dx as f64 * 1.1, dy as f64 * 1.1 + 0.05, dz as f64 * 1.1],
                                kind: EntityKind::Arrow { stuck: false },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                            if s == "spectral_arrow" {
                                self.entity_meta.entry(id).or_default().arrow_is_spectral = true;
                                self.entity_meta_flags |= EM_HAS_STATUS;
                            } else if let Some(eff) = s.strip_prefix("tipped_arrow_") {
                                self.entity_meta.entry(id).or_default().potion_effect = Some(eff.to_string());
                                self.entity_meta_flags |= EM_HAS_STATUS;
                            }
                            self.emit_vibration(pos, VIB_PROJECTILE_SHOOT);
                            consume_one = true;
                        }
                        "trident" | "egg" | "snowball" | "ender_pearl" | "wind_charge" => {
                            let pk = ProjectileKind::from_str(&item_name).unwrap();
                            let id = self.next_entity_id;
                            self.next_entity_id += 1;
                            let spd = if pk == ProjectileKind::WindCharge { 1.1 } else { 0.9 };
                            let lift = if pk == ProjectileKind::WindCharge { 0.0 } else { 0.06 };
                            self.entities.push(Entity {
                                id,
                                pos: [dst.x as f64 + 0.5, dst.y as f64 + 0.5, dst.z as f64 + 0.5],
                                vel: [dx as f64 * spd, dy as f64 * spd + lift, dz as f64 * spd],
                                kind: EntityKind::Projectile { kind: pk, stuck: false },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                            self.emit_vibration(pos, VIB_PROJECTILE_SHOOT);
                            if pk == ProjectileKind::Trident {
                                // Stands in for a player throw in storm rigs: these tridents have Channeling.
                                self.entity_meta.entry(id).or_default().trident_channeling = true;
                            }
                            if pk == ProjectileKind::EnderPearl {
                                self.entity_presence_mask |= EPM_ENDER_PEARL;
                                if self.rules.ender_pearl_loads_chunks {
                                    self.refresh_loaded_chunks();
                                }
                            }
                            consume_one = true;
                        }
                        "minecart" | "hopper_minecart" | "chest_minecart" | "tnt_minecart" | "furnace_minecart" => {
                            let mk = MinecartKind::from_str(&item_name).unwrap_or(MinecartKind::Normal);
                            if mk != MinecartKind::Furnace || self.rules.has_furnace_minecart {
                                let rail_pos_axis = match get_block(&self.blocks, dst) {
                                    Block::Rail { axis, .. } => Some((dst, *axis)),
                                    b if b.is_air() => match get_block(&self.blocks, dst.offset(Dir::Down)) {
                                        Block::Rail { axis, .. } => Some((dst.offset(Dir::Down), *axis)),
                                        _ => None,
                                    },
                                    _ => None,
                                };
                                if let Some((rp, axis)) = rail_pos_axis {
                                    let id = self.next_entity_id;
                                    self.next_entity_id += 1;
                                    self.entities.push(Entity::new_minecart(
                                        id,
                                        [rp.x as f64 + 0.5, rp.y as f64 + 0.0625, rp.z as f64 + 0.5],
                                        [0.0, 0.0, 0.0],
                                        axis,
                                        mk,
                                    ));
                                    consume_one = true;
                                }
                            }
                        }
                        "glowstone" => {
                            let cur_ch = match get_block(&self.blocks, dst) {
                                Block::Custom { id, props, .. } if id == "respawn_anchor" => {
                                    props.get("charges").and_then(|s| s.parse::<u8>().ok()).or(Some(0))
                                }
                                _ => None,
                            };
                            if let Some(ch) = cur_ch {
                                if ch < 4 {
                                    self.note_dirty_before(dst);
                                    if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&dst) {
                                        props.insert("charges".into(), (ch + 1).to_string());
                                    }
                                    self.sync_fast_cell_at(dst);
                                    self.light_cache_dirty = true;
                                    changed.push(dst);
                                    consume_one = true;
                                    trace_detail = format!("charged respawn_anchor -> {}", ch + 1);
                                }
                            }
                        }
                        s if s.starts_with("splash_") || s.starts_with("lingering_") => {
                            let mut impact = dst;
                            for step in 0..3 {
                                let p = dst.add(dx * step, dy * step, dz * step);
                                if !get_block(&self.blocks, p).is_air()
                                    || self.entities.iter().any(|e| e.alive && e.block_pos() == p)
                                {
                                    impact = p;
                                    break;
                                }
                                impact = p;
                            }
                            let ic = impact.center();
                            // Wave 19 Gap #1: Dispenser `lingering_*` spawns authentic shrinking `AreaEffectCloud`!
                            if s.starts_with("lingering_") && self.rules.has_lingering_potion {
                                let eff = s
                                    .strip_prefix("lingering_potion_")
                                    .or_else(|| s.strip_prefix("lingering_"))
                                    .unwrap_or("poison")
                                    .to_string();
                                let cid = self.next_entity_id;
                                self.next_entity_id += 1;
                                self.entities.push(crate::physics::make_area_effect_cloud(
                                    cid,
                                    ic,
                                    eff,
                                    3.0,
                                    600,
                                    10,
                                    false,
                                ));
                                self.emit_vibration(impact, VIB_PROJECTILE_LAND);
                                consume_one = true;
                                if self.record_trace {
                                    trace_detail = format!("lingering cloud {}", s);
                                }
                            } else if s == "splash_water_bottle" || s == "lingering_water_bottle" {
                                for ox in -1..=1 {
                                    for oy in -1..=1 {
                                        for oz in -1..=1 {
                                            let cp = impact.add(ox, oy, oz);
                                            match get_block(&self.blocks, cp) {
                                                Block::Custom { id, props, .. }
                                                    if matches!(id.as_str(), "campfire" | "soul_campfire")
                                                        && props.get("lit").map(String::as_str) != Some("false") =>
                                                {
                                                    self.note_dirty_before(cp);
                                                    if let Some(Block::Custom { props: mp, .. }) = self.blocks.get_mut(&cp) {
                                                        mp.insert("lit".into(), "false".into());
                                                    }
                                                    self.sync_fast_cell_at(cp);
                                                    self.light_cache_dirty = true;
                                                    changed.push(cp);
                                                }
                                                Block::Custom { id, .. } if id == "fire" || id == "soul_fire" => {
                                                    self.remove_block_sync(cp);
                                                    self.light_cache_dirty = true;
                                                    changed.push(cp);
                                                }
                                                _ => {}
                                            }
                                        }
                                    }
                                }
                                let mut tp_vibs: Vec<(Pos, u8)> = Vec::new();
                                for ent in &mut self.entities {
                                    if !ent.alive { continue; }
                                    let d2 = (ent.pos[0] - ic[0]).powi(2) + (ent.pos[1] - ic[1]).powi(2) + (ent.pos[2] - ic[2]).powi(2);
                                    if d2 <= 16.0 {
                                        let mut tp_enderman = false;
                                        if let EntityKind::Mob { mob_type, health, hurt_cooldown, on_fire, .. } = &mut ent.kind {
                                            *on_fire = 0;
                                            if matches!(mob_type, MobKind::Blaze | MobKind::Enderman | MobKind::SnowGolem | MobKind::Strider) {
                                                *health -= 1.0;
                                                *hurt_cooldown = 10;
                                                if *mob_type == MobKind::Enderman && *health > 0.0 {
                                                    tp_enderman = true;
                                                }
                                            }
                                        }
                                        if tp_enderman {
                                            try_enderman_random_teleport(
                                                ent,
                                                &self.blocks,
                                                self.rules.min_world_y,
                                                &mut self.world_rng_state,
                                                &mut tp_vibs,
                                            );
                                        }
                                    }
                                }
                                for (vp, vf) in tp_vibs {
                                    self.emit_vibration(vp, vf);
                                }
                            } else {
                                for ent in &mut self.entities {
                                    if !ent.alive { continue; }
                                    let d2 = (ent.pos[0] - ic[0]).powi(2) + (ent.pos[1] - ic[1]).powi(2) + (ent.pos[2] - ic[2]).powi(2);
                                    if d2 > 16.0 { continue; }
                                    let eid = ent.id;
                                    if let EntityKind::Mob { mob_type, health, max_health, hurt_cooldown, .. } = &mut ent.kind {
                                        let is_undead = mob_type.is_undead_mob();
                                        if s.contains("infested") && self.rules.has_trial_spawner && *mob_type != MobKind::Silverfish {
                                            let m = self.entity_meta.entry(eid).or_default();
                                            m.infested_ticks = m.infested_ticks.max(3600);
                                            self.entity_meta_flags |= EM_HAS_STATUS;
                                        } else if s.contains("oozing") && self.rules.has_trial_spawner && *mob_type != MobKind::Slime {
                                            let m = self.entity_meta.entry(eid).or_default();
                                            m.oozing_ticks = m.oozing_ticks.max(3600);
                                            self.entity_meta_flags |= EM_HAS_STATUS;
                                        } else if s.contains("weaving") && self.rules.has_trial_spawner {
                                            let m = self.entity_meta.entry(eid).or_default();
                                            m.weaving_ticks = m.weaving_ticks.max(3600);
                                            self.entity_meta_flags |= EM_HAS_STATUS;
                                        } else if s.contains("wind_charged") && self.rules.has_trial_spawner {
                                            let m = self.entity_meta.entry(eid).or_default();
                                            m.wind_charged_ticks = m.wind_charged_ticks.max(3600);
                                            self.entity_meta_flags |= EM_HAS_STATUS;
                                        } else if s.contains("weakness") {
                                            let m = self.entity_meta.entry(eid).or_default();
                                            m.weakness_ticks = m.weakness_ticks.max(1800);
                                            self.entity_meta_flags |= EM_HAS_STATUS;
                                        } else if s.contains("slowness") {
                                            let m = self.entity_meta.entry(eid).or_default();
                                            m.slowness_ticks = m.slowness_ticks.max(1800);
                                            self.entity_meta_flags |= EM_HAS_STATUS;
                                        } else if s.contains("poison") {
                                            if !crate::physics::is_poison_immune(*mob_type) {
                                                let m = self.entity_meta.entry(eid).or_default();
                                                m.poison_ticks = m.poison_ticks.max(900);
                                                self.entity_meta_flags |= EM_HAS_STATUS;
                                            }
                                        } else if s.contains("wither") {
                                            let m = self.entity_meta.entry(eid).or_default();
                                            m.wither_ticks = m.wither_ticks.max(800);
                                            self.entity_meta_flags |= EM_HAS_STATUS;
                                        } else if s.contains("harming") {
                                            if is_undead {
                                                *health = (*health + 6.0).min(*max_health);
                                            } else {
                                                // Wave 18 Gap #1: Witch has 85% magic damage resistance!
                                                let dmg = if *mob_type == MobKind::Witch { 6.0 * 0.15 } else { 6.0 };
                                                crate::physics::apply_damage_with_status(dmg, health, eid, false, &mut self.entity_meta);
                                                *hurt_cooldown = 10;
                                            }
                                        } else if s.contains("healing") {
                                            if is_undead {
                                                crate::physics::apply_damage_with_status(6.0, health, eid, false, &mut self.entity_meta);
                                                *hurt_cooldown = 10;
                                            } else {
                                                *health = (*health + 4.0).min(*max_health);
                                            }
                                        }
                                    }
                                }
                            }
                            if !consume_one {
                                self.emit_vibration(impact, VIB_PROJECTILE_LAND);
                                consume_one = true;
                                if self.record_trace {
                                    trace_detail = format!("splashed {}", s);
                                }
                            }
                        }
                        s if s == "carved_pumpkin"
                            || s.ends_with("_helmet")
                            || s.ends_with("_chestplate")
                            || s.ends_with("_leggings")
                            || s.ends_with("_boots")
                            || s.ends_with("_head")
                            || s.ends_with("_skull") =>
                        {
                            let mut built_golem = false;
                            if s == "wither_skeleton_skull" && get_block(&self.blocks, dst).is_air() {
                                let is_soul = |p: Pos| matches!(get_block(&self.blocks, p), Block::Solid { material: Material::SoulSand })
                                    || matches!(get_block(&self.blocks, p), Block::Custom { id, .. } if id == "soul_sand" || id == "soul_soil");
                                let is_skull = |p: Pos| matches!(get_block(&self.blocks, p), Block::Custom { id, .. } if id == "wither_skeleton_skull");
                                'wither_axis: for axis_x in [true, false] {
                                    let step = |p: Pos, da: i32, dy: i32| -> Pos {
                                        if axis_x { p.add(da, dy, 0) } else { p.add(0, dy, da) }
                                    };
                                    // `dst` can be the left (-1), center (0), or right (+1) skull atop the T-shape!
                                    for slot_off in [-1i32, 0, 1] {
                                        let center_top = step(dst, -slot_off, 0);
                                        let s_mid = center_top.offset(Dir::Down);
                                        let s_bot = s_mid.offset(Dir::Down);
                                        let s_l = step(s_mid, -1, 0);
                                        let s_r = step(s_mid, 1, 0);
                                        let a_l = s_l.offset(Dir::Down);
                                        let a_r = s_r.offset(Dir::Down);
                                        if !(is_soul(s_mid) && is_soul(s_bot) && is_soul(s_l) && is_soul(s_r)
                                            && get_block(&self.blocks, a_l).is_air()
                                            && get_block(&self.blocks, a_r).is_air())
                                        {
                                            continue;
                                        }
                                        let sk_positions = [step(center_top, -1, 0), center_top, step(center_top, 1, 0)];
                                        let other_skulls_ok = sk_positions.iter().all(|&sp| sp == dst || is_skull(sp));
                                        if other_skulls_ok {
                                            for bp in [s_mid, s_bot, s_l, s_r] {
                                                self.remove_block_sync(bp);
                                                changed.push(bp);
                                            }
                                            for sp in sk_positions {
                                                if sp != dst {
                                                    self.remove_block_sync(sp);
                                                    changed.push(sp);
                                                }
                                            }
                                            let wid = self.next_entity_id;
                                            self.next_entity_id += 1;
                                            let max_hp = if self.rules.version.is_bedrock() { 600.0 } else { 300.0 };
                                            self.entities.push(Entity {
                                                id: wid,
                                                pos: [s_bot.x as f64 + 0.5, s_bot.y as f64 + 0.05, s_bot.z as f64 + 0.5],
                                                vel: [0.0, 0.0, 0.0],
                                                kind: EntityKind::Mob {
                                                    mob_type: MobKind::Wither,
                                                    health: max_hp,
                                                    max_health: max_hp,
                                                    sheared: false,
                                                    baby: false,
                                                    ai_timer: 0,
                                                    fall_distance: 0.0,
                                                    hurt_cooldown: 0,
                                                    on_fire: 0,
                                                },
                                                age: 0,
                                                on_ground: false,
                                                alive: true,
                                            });
                                            let wm = self.entity_meta.entry(wid).or_default();
                                            wm.wither_invuln_ticks = 220;
                                            self.entity_meta_flags |= EM_HAS_STATUS;
                                            built_golem = true;
                                            consume_one = true;
                                            trace_detail = "constructed Wither boss (220 GT invuln)".into();
                                            self.emit_vibration(s_bot, VIB_BLOCK_CHANGE);
                                            break 'wither_axis;
                                        }
                                    }
                                }
                            }
                            if s == "carved_pumpkin" && get_block(&self.blocks, dst).is_air() {
                                let d1 = dst.offset(Dir::Down);
                                let d2 = d1.offset(Dir::Down);
                                let is_snow = |p: Pos| matches!(get_block(&self.blocks, p), Block::Custom { id, .. } if id == "snow_block");
                                let is_iron = |p: Pos| matches!(get_block(&self.blocks, p), Block::Solid { material: Material::IronBlock })
                                    || matches!(get_block(&self.blocks, p), Block::Custom { id, .. } if id == "iron_block");
                                if is_snow(d1) && is_snow(d2) {
                                    self.remove_block_sync(d1);
                                    self.remove_block_sync(d2);
                                    changed.push(d1);
                                    changed.push(d2);
                                    let gid = self.next_entity_id;
                                    self.next_entity_id += 1;
                                    self.entities.push(Entity::new_mob(
                                        gid,
                                        [d2.x as f64 + 0.5, d2.y as f64 + 0.05, d2.z as f64 + 0.5],
                                        [0.0, 0.0, 0.0],
                                        MobKind::SnowGolem,
                                    ));
                                    built_golem = true;
                                    consume_one = true;
                                    trace_detail = "constructed snow_golem".into();
                                } else if is_iron(d1) && is_iron(d2) {
                                    let arms = if is_iron(d1.offset(Dir::East)) && is_iron(d1.offset(Dir::West)) {
                                        Some((d1.offset(Dir::East), d1.offset(Dir::West)))
                                    } else if is_iron(d1.offset(Dir::North)) && is_iron(d1.offset(Dir::South)) {
                                        Some((d1.offset(Dir::North), d1.offset(Dir::South)))
                                    } else {
                                        None
                                    };
                                    if let Some((a1, a2)) = arms {
                                        for bp in [d1, d2, a1, a2] {
                                            self.remove_block_sync(bp);
                                            changed.push(bp);
                                        }
                                        let gid = self.next_entity_id;
                                        self.next_entity_id += 1;
                                        self.entities.push(Entity::new_mob(
                                            gid,
                                            [d2.x as f64 + 0.5, d2.y as f64 + 0.05, d2.z as f64 + 0.5],
                                            [0.0, 0.0, 0.0],
                                            MobKind::IronGolem,
                                        ));
                                        built_golem = true;
                                        consume_one = true;
                                        trace_detail = "constructed iron_golem".into();
                                    }
                                } else if self.rules.has_shelf_and_copper_golem {
                                    // Java 26.1 Copper Golem construction: carved_pumpkin on any copper block -> matching copper_chest + CopperGolem!
                                    let copper_spec: Option<(u8, bool, &'static str)> = match get_block(&self.blocks, d1) {
                                        Block::Custom { id, .. } => match id.as_str() {
                                            "copper_block" => Some((0, false, "copper_chest")),
                                            "exposed_copper" => Some((1, false, "exposed_copper_chest")),
                                            "weathered_copper" => Some((2, false, "weathered_copper_chest")),
                                            "oxidized_copper" => Some((3, false, "oxidized_copper_chest")),
                                            "waxed_copper_block" => Some((0, true, "waxed_copper_chest")),
                                            "waxed_exposed_copper" => Some((1, true, "waxed_exposed_copper_chest")),
                                            "waxed_weathered_copper" => Some((2, true, "waxed_weathered_copper_chest")),
                                            "waxed_oxidized_copper" => Some((3, true, "waxed_oxidized_copper_chest")),
                                            _ => None,
                                        },
                                        _ => None,
                                    };
                                    if let Some((ox, waxed, chest_id)) = copper_spec {
                                        let mut cp = BTreeMap::new();
                                        let cf = if facing.is_horizontal() { facing.opposite().as_str() } else { "north" };
                                        cp.insert("facing".into(), cf.into());
                                        cp.insert("type".into(), "single".into());
                                        self.set_block_sync(d1, Block::custom(chest_id, cp));
                                        self.inventories.insert(d1, Inventory::new(27));
                                        self.has_chests = true;
                                        if !waxed && ox < 3 {
                                            self.has_random_tickables = true;
                                            self.rt_cache_dirty = true;
                                        }
                                        changed.push(d1);
                                        let gid = self.next_entity_id;
                                        self.next_entity_id += 1;
                                        self.entities.push(Entity::new_mob(
                                            gid,
                                            [dst.x as f64 + 0.5, dst.y as f64 + 0.05, dst.z as f64 + 0.5],
                                            [0.0, 0.0, 0.0],
                                            MobKind::CopperGolem,
                                        ));
                                        let m = self.entity_meta.entry(gid).or_default();
                                        m.copper_oxidation = ox;
                                        m.copper_waxed = waxed;
                                        m.copper_ox_timer = 0;
                                        built_golem = true;
                                        consume_one = true;
                                        trace_detail = format!("constructed copper_golem + {}", chest_id);
                                    }
                                }
                            }
                            if !built_golem {
                                let (arm_pts, tough_pts): (f32, f32) = if s.starts_with("netherite_") {
                                    let a = if s.ends_with("_chestplate") { 8.0 } else if s.ends_with("_leggings") { 6.0 } else { 3.0 };
                                    (a, 3.0)
                                } else if s.starts_with("diamond_") {
                                    let a = if s.ends_with("_chestplate") { 8.0 } else if s.ends_with("_leggings") { 6.0 } else { 3.0 };
                                    (a, 2.0)
                                } else if s.starts_with("iron_") {
                                    let a = if s.ends_with("_chestplate") { 6.0 } else if s.ends_with("_leggings") { 5.0 } else { 2.0 };
                                    (a, 0.0)
                                } else if s.starts_with("golden_") || s.starts_with("chainmail_") {
                                    let a = if s.ends_with("_chestplate") { 5.0 } else if s.ends_with("_leggings") { 4.0 } else { 1.0 };
                                    (a, 0.0)
                                } else if s.starts_with("leather_") {
                                    let a = if s.ends_with("_chestplate") { 3.0 } else if s.ends_with("_leggings") { 2.0 } else { 1.0 };
                                    (a, 0.0)
                                } else {
                                    (0.0, 0.0)
                                };
                                let target_eid = self.entities.iter().find_map(|e| {
                                    if e.alive
                                        && e.block_pos() == dst
                                        && matches!(e.kind, EntityKind::ArmorStand | EntityKind::Mob { .. })
                                    {
                                        Some(e.id)
                                    } else {
                                        None
                                    }
                                });
                                if let Some(eid) = target_eid {
                                    let meta = self.entity_meta.entry(eid).or_default();
                                    meta.armor = (meta.armor + arm_pts).min(20.0);
                                    meta.armor_toughness = (meta.armor_toughness + tough_pts).min(12.0);
                                    if s == "carved_pumpkin" || s.ends_with("_helmet") || s.ends_with("_head") || s.ends_with("_skull") {
                                        meta.helmet = Some(s.to_string());
                                        meta.helmet_durability = helmet_default_durability(s);
                                    }
                                    if s.starts_with("golden_") {
                                        meta.gold_armor_pieces = meta.gold_armor_pieces.saturating_add(1).min(4);
                                        self.entity_meta_flags |= EM_HAS_STATUS;
                                    }
                                    if s.starts_with("leather_") {
                                        meta.leather_armor_pieces = meta.leather_armor_pieces.saturating_add(1).min(4);
                                        self.entity_meta_flags |= EM_HAS_STATUS;
                                    }
                                    if s.ends_with("_boots") {
                                        meta.boots = Some(s.to_string());
                                        self.entity_meta_flags |= EM_HAS_STATUS;
                                    }
                                    consume_one = true;
                                    trace_detail = format!("equipped {} on entity {}", s, eid);
                                }
                            }
                        }
                        s if s == "chest_boat" || s.ends_with("_chest_boat") => {
                            if self.rules.has_chest_boat {
                                let wood = s.strip_suffix("_chest_boat").unwrap_or("oak").to_string();
                                let id = self.next_entity_id;
                                self.next_entity_id += 1;
                                self.entities.push(Entity::new_chest_boat(
                                    id,
                                    [dst.x as f64 + 0.5, dst.y as f64 + 0.1, dst.z as f64 + 0.5],
                                    [dx as f64 * 0.15, 0.0, dz as f64 * 0.15],
                                    wood,
                                ));
                                consume_one = true;
                            }
                        }
                        s if s == "boat" || s.ends_with("_boat") => {
                            let wood = s.strip_suffix("_boat").unwrap_or("oak").to_string();
                            let id = self.next_entity_id;
                            self.next_entity_id += 1;
                            self.entities.push(Entity {
                                id,
                                pos: [dst.x as f64 + 0.5, dst.y as f64 + 0.1, dst.z as f64 + 0.5],
                                vel: [dx as f64 * 0.15, 0.0, dz as f64 * 0.15],
                                kind: EntityKind::Boat { wood, inventory: None },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                            consume_one = true;
                        }
                        "armor_stand" => {
                            let id = self.next_entity_id;
                            self.next_entity_id += 1;
                            self.entities.push(Entity {
                                id,
                                pos: [dst.x as f64 + 0.5, dst.y as f64 + 0.05, dst.z as f64 + 0.5],
                                vel: [0.0, 0.0, 0.0],
                                kind: EntityKind::ArmorStand,
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                            consume_one = true;
                        }
                        s if s.ends_with("_spawn_egg") => {
                            if let Some(mk) = MobKind::from_str(s) {
                                let id = self.next_entity_id;
                                self.next_entity_id += 1;
                                self.entities.push(Entity::new_mob(
                                    id,
                                    [dst.x as f64 + 0.5, dst.y as f64 + 0.05, dst.z as f64 + 0.5],
                                    [0.0, 0.0, 0.0],
                                    mk,
                                ));
                                consume_one = true;
                            }
                        }
                        _ => {
                            let id = self.next_entity_id;
                            self.next_entity_id += 1;
                            self.entities.push(Entity {
                                id,
                                pos: [dst.x as f64 + 0.5, dst.y as f64 + 0.3, dst.z as f64 + 0.5],
                                vel: [dx as f64 * 0.25, dy as f64 * 0.2 + 0.08, dz as f64 * 0.25],
                                kind: EntityKind::Item {
                                    name: item_name.clone(),
                                    count: 1,
                                },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                            consume_one = true;
                        }
                    }

                    if let Some(new_item) = replace_with {
                        let mut overflow_drop = false;
                        if let Some(inv) = self.inventories.get_mut(&pos) {
                            let cur_cnt = inv
                                .slots
                                .get(slot_idx)
                                .and_then(|s| s.as_ref())
                                .map(|st| st.count)
                                .unwrap_or(1);
                            if cur_cnt <= 1 {
                                inv.set_slot(slot_idx, Some(ItemStack::new(new_item, 1)));
                            } else {
                                // Preserve remaining stack (e.g. 16 empty buckets or 64 glass bottles!) and insert 1 replacement!
                                if let Some(st) = inv.slots.get_mut(slot_idx).and_then(|s| s.as_mut()) {
                                    st.count -= 1;
                                }
                                let ms = default_max_stack(new_item);
                                if !inv.insert_one(new_item, ms) {
                                    overflow_drop = true;
                                }
                            }
                        }
                        if overflow_drop {
                            let id = self.next_entity_id;
                            self.next_entity_id += 1;
                            self.entities.push(Entity {
                                id,
                                pos: [dst.x as f64 + 0.5, dst.y as f64 + 0.35, dst.z as f64 + 0.5],
                                vel: [dx as f64 * 0.22, dy as f64 * 0.18 + 0.08, dz as f64 * 0.22],
                                kind: EntityKind::Item {
                                    name: new_item.into(),
                                    count: 1,
                                },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                        }
                    } else if consume_one {
                        if let Some(inv) = self.inventories.get_mut(&pos) {
                            if let Some(st) = inv.slots.get_mut(slot_idx).and_then(|s| s.as_mut()) {
                                st.count = st.count.saturating_sub(1);
                                if st.count == 0 {
                                    inv.slots[slot_idx] = None;
                                }
                            }
                        }
                    }
                    self.note_dirty_before(pos);
                    if let (Some(blk), Some(inv)) = (self.blocks.get_mut(&pos), self.inventories.get(&pos)) {
                        sync_block_from_inventory(blk, inv);
                    }
                    trace_sim!(self, 1, pos, "dispenser", trace_detail, causes);
                    if !changed.is_empty() {
                        if self.has_dust && !self.fast_grid_valid {
                            for &cp in &changed {
                                self.mark_dust_dirty_if_near(cp);
                            }
                        }
                        self.propagate_instant(&changed, true);
                    }
                    // Dispenser inventory change updates Comparators without emitting a spurious 2nd Observer pulse at T+4!
                    self.hoppers_need_wake = true;
        self.all_hoppers_sleeping = false;
                    self.propagate_instant_ex(&[pos], true, false);
                    return;
                }

                if items == 0 && payload != DispenserPayload::EmptyBucket {
                    return;
                }
                match payload {
                    DispenserPayload::Tnt => {
                        let id = self.next_entity_id;
                        self.next_entity_id += 1;
                        self.entities.push(Entity {
                            id,
                            pos: [dst.x as f64 + 0.5, dst.y as f64, dst.z as f64 + 0.5],
                            vel: primed_tnt_velocity(self.world_rng_state, id),
                            kind: EntityKind::PrimedTnt { fuse: 80 },
                            age: 0,
                            on_ground: false,
                            alive: true,
                        });
                        self.note_dirty_before(pos);
                        if let Some(Block::Dispenser { items: i, .. }) = self.blocks.get_mut(&pos) {
                            *i = i.saturating_sub(1);
                        }
                        if self.record_events {
                            self.events.push(SimEvent::TntIgnited { gt: self.gt, pos: dst });
                        }
                    }
                    DispenserPayload::Arrows => {
                        let id = self.next_entity_id;
                        self.next_entity_id += 1;
                        self.entities.push(Entity {
                            id,
                            pos: [dst.x as f64 + 0.5, dst.y as f64 + 0.5, dst.z as f64 + 0.5],
                            vel: [dx as f64 * 1.1, dy as f64 * 1.1 + 0.05, dz as f64 * 1.1],
                            kind: EntityKind::Arrow { stuck: false },
                            age: 0,
                            on_ground: false,
                            alive: true,
                        });
                        self.note_dirty_before(pos);
                        if let Some(Block::Dispenser { items: i, .. }) = self.blocks.get_mut(&pos) {
                            *i = i.saturating_sub(1);
                        }
                        self.emit_vibration(pos, VIB_PROJECTILE_SHOOT);
                    }
                    DispenserPayload::WaterBucket => {
                        let dst_blk = get_block(&self.blocks, dst).clone();
                        if dst_blk.is_air() || dst_blk.is_water_breakable_in(self.rules) {
                            self.set_block_sync(dst, Block::Fluid { kind: FluidKind::Water, level: 0 });
                            self.waterlogged.remove(&dst);
                            self.has_fluids = true;
                            self.note_dirty_before(pos);
                            if let Some(Block::Dispenser { payload: pl, .. }) = self.blocks.get_mut(&pos) {
                                *pl = DispenserPayload::EmptyBucket;
                            }
                            changed.push(dst);
                        } else if dst_blk.is_waterloggable_in(self.rules)
                            && !dst_blk.is_waterlogged()
                            && !self.waterlogged.contains(&dst)
                        {
                            if matches!(dst_blk, Block::Custom { .. }) {
                                self.note_dirty_before(dst);
                                if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&dst) {
                                    props.insert("waterlogged".into(), "true".into());
                                }
                                self.sync_fast_cell_at(dst);
                            } else {
                                self.waterlogged.insert(dst);
                            }
                            self.has_fluids = true;
                            self.note_dirty_before(pos);
                            if let Some(Block::Dispenser { payload: pl, .. }) = self.blocks.get_mut(&pos) {
                                *pl = DispenserPayload::EmptyBucket;
                            }
                            changed.push(dst);
                        }
                    }
                    DispenserPayload::LavaBucket => {
                        if get_block(&self.blocks, dst).is_air() {
                            self.set_block_sync(dst, Block::Fluid { kind: FluidKind::Lava, level: 0 });
                            self.has_fluids = true;
                            self.note_dirty_before(pos);
                            if let Some(Block::Dispenser { payload: pl, .. }) = self.blocks.get_mut(&pos) {
                                *pl = DispenserPayload::EmptyBucket;
                            }
                            changed.push(dst);
                        }
                    }
                    DispenserPayload::EmptyBucket => {
                        if self.waterlogged.remove(&dst) {
                            self.note_dirty_before(pos);
                            if let Some(Block::Dispenser { payload: pl, .. }) = self.blocks.get_mut(&pos) {
                                *pl = DispenserPayload::WaterBucket;
                            }
                            changed.push(dst);
                        } else {
                            match get_block(&self.blocks, dst).clone() {
                                Block::Fluid { kind: FluidKind::Water, level: 0 } | Block::BubbleColumn { .. } => {
                                    self.remove_block_sync(dst);
                                    self.note_dirty_before(pos);
                                    if let Some(Block::Dispenser { payload: pl, .. }) = self.blocks.get_mut(&pos) {
                                        *pl = DispenserPayload::WaterBucket;
                                    }
                                    changed.push(dst);
                                }
                                Block::Fluid { kind: FluidKind::Lava, level: 0 } => {
                                    self.remove_block_sync(dst);
                                    self.note_dirty_before(pos);
                                    if let Some(Block::Dispenser { payload: pl, .. }) = self.blocks.get_mut(&pos) {
                                        *pl = DispenserPayload::LavaBucket;
                                    }
                                    changed.push(dst);
                                }
                                b if b.is_waterlogged() => {
                                    self.note_dirty_before(dst);
                                    if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&dst) {
                                        props.insert("waterlogged".into(), "false".into());
                                    }
                                    self.sync_fast_cell_at(dst);
                                    self.note_dirty_before(pos);
                                    if let Some(Block::Dispenser { payload: pl, .. }) = self.blocks.get_mut(&pos) {
                                        *pl = DispenserPayload::WaterBucket;
                                    }
                                    changed.push(dst);
                                }
                                _ => {}
                            }
                        }
                    }
                    DispenserPayload::Items => {
                        let id = self.next_entity_id;
                        self.next_entity_id += 1;
                        self.entities.push(Entity {
                            id,
                            pos: [dst.x as f64 + 0.5, dst.y as f64 + 0.3, dst.z as f64 + 0.5],
                            vel: [dx as f64 * 0.25, dy as f64 * 0.2 + 0.08, dz as f64 * 0.25],
                            kind: EntityKind::Item { name: "item".into(), count: 1 },
                            age: 0,
                            on_ground: false,
                            alive: true,
                        });
                        self.note_dirty_before(pos);
                        if let Some(Block::Dispenser { items: i, .. }) = self.blocks.get_mut(&pos) {
                            *i = i.saturating_sub(1);
                        }
                    }
                }
                if !changed.is_empty() {
                    if self.has_dust {
                        self.dust_graph_dirty = true;
                    }
                    self.propagate_instant(&changed, true);
                }
                self.propagate_instant_ex(&[pos], true, false);
            }
            TickKind::CrafterFire => {
                if !self.rules.has_crafter {
                    return;
                }
                // A crafter without a direction is `north_up`, the game's default state.
                let out_dir: Dir = match self.blocks.get(&pos) {
                    Some(Block::Container { kind: ContainerKind::Crafter, .. }) => Dir::North,
                    Some(Block::Custom { id, props, .. }) if id == "crafter" => {
                        crafter_custom_facing(props).unwrap_or(Dir::North)
                    }
                    _ => return,
                };
                let recipe = self.inventories.get(&pos).and_then(|inv| inv.match_crafter_recipe());
                let Some((out_item, out_count)) = recipe else {
                    return;
                };
                let remainders = if let Some(inv) = self.inventories.get_mut(&pos) {
                    inv.consume_crafter_ingredients_with_remainders()
                } else {
                    Vec::new()
                };
                self.note_dirty_before(pos);
                let mut crafter_bs_changed = false;
                if let (Some(blk), Some(inv)) = (self.blocks.get_mut(&pos), self.inventories.get(&pos)) {
                    sync_block_from_inventory(blk, inv);
                    if let Block::Custom { id, props, .. } = blk {
                        if id == "crafter" {
                            props.insert("crafting".into(), "true".into());
                            crafter_bs_changed = true;
                        }
                    }
                }
                if crafter_bs_changed {
                    self.sync_fast_cell_at(pos);
                    self.schedule_tick(pos, TickKind::CrafterDone, 6, 0);
                }

                // It hands its product to the container in front of it, or throws it out there.
                let front = pos.offset(out_dir);
                let target_dst = (!chest_closed_to_hoppers(&self.blocks, front, self.rules)
                    && self.blocks.get(&front).and_then(Inventory::slot_spec_for_block).is_some())
                .then_some(front);

                let mut changed = vec![pos];
                let mut dst_bs_changed = false;
                let mut outputs_to_deliver: Vec<(&'static str, u16)> = Vec::with_capacity(1 + remainders.len());
                outputs_to_deliver.push((out_item, out_count));
                outputs_to_deliver.extend(remainders);

                for (deliver_item, deliver_count) in outputs_to_deliver {
                    let ms = default_max_stack(deliver_item);
                    let mut leftover = deliver_count;
                    if let Some(dst) = target_dst {
                        let partner_opt = double_chest_partner(&self.blocks, dst);
                        let mut targets_buf = [dst, dst];
                        let mut n_targets = 1usize;
                        if let Some(partner) = partner_opt {
                            targets_buf[1] = partner;
                            n_targets = 2;
                        }
                        for &tdst in &targets_buf[..n_targets] {
                            if leftover == 0 {
                                break;
                            }
                            if let Some(dst_blk) = self.blocks.get(&tdst).cloned() {
                                if !self.inventories.contains_key(&tdst) {
                                    if let Some(new_inv) = Inventory::for_block(&dst_blk) {
                                        self.inventories.insert(tdst, new_inv);
                                    }
                                }
                                let mut inserted_any = false;
                                while leftover > 0 {
                                    let st = ItemStack {
                                        item: deliver_item.into(),
                                        count: 1,
                                        max_stack: ms,
                                        contents: None,
                                    };
                                    let can_put = match (self.blocks.get(&tdst), self.inventories.get(&tdst)) {
                                        (Some(db), Some(di)) => can_insert_worldly(db, di, out_dir, &st),
                                        _ => false,
                                    };
                                    if !can_put {
                                        break;
                                    }
                                    self.note_dirty_before(tdst);
                                    if let (Some(db), Some(di)) = (self.blocks.get_mut(&tdst), self.inventories.get_mut(&tdst)) {
                                        let (ok, bs_ch) = insert_one_worldly(db, di, out_dir, st);
                                        if !ok {
                                            break;
                                        }
                                        if bs_ch {
                                            dst_bs_changed = true;
                                        }
                                        leftover -= 1;
                                        inserted_any = true;
                                    } else {
                                        break;
                                    }
                                }
                                if inserted_any {
                                    if dst_bs_changed {
                                        self.sync_fast_cell_at(tdst);
                                    }
                                    if !changed.contains(&tdst) {
                                        changed.push(tdst);
                                    }
                                    if let Some(partner) = partner_opt {
                                        if !changed.contains(&partner) {
                                            changed.push(partner);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    // Also insert into Chest/Hopper Minecart or Chest Boat in front of the Crafter!
                    if leftover > 0 && !self.entities.is_empty() {
                        let front_bp = pos.offset(out_dir);
                        for ent in &mut self.entities {
                            if leftover == 0 {
                                break;
                            }
                            if !entity_container_intersects_block(ent, front_bp) {
                                continue;
                            }
                            if let Some(minv) = entity_inventory_mut(ent) {
                                let ins = minv.insert_many(deliver_item, leftover, ms);
                                leftover -= ins;
                            }
                        }
                    }
                    if leftover > 0 {
                        let drop_bp = pos.offset(out_dir);
                        let (dx, dy, dz) = out_dir.delta();
                        let id = self.next_entity_id;
                        self.next_entity_id += 1;
                        self.entities.push(Entity {
                            id,
                            pos: [drop_bp.x as f64 + 0.5, drop_bp.y as f64 + 0.35, drop_bp.z as f64 + 0.5],
                            vel: [dx as f64 * 0.22, dy as f64 * 0.2 + 0.1, dz as f64 * 0.22],
                            kind: EntityKind::Item {
                                name: deliver_item.into(),
                                count: leftover,
                            },
                            age: 0,
                            on_ground: false,
                            alive: true,
                        });
                    }
                }
                if self.record_events {
                    self.events.push(SimEvent::CrafterCraft {
                        gt: self.gt,
                        pos,
                        item: out_item.into(),
                        count: out_count,
                    });
                }
                trace_sim!(self, 
                    1,
                    pos,
                    "crafter",
                    format!("crafted {}x {}", out_count, out_item),
                    causes,
                );
                self.hoppers_need_wake = true;
        self.all_hoppers_sleeping = false;
                self.propagate_instant_ex(&changed, true, crafter_bs_changed || dst_bs_changed);
            }
            TickKind::CrafterDone => {
                if let Some(Block::Custom { id, props, .. }) = self.blocks.get_mut(&pos) {
                    if id == "crafter" && props.get("crafting").map(String::as_str) == Some("true") {
                        self.note_dirty_before(pos);
                        if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&pos) {
                            props.insert("crafting".into(), "false".into());
                        }
                        self.sync_fast_cell_at(pos);
                        self.propagate_instant(&[pos], true);
                    }
                }
            }
            TickKind::TripwireHookOff => {
                let mut hook_ch = Vec::new();
                self.sync_tripwire_line_from_hook(pos, &mut hook_ch, false, false);
                if !hook_ch.is_empty() {
                    for &hp in &hook_ch {
                        self.emit_vibration(hp, VIB_DEACTIVATE);
                    }
                    self.propagate_instant(&hook_ch, true);
                }
            }
            TickKind::SculkOff => {
                match self.blocks.get(&pos) {
                    Some(Block::SculkSensor { .. }) => {
                        self.note_dirty_before(pos);
                        if let Some(Block::SculkSensor {
                            power,
                            frequency,
                            cooldown,
                            ..
                        }) = self.blocks.get_mut(&pos)
                        {
                            *power = 0;
                            *frequency = 0;
                            *cooldown = 10;
                        }
                        self.sync_fast_cell_at(pos);
                        self.schedule_tick(pos, TickKind::SculkCooldownEnd, 10, 0);
                        self.propagate_instant(&[pos], true);
                        self.propagate_instant_ex(&[pos.offset(Dir::Down)], true, false);
                    }
                    Some(Block::Custom { id, .. })
                        if id == "sculk_sensor" || id == "calibrated_sculk_sensor" =>
                    {
                        self.note_dirty_before(pos);
                        if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&pos) {
                            props.insert("power".into(), "0".into());
                            props.insert("frequency".into(), "0".into());
                            props.insert("sculk_sensor_phase".into(), "cooldown".into());
                        }
                        self.sync_fast_cell_at(pos);
                        self.schedule_tick(pos, TickKind::SculkCooldownEnd, 10, 0);
                        self.propagate_instant(&[pos], true);
                        self.propagate_instant_ex(&[pos.offset(Dir::Down)], true, false);
                    }
                    _ => {}
                }
            }
            TickKind::SculkCooldownEnd => {
                match self.blocks.get(&pos) {
                    Some(Block::SculkSensor { cooldown, .. }) if *cooldown > 0 => {
                        self.note_dirty_before(pos);
                        if let Some(Block::SculkSensor { cooldown, .. }) = self.blocks.get_mut(&pos) {
                            *cooldown = 0;
                        }
                        self.sync_fast_cell_at(pos);
                        // Exact vanilla 3rd Observer pulse (`cooldown -> inactive` phase blockstate transition!)
                        self.propagate_instant(&[pos], true);
                    }
                    Some(Block::Custom { id, props, .. })
                        if (id == "sculk_sensor" || id == "calibrated_sculk_sensor")
                            && props.get("sculk_sensor_phase").map(String::as_str) == Some("cooldown") =>
                    {
                        self.note_dirty_before(pos);
                        if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&pos) {
                            props.insert("sculk_sensor_phase".into(), "inactive".into());
                        }
                        self.sync_fast_cell_at(pos);
                        self.propagate_instant(&[pos], true);
                    }
                    _ => {}
                }
            }
            TickKind::ComposterReady => {
                let mut became_ready = false;
                self.note_dirty_before(pos);
                match self.blocks.get_mut(&pos) {
                    Some(Block::Container { kind: ContainerKind::Composter, signal, .. }) if *signal == 7 => {
                        *signal = 8;
                        became_ready = true;
                    }
                    Some(Block::Custom { id, props, .. }) if id == "composter" && props.get("level").map(String::as_str) == Some("7") => {
                        props.insert("level".into(), "8".into());
                        became_ready = true;
                    }
                    _ => {}
                }
                if became_ready {
                    self.hoppers_need_wake = true;
        self.all_hoppers_sleeping = false;
                    self.sync_fast_cell_at(pos);
                    trace_sim!(self, 1, pos, "composter", "level 7 -> 8 (bone_meal ready)", causes);
                    self.propagate_instant(&[pos], true);
                }
            }
            TickKind::TargetOff => {
                let was_pow = matches!(self.blocks.get(&pos), Some(Block::Target { power }) if *power != 0);
                if was_pow {
                    self.note_dirty_before(pos);
                    if let Some(Block::Target { power }) = self.blocks.get_mut(&pos) {
                        *power = 0;
                    }
                    self.sync_fast_cell_at(pos);
                    trace_sim!(self, 1, pos, "target", "power -> 0", causes);
                    self.propagate_instant(&[pos], true);
                }
            }
            TickKind::LightningRodOff => {
                let was_pow = matches!(
                    self.blocks.get(&pos),
                    Some(b) if b.is_lightning_rod()
                        && matches!(b, Block::Custom { props, .. } if props.get("powered").map(String::as_str) == Some("true"))
                );
                if was_pow {
                    self.note_dirty_before(pos);
                    if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&pos) {
                        props.insert("powered".into(), "false".into());
                    }
                    self.sync_fast_cell_at(pos);
                    self.propagate_instant(&[pos], true);
                }
            }
            TickKind::LecternPulseOff => {
                let was_pow = matches!(
                    self.blocks.get(&pos),
                    Some(Block::Custom { id, props, .. }) if id == "lectern" && props.get("powered").map(String::as_str) == Some("true")
                ) || matches!(
                    self.blocks.get(&pos),
                    Some(Block::Container { kind: ContainerKind::Lectern, items, .. }) if *items > 0
                );
                if was_pow {
                    self.note_dirty_before(pos);
                    match self.blocks.get_mut(&pos) {
                        Some(Block::Custom { props, .. }) => {
                            props.insert("powered".into(), "false".into());
                        }
                        Some(Block::Container { kind: ContainerKind::Lectern, items, .. }) => {
                            *items = 0;
                        }
                        _ => {}
                    }
                    self.sync_fast_cell_at(pos);
                    self.propagate_instant(&[pos], true);
                }
            }
            TickKind::LeafDistance => {
                if self.step_leaf_distance_fast(pos) {
                    trace_sim!(self, 1, pos, "leafstone", "distance updated", causes);
                    self.propagate_instant(&[pos], true);
                }
            }
            TickKind::GravityFall => {
                let Some(kind) = self.blocks.get(&pos).and_then(gravity_kind_of) else { return };
                if !gravity_unsupported(&self.blocks, pos, kind) {
                    return;
                }
                // A stalactite comes down whole; everything else falls one block at a time.
                let mut fallen = vec![pos];
                while kind == GravityKind::PointedDripstone {
                    let next = fallen[fallen.len() - 1].offset(Dir::Down);
                    if self.blocks.get(&next).and_then(gravity_kind_of) != Some(kind) {
                        break;
                    }
                    fallen.push(next);
                }
                for &p in &fallen {
                    self.remove_block_sync(p);
                    let id = self.next_entity_id;
                    self.next_entity_id += 1;
                    self.entities.push(Entity {
                        id,
                        pos: [p.x as f64 + 0.5, p.y as f64 + self.rules.version.falling_block_lift(), p.z as f64 + 0.5],
                        vel: [0.0, 0.0, 0.0],
                        kind: EntityKind::FallingBlock { kind },
                        age: 0,
                        on_ground: false,
                        alive: true,
                    });
                }
                trace_sim!(self, 1, pos, "gravity", "falling_block", causes);
                self.propagate_instant_ex(&fallen, true, true);
            }
            TickKind::ScaffoldingTick => {
                // Exact vanilla 1-GT Scaffolding distance wire (`0..=7`: 0 if sturdy/scaffolding below with 0, else 1+min horizontal)!
                if let Some(Block::Custom { id, props, .. }) = self.blocks.get(&pos).cloned() {
                    if id == "scaffolding" {
                        let below = get_block(&self.blocks, pos.offset(Dir::Down));
                        let below_sturdy = below.has_sturdy_top_in(self.rules);
                        let mut best = 7u8;
                        if let Block::Custom { id: bid, props: bp, .. } = below {
                            if bid == "scaffolding" {
                                let bd = bp.get("distance").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
                                if bd < 7 {
                                    best = bd;
                                }
                            } else if below_sturdy {
                                best = 0;
                            }
                        } else if below_sturdy {
                            best = 0;
                        }
                        if best > 0 {
                            for d in Dir::HORIZONTAL {
                                if let Block::Custom { id: nid, props: np, .. } = get_block(&self.blocks, pos.offset(d)) {
                                    if nid == "scaffolding" {
                                        let nd = np.get("distance").and_then(|s| s.parse::<u8>().ok()).unwrap_or(7);
                                        best = best.min(nd.saturating_add(1).min(7));
                                    }
                                }
                            }
                        }
                        let cur = props.get("distance").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
                        let cur_bottom = props.get("bottom").map(String::as_str) == Some("true");
                        let want_bottom = best > 0 && !below_sturdy;
                        if best >= 7 {
                            // Exact vanilla: unsupported scaffolding at distance 7 spawns FallingBlock(Scaffolding)!
                            self.remove_block_sync(pos);
                            self.waterlogged.remove(&pos);
                            let sid = self.next_entity_id;
                            self.next_entity_id += 1;
                            self.entities.push(Entity {
                                id: sid,
                                pos: [pos.x as f64 + 0.5, pos.y as f64 + self.rules.version.falling_block_lift(), pos.z as f64 + 0.5],
                                vel: [0.0, 0.0, 0.0],
                                kind: EntityKind::FallingBlock {
                                    kind: GravityKind::Scaffolding,
                                },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                            self.has_falling = true;
                            trace_sim!(self, 1, pos, "scaffolding", "distance=7 falling_block", causes);
                            self.propagate_instant(&[pos], true);
                        } else if best != cur || want_bottom != cur_bottom {
                            self.note_dirty_before(pos);
                            if let Some(Block::Custom { props: mp, .. }) = self.blocks.get_mut(&pos) {
                                mp.insert("distance".into(), best.to_string());
                                mp.insert("bottom".into(), if want_bottom { "true" } else { "false" }.into());
                            }
                            self.sync_fast_cell_at(pos);
                            trace_sim!(self, 1, pos, "scaffolding", format!("distance {} -> {}", cur, best), causes);
                            self.propagate_instant(&[pos], true);
                        }
                    }
                }
            }
            TickKind::FireTick => {
                let age_opt = match self.blocks.get(&pos) {
                    Some(Block::Custom { id, props, .. }) if id == "fire" => {
                        Some(props.get("age").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0))
                    }
                    _ => None,
                };
                if let Some(age) = age_opt {
                    let below = get_block(&self.blocks, pos.offset(Dir::Down));
                    let infiburn = matches!(below, Block::Solid { material: Material::MagmaBlock })
                        || matches!(below, Block::Custom { id, .. } if matches!(id.as_str(), "netherrack" | "magma_block"));
                    let rain_ext = !infiburn
                        && self.environment.dimension == Dimension::Overworld
                        && matches!(self.environment.weather, Weather::Rain | Weather::Thunder)
                        && can_see_sky(&self.blocks, pos);
                    if rain_ext {
                        self.remove_block_sync(pos);
                        self.light_cache_dirty = true;
                        trace_sim!(self, 1, pos, "fire", "extinguished by rain", causes);
                        self.propagate_instant(&[pos], true);
                        return;
                    }
                    let mut changed = Vec::new();
                    let next_age = (age + 1 + (splitmix64(&mut self.world_rng_state) % 3) as u8).min(15);
                    let any_flam_adj = Dir::ALL
                        .iter()
                        .any(|&d| is_flammable_odds(get_block(&self.blocks, pos.offset(d))).is_some());
                    let supported = below.has_sturdy_top_in(self.rules) || any_flam_adj;
                    if !supported || (!infiburn && age >= 15 && !any_flam_adj) {
                        self.remove_block_sync(pos);
                        self.light_cache_dirty = true;
                        changed.push(pos);
                        trace_sim!(self, 1, pos, "fire", "burned out", causes);
                        self.propagate_instant(&changed, true);
                        return;
                    }
                    // Burn adjacent flammable blocks (burning Block::Tnt spawns PrimedTnt{fuse:80}!)
                    for d in Dir::ALL {
                        let np = pos.offset(d);
                        let nb = get_block(&self.blocks, np).clone();
                        if let Some((_catch, burn)) = is_flammable_odds(&nb) {
                            let roll = (splitmix64(&mut self.world_rng_state) % 100) as u8;
                            if matches!(nb, Block::Tnt)
                                || matches!(&nb, Block::Custom { id, .. } if id == "tnt")
                                || roll < burn.max(35)
                            {
                                self.remove_block_sync(np);
                                changed.push(np);
                                if matches!(nb, Block::Tnt)
                                    || matches!(&nb, Block::Custom { id, .. } if id == "tnt")
                                {
                                    let tid = self.next_entity_id;
                                    self.next_entity_id += 1;
                                    self.entities.push(Entity {
                                        id: tid,
                                        pos: [np.x as f64 + 0.5, np.y as f64, np.z as f64 + 0.5],
                                        vel: primed_tnt_velocity(self.world_rng_state, tid),
                                        kind: EntityKind::PrimedTnt { fuse: 80 },
                                        age: 0,
                                        on_ground: false,
                                        alive: true,
                                    });
                                    if self.record_events {
                                        self.events.push(SimEvent::TntIgnited { gt: self.gt, pos: np });
                                    }
                                } else {
                                    let mut fp = BTreeMap::new();
                                    fp.insert("age".into(), next_age.min(15).to_string());
                                    self.set_block_sync(np, Block::custom("fire", fp));
                                    self.schedule_tick(np, TickKind::FireTick, 30, 0);
                                }
                            }
                        }
                    }
                    // Spread into air blocks in dx,dz in -1..=1, dy in -1..=4 adjacent to flammable blocks
                    for dy in -1..=4 {
                        for dz in -1..=1 {
                            for dx in -1..=1 {
                                if dx == 0 && dy == 0 && dz == 0 {
                                    continue;
                                }
                                let cand = pos.add(dx, dy, dz);
                                if !get_block(&self.blocks, cand).is_air() {
                                    continue;
                                }
                                let max_catch = Dir::ALL
                                    .iter()
                                    .filter_map(|&d| is_flammable_odds(get_block(&self.blocks, cand.offset(d))).map(|(c, _)| c))
                                    .max()
                                    .unwrap_or(0);
                                if max_catch > 0 {
                                    let thresh = (max_catch as u64 + 40).min(100);
                                    if (splitmix64(&mut self.world_rng_state) % 100) < thresh {
                                        let mut fp = BTreeMap::new();
                                        fp.insert("age".into(), next_age.min(15).to_string());
                                        self.set_block_sync(cand, Block::custom("fire", fp));
                                        self.schedule_tick(cand, TickKind::FireTick, 30, 0);
                                        changed.push(cand);
                                    }
                                }
                            }
                        }
                    }
                    // Update fire age & reschedule FireTick
                    if next_age != age {
                        self.note_dirty_before(pos);
                        if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&pos) {
                            props.insert("age".into(), next_age.to_string());
                        }
                        self.sync_fast_cell_at(pos);
                    }
                    let dly = 30 + (splitmix64(&mut self.world_rng_state) % 10);
                    self.schedule_tick(pos, TickKind::FireTick, dly, 0);
                    if !changed.is_empty() {
                        self.light_cache_dirty = true;
                        self.propagate_instant(&changed, true);
                    }
                }
            }
            TickKind::SculkCatalystReset => {
                let mut reset_ok = false;
                if let Some(Block::Custom { id, props, .. }) = self.blocks.get_mut(&pos) {
                    if id == "sculk_catalyst" && props.get("bloom").map(String::as_str) == Some("true") {
                        self.note_dirty_before(pos);
                        if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&pos) {
                            props.insert("bloom".into(), "false".into());
                        }
                        reset_ok = true;
                    }
                }
                if reset_ok {
                    self.sync_fast_cell_at(pos);
                    trace_sim!(self, 1, pos, "sculk_catalyst", "bloom true -> false", causes);
                    self.propagate_instant(&[pos], true);
                }
            }
            TickKind::BigDripleafTilt => {
                let cur_tilt = match self.blocks.get(&pos) {
                    Some(Block::Custom { id, props, .. }) if id == "big_dripleaf" => {
                        props.get("tilt").map(String::as_str).unwrap_or("none").to_string()
                    }
                    _ => return,
                };
                let (next_tilt, next_delay) = match cur_tilt.as_str() {
                    "unstable" => ("partial", Some(10u64)),
                    "partial" => ("full", Some(100u64)),
                    "full" => ("none", None),
                    _ => return,
                };
                let mut ch = Vec::new();
                self.set_big_dripleaf_tilt(pos, next_tilt, &mut ch);
                if let Some(dly) = next_delay {
                    self.schedule_tick(pos, TickKind::BigDripleafTilt, dly, 0);
                }
                trace_sim!(self, 1, pos, "big_dripleaf", format!("tilt {} -> {}", cur_tilt, next_tilt), causes);
                if !ch.is_empty() {
                    self.propagate_instant(&ch, true);
                    self.emit_vibration(pos, VIB_BLOCK_CHANGE);
                }
            }
            TickKind::FrostedIceMelt => {
                // Wave 17 Gap #3: Exact Mojang `FrostedIceBlock.tick` (4-stage age 0..=3, light >= 11 - age, neighbor < 2 cascade!)
                let cur_age = match self.blocks.get(&pos) {
                    Some(Block::Custom { id, props, .. }) if id == "frosted_ice" => {
                        props.get("age").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0)
                    }
                    _ => return,
                };
                if self.light_cache_dirty || self.light_cache.is_none() {
                    self.light_cache = Some(compute_light_grid_with_water_opacity(
                        &self.blocks,
                        &self.environment,
                        self.rules.water_light_opacity,
                    ));
                    self.light_cache_dirty = false;
                }
                let sky_darken: u8 = if self.environment.dimension != Dimension::Overworld {
                    15
                } else {
                    let t = self.environment.time_of_day % 24_000;
                    if t >= 13_000 && t <= 23_000 {
                        11
                    } else if matches!(self.environment.weather, Weather::Thunder) {
                        5
                    } else if matches!(self.environment.weather, Weather::Rain) {
                        3
                    } else {
                        0
                    }
                };
                let eff_light: u8 = self
                    .light_cache
                    .as_ref()
                    .map(|lg| {
                        let sl = lg.sky_light_at(pos).saturating_sub(sky_darken);
                        let bl = lg.block_light_at(pos);
                        sl.max(bl)
                    })
                    .unwrap_or(0);
                let count_ice_neighbors = |blocks: &BTreeMap<Pos, Block>, p: Pos| -> u8 {
                    let mut cnt = 0u8;
                    for d in Dir::ALL {
                        if matches!(blocks.get(&p.offset(d)), Some(Block::Custom { id, .. }) if id == "frosted_ice") {
                            cnt += 1;
                        }
                    }
                    cnt
                };
                let n_ice = count_ice_neighbors(&self.blocks, pos);
                let rng_roll = splitmix64(&mut self.world_rng_state);
                let threshold = 11u8.saturating_sub(cur_age);
                let mut ch = Vec::new();
                if (rng_roll % 3 == 0 || n_ice < 4) && eff_light >= threshold {
                    if cur_age < 3 {
                        let next_age = cur_age + 1;
                        self.note_dirty_before(pos);
                        if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&pos) {
                            props.insert("age".into(), next_age.to_string());
                        }
                        self.sync_fast_cell_at(pos);
                        ch.push(pos);
                        let dly = 20 + (splitmix64(&mut self.world_rng_state) % 21);
                        self.schedule_tick(pos, TickKind::FrostedIceMelt, dly, 0);
                    } else {
                        // Age 3 -> melt into Water (or Air in Nether) + cascade to frosted_ice neighbors with < 2 frosted_ice neighbors!
                        if self.environment.dimension == Dimension::Nether {
                            self.remove_block_sync(pos);
                        } else {
                            self.set_block_sync(pos, Block::Fluid { kind: FluidKind::Water, level: 0 });
                            self.has_fluids = true;
                        }
                        self.light_cache_dirty = true;
                        ch.push(pos);
                        for d in Dir::ALL {
                            let np = pos.offset(d);
                            let n_age_opt = match self.blocks.get(&np) {
                                Some(Block::Custom { id, props, .. }) if id == "frosted_ice" => {
                                    Some(props.get("age").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0))
                                }
                                _ => None,
                            };
                            if let Some(na) = n_age_opt {
                                if count_ice_neighbors(&self.blocks, np) < 2 {
                                    if na < 3 {
                                        self.note_dirty_before(np);
                                        if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&np) {
                                            props.insert("age".into(), (na + 1).to_string());
                                        }
                                        self.sync_fast_cell_at(np);
                                        ch.push(np);
                                    } else {
                                        if self.environment.dimension == Dimension::Nether {
                                            self.remove_block_sync(np);
                                        } else {
                                            self.set_block_sync(np, Block::Fluid { kind: FluidKind::Water, level: 0 });
                                            self.has_fluids = true;
                                        }
                                        ch.push(np);
                                    }
                                }
                            }
                        }
                    }
                    if !ch.is_empty() {
                        trace_sim!(self, 1, pos, "frosted_ice", format!("age={} light={}", cur_age, eff_light), causes);
                        self.propagate_instant(&ch, true);
                    }
                } else {
                    let dly = 20 + (splitmix64(&mut self.world_rng_state) % 21);
                    self.schedule_tick(pos, TickKind::FrostedIceMelt, dly, 0);
                }
            }
            TickKind::EggHatch => self.hatch(pos),
            TickKind::SensorCheck => {
                self.sensor_hold_until.remove(&pos);
                let mut dirty_opt = if self.track_dirty { Some(&mut self.dirty_orig) } else { None };
                let Some(st) = set_sensor(&mut self.blocks, &self.entities, Some(&self.entity_meta), pos, self.rules.version, &mut dirty_opt) else {
                    return;
                };
                if st.on {
                    self.sensor_hold_until.insert(pos, self.gt + st.recheck_gt);
                    self.schedule_tick(pos, TickKind::SensorCheck, st.recheck_gt, 0);
                }
                let rail = matches!(self.blocks.get(&pos), Some(Block::Rail { .. }));
                if st.changed {
                    let mut changed = vec![pos];
                    if matches!(self.blocks.get(&pos), Some(Block::Tripwire { .. })) {
                        self.sync_tripwire_hooks_for(pos, &mut changed, true);
                    }
                    self.physics_cache_dirty = true;
                    for &cp in &changed {
                        self.sync_fast_cell_at(cp);
                    }
                    trace_sim!(self, 1, pos, "sensor", format!("on = {}", st.on), causes);
                    self.propagate_instant(&changed, true);
                }
                if rail {
                    self.propagate_instant_ex(&[pos], true, false);
                }
            }
            TickKind::CoralDry => {
                // Wave 20 Gap #10a: Living coral blocks/fans out of water convert to `dead_*` after 60..=99 GT!
                let dead_block_opt = match self.blocks.get(&pos) {
                    Some(Block::Custom { id, props, .. }) if is_living_coral_id(id) => {
                        if self.is_coral_hydrated(pos) {
                            None
                        } else {
                            Some(Block::custom(format!("dead_{}", id), props.clone()))
                        }
                    }
                    _ => None,
                };
                if let Some(dead_blk) = dead_block_opt {
                    self.set_block_sync(pos, dead_blk);
                    trace_sim!(self, 1, pos, "coral", "dried to dead_coral", causes);
                    self.propagate_instant(&[pos], true);
                    self.emit_vibration(pos, VIB_BLOCK_CHANGE);
                }
            }
            _ => {}
        }
    }

    /// Zero-clone L1-FastCell leaf-distance update (used by both single & batched `TickKind::LeafDistance`).
    #[inline]
    fn step_leaf_distance_fast(&mut self, pos: Pos) -> bool {
        let (cur, is_persistent) = if self.fast_grid_valid {
            let c = self.fast_grid.get(pos).copied().unwrap_or(FastCell::AIR);
            if c.tag() != FC_LEAVES {
                return false;
            }
            (c.sig(), c.b0())
        } else {
            match self.blocks.get(&pos) {
                Some(&Block::Leaves { distance, persistent, .. }) => (distance, persistent),
                Some(Block::Custom { id, props, .. }) if id.ends_with("_leaves") => (
                    props.get("distance").and_then(|s| s.parse::<u8>().ok()).unwrap_or(7),
                    props.get("persistent").map(String::as_str) == Some("true"),
                ),
                _ => return false,
            }
        };
        let mut best = 7u8;
        if self.fast_grid_valid {
            if let Some((idx, deltas)) = self.fast_grid.interior_idx(pos, 1) {
                let cells = self.fast_grid.as_slice();
                for &d_off in &deltas {
                    let nc = cells[(idx as isize + d_off) as usize];
                    let ntag = nc.tag();
                    if ntag == FC_LOG {
                        best = 1;
                        break;
                    } else if ntag == FC_LEAVES {
                        let cand = nc.sig().saturating_add(1).min(7);
                        if cand < best {
                            best = cand;
                        }
                    }
                }
            } else {
                for d in Dir::ALL {
                    let nc = self.fast_grid.get(pos.offset(d)).copied().unwrap_or(FastCell::AIR);
                    let ntag = nc.tag();
                    if ntag == FC_LOG {
                        best = 1;
                        break;
                    } else if ntag == FC_LEAVES {
                        let cand = nc.sig().saturating_add(1).min(7);
                        if cand < best {
                            best = cand;
                        }
                    }
                }
            }
        } else {
            for d in Dir::ALL {
                let nb = get_block(&self.blocks, pos.offset(d));
                let is_log = matches!(nb, Block::Solid { material: Material::OakLog })
                    || matches!(nb, Block::Custom { id: nid, .. } if nid.ends_with("_log") || nid.ends_with("_wood") || nid.ends_with("_stem") || nid.ends_with("_hyphae"));
                if is_log {
                    best = 1;
                    break;
                }
                match nb {
                    Block::Leaves { distance, .. } => {
                        best = best.min(distance.saturating_add(1).min(7));
                    }
                    Block::Custom { id: nid, props: np, .. } if nid.ends_with("_leaves") => {
                        let nd = np.get("distance").and_then(|s| s.parse::<u8>().ok()).unwrap_or(7);
                        best = best.min(nd.saturating_add(1).min(7));
                    }
                    _ => {}
                }
            }
        }
        if best == cur {
            return false;
        }
        self.note_dirty_before(pos);
        match self.blocks.get_mut(&pos) {
            Some(Block::Leaves { distance, .. }) => {
                *distance = best;
            }
            Some(Block::Custom { props: mp, .. }) => {
                static DIST_STR: [&str; 8] = ["0", "1", "2", "3", "4", "5", "6", "7"];
                let s = DIST_STR[(best as usize).min(7)];
                if let Some(existing) = mp.get_mut("distance") {
                    existing.clear();
                    existing.push_str(s);
                } else {
                    mp.insert("distance".into(), s.into());
                }
            }
            _ => {}
        }
        if self.fast_grid_valid {
            if let Some(cell) = self.fast_grid.get_mut(pos) {
                *cell = cell.with_sig(best);
            }
        }
        if best >= 7 && !is_persistent && cur < 7 {
            self.has_random_tickables = true;
            self.rt_cache_insert(pos);
        }
        true
    }

    fn execute_block_event(&mut self, ev: BlockEvent, cause: Option<Pos>) {
        let causes = if self.record_trace {
            cause.into_iter().collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        match ev {
            BlockEvent::PistonExtend(pos) => {
                let (facing, sticky, extended) = if self.fast_grid_valid {
                    let c = self.fast_grid.get(pos).copied().unwrap_or(FastCell::AIR);
                    if c.tag() != FC_PISTON {
                        return;
                    }
                    (c.dir(), c.b0(), c.b1())
                } else {
                    match self.blocks.get(&pos) {
                        Some(&Block::Piston { facing, sticky, extended }) => (facing, sticky, extended),
                        _ => return,
                    }
                };
                if extended || self.is_piston_retracting(pos) {
                    return;
                }
                // Exact Mojang `PistonBaseBlock.triggerEvent` (`if (!bl && i == 0) return false;`):
                // If an earlier Phase 2 piston moved away this piston's power source, abort extension!
                if !is_powered_with_qc_fast(
                    self.fast_view(),
                    pos,
                    Some(facing),
                    &self.dust_graph.pointing_masks,
                ) {
                    return;
                }
                let head_pos = pos.offset(facing);
                let Some(structure) =
                    resolve_piston_structure_fast(self.fast_view(), pos, facing, head_pos)
                else {
                    self.piston_blocked_count += 1;
                    if self.record_events {
                        self.events.push(SimEvent::PistonBlocked { gt: self.gt, pos });
                    }
                    trace_sim!(self, 2, pos, "piston_blocked", "push limit or immovable block", causes);
                    return;
                };
                if !self.retracting_pistons.is_empty()
                    && structure
                        .to_move()
                        .iter()
                        .any(|&mp| self.is_piston_retracting(mp))
                {
                    self.piston_blocked_count += 1;
                    if self.record_events {
                        self.events.push(SimEvent::PistonBlocked { gt: self.gt, pos });
                    }
                    trace_sim!(self, 2, pos, "piston_blocked", "retracting piston B36 in push path", causes);
                    return;
                }

                let mut changed = std::mem::take(&mut self.piston_changed_buf);
                changed.clear();
                changed.push(pos);
                changed.push(head_pos);
                let pre_existing_ent_len = self.entities.len();
                let mut coral_positions = [Pos::new(0, 0, 0); 12];
                let mut coral_len = 0usize;
                for dpos in structure.destroy_iter() {
                    if let Some(destroyed) = self.remove_block_sync(dpos) {
                        if !self.waterlogged.is_empty() {
                            self.waterlogged.remove(&dpos);
                        }
                        if Self::is_coral_fan_block(&destroyed) && coral_len < 12 {
                            coral_positions[coral_len] = dpos;
                            coral_len += 1;
                        }
                        let removed_inv = if !self.inventories.is_empty() { self.inventories.remove(&dpos) } else { None };
                        if !self.furnace_state.is_empty() { self.furnace_state.remove(&dpos); }
                        if !self.brewing_state.is_empty() { self.brewing_state.remove(&dpos); }
                        if !self.campfire_state.is_empty() { self.campfire_state.remove(&dpos); }
                        if !self.crafter_powered.is_empty() { self.crafter_powered.remove(&dpos); }
                        if let Block::Custom { ref id, .. } = destroyed {
                            if id == "melon" || id == "pumpkin" {
                                self.detach_adjacent_fruit_stems(dpos, Some(id.as_str()), &mut changed);
                            }
                        }
                        if self.has_tripwire_hooks && is_tripwire_string(&destroyed) {
                            self.sync_tripwire_hooks_for_ex(dpos, &mut changed, true, true);
                        }
                        let is_dec_pot = matches!(&destroyed, Block::Custom { id, .. } if id == "decorated_pot");
                        let shulk_item_name: Option<String> = match &destroyed {
                            Block::Container {
                                kind: ContainerKind::ShulkerBox,
                                ..
                            } => Some("shulker_box".into()),
                            Block::Custom { id, .. } if id == "shulker_box" || id.ends_with("_shulker_box") => {
                                Some(id.clone())
                            }
                            _ => None,
                        };
                        if is_dec_pot {
                            // Vanilla Decorated Pot broken by piston drops pot + stored contents!
                            let pid = self.next_entity_id;
                            self.next_entity_id += 1;
                            self.entities.push(Entity {
                                id: pid,
                                pos: [dpos.x as f64 + 0.5, dpos.y as f64 + 0.25, dpos.z as f64 + 0.5],
                                vel: [0.0, 0.06, 0.0],
                                kind: EntityKind::Item { name: "decorated_pot".into(), count: 1 },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                            if let Some(pinv) = removed_inv {
                                for st in pinv.slots.into_iter().flatten() {
                                    if st.count > 0 {
                                        let iid = self.next_entity_id;
                                        self.next_entity_id += 1;
                                        self.entities.push(Entity {
                                            id: iid,
                                            pos: [dpos.x as f64 + 0.5, dpos.y as f64 + 0.25, dpos.z as f64 + 0.5],
                                            vel: [0.0, 0.08, 0.0],
                                            kind: EntityKind::Item { name: st.item, count: st.count as u16 },
                                            age: 0,
                                            on_ground: false,
                                            alive: true,
                                        });
                                    }
                                }
                            }
                        } else if let Some(shulk_name) = shulk_item_name {
                            let id = self.next_entity_id;
                            self.next_entity_id += 1;
                            if let Some(inv) = removed_inv {
                                self.entity_meta.entry(id).or_default().shulker_contents = Some(inv);
                            }
                            self.entities.push(Entity {
                                id,
                                pos: [dpos.x as f64 + 0.5, dpos.y as f64 + 0.25, dpos.z as f64 + 0.5],
                                vel: [0.0, 0.05, 0.0],
                                kind: EntityKind::Item {
                                    name: shulk_name,
                                    count: 1,
                                },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                            if self.record_trace {
                                trace_sim!(self, 2, dpos, "shulker_break", "dropped shulker_box item", vec![pos]);
                            }
                        } else if let Some(sap_item) = destroyed.leaf_sapling_drop() {
                            // Vanilla leaf crusher (~1/16 deterministic sapling drop rate so canopies yield saplings cleanly!)
                            let h = dpos
                                .x
                                .wrapping_mul(73_856_093)
                                ^ dpos.y.wrapping_mul(19_349_663)
                                ^ dpos.z.wrapping_mul(83_492_791)
                                ^ (self.gt as i32);
                            if h.rem_euclid(16) == 0 {
                                let id = self.next_entity_id;
                                self.next_entity_id += 1;
                                self.entities.push(Entity {
                                    id,
                                    pos: [dpos.x as f64 + 0.5, dpos.y as f64 + 0.25, dpos.z as f64 + 0.5],
                                    vel: [0.0, 0.08, 0.0],
                                    kind: EntityKind::Item {
                                        name: sap_item.into(),
                                        count: 1,
                                    },
                                    age: 0,
                                    on_ground: false,
                                    alive: true,
                                });
                                trace_sim!(self, 2, dpos, "leaf_crush", format!("1x {}", sap_item), vec![pos]);
                            }
                        } else if destroyed.is_kelp() {
                            self.break_kelp_column_to_water(dpos, true, &mut changed);
                        } else if let Some((drop_item, drop_cnt)) = destroyed.harvest_item_drop() {
                            // Crop / Plant harvest drop (bamboo, sugar_cane, melon, pumpkin, wheat, cactus)!
                            let id = self.next_entity_id;
                            self.next_entity_id += 1;
                            self.entities.push(Entity {
                                id,
                                pos: [dpos.x as f64 + 0.5, dpos.y as f64 + 0.25, dpos.z as f64 + 0.5],
                                vel: [0.0, 0.08, 0.0],
                                kind: EntityKind::Item {
                                    name: drop_item.into(),
                                    count: drop_cnt,
                                },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                            trace_sim!(self, 
                                2,
                                dpos,
                                "harvest",
                                format!("{}x {}", drop_cnt, drop_item),
                                vec![pos],
                            );
                            // Cascading break for tall column plants (bamboo, sugar_cane, cactus)!
                            if destroyed.is_column_plant() {
                                let mut up = dpos.offset(Dir::Up);
                                for _ in 0..16 {
                                    let up_blk = get_block(&self.blocks, up).clone();
                                    if up_blk.is_column_plant() {
                                        self.remove_block_sync(up);
                                        if let Some((ui, uc)) = up_blk.harvest_item_drop() {
                                            let uid = self.next_entity_id;
                                            self.next_entity_id += 1;
                                            self.entities.push(Entity {
                                                id: uid,
                                                pos: [up.x as f64 + 0.5, up.y as f64 + 0.25, up.z as f64 + 0.5],
                                                vel: [0.0, 0.06, 0.0],
                                                kind: EntityKind::Item {
                                                    name: ui.into(),
                                                    count: uc,
                                                },
                                                age: 0,
                                                on_ground: false,
                                                alive: true,
                                            });
                                        }
                                        changed.push(up);
                                        up = up.offset(Dir::Up);
                                    } else {
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    changed.push(dpos);
                }

                // Slime block launch impulse + Honey top-riding + Piston entity pushing + Java TNT Duping + Trident Killer!
                let (fdx, fdy, fdz) = facing.delta();
                let track_ent = !self.entities.is_empty();
                let mut slime_destinations = [Pos::new(0, 0, 0); 12];
                let mut slime_len = 0usize;
                let mut honey_sources = [Pos::new(0, 0, 0); 12];
                let mut honey_len = 0usize;
                let mut rail_sources = [Pos::new(0, 0, 0); 12];
                let mut rail_len = 0usize;
                let mut pushed_cells = [Pos::new(0, 0, 0); 13];
                pushed_cells[0] = head_pos;
                let mut pushed_len = 1usize;
                let mut tnt_positions = [Pos::new(0, 0, 0); 12];
                let mut tnt_len = 0usize;
                let mut detector_rails = [(Pos::new(0, 0, 0), false); 12];
                let mut det_len = 0usize;
                let mut has_slime_or_honey = false;

                // Wave 17 Perf P0: compute 12-bit overlap masks so interior moved cells overwrite in-place in BTreeMap (0 node split/merge)!
                let to_move_slice = structure.to_move();
                let n_move = to_move_slice.len().min(12);
                let mut overwritten_src_mask: u16 = 0;
                let mut dst_was_src_mask: u16 = 0;
                let mut head_was_src = false;
                for i in 0..n_move {
                    let sp = to_move_slice[i];
                    if sp == head_pos {
                        overwritten_src_mask |= 1u16 << i;
                        head_was_src = true;
                    }
                    let dp = sp.offset(facing);
                    for j in 0..n_move {
                        if to_move_slice[j] == dp {
                            overwritten_src_mask |= 1u16 << j;
                            dst_was_src_mask |= 1u16 << i;
                        }
                    }
                }

                let mut moved_pairs = std::mem::take(&mut self.piston_moved_buf);
                moved_pairs.clear();
                let mut moved_invs = std::mem::take(&mut self.piston_moved_inv_buf);
                moved_invs.clear();
                let mut moved_bes = std::mem::take(&mut self.piston_moved_be_buf);
                moved_bes.clear();
                let mut pair_dst_was_src_mask: u16 = 0;
                for (mi, &mpos) in to_move_slice.iter().enumerate() {
                    let keep_ph = mi < 12 && (overwritten_src_mask & (1u16 << mi)) != 0;
                    if let Some(mut blk) = self.remove_block_sync_opt(mpos, keep_ph) {
                        if self.has_zero_tick_plants {
                            self.handle_zero_tick_plant_soil_shift(mpos, &mut changed);
                        }
                        if self.has_campfires {
                            self.sync_campfire_signal_fire(mpos, &mut changed);
                        }
                        if !self.waterlogged.is_empty() { self.waterlogged.remove(&mpos); }
                        let maybe_be = matches!(
                            &blk,
                            Block::Container { .. }
                                | Block::Hopper { .. }
                                | Block::Dropper { .. }
                                | Block::Dispenser { .. }
                                | Block::Custom { .. }
                        );
                        if maybe_be {
                            // Wave 19 Perf P0.2: Gate `cached_furnaces` scan by `maybe_be` AND evict `mpos` via `swap_remove` (fixes stale-entry leak)!
                            let frecipe = if self.has_furnaces
                                && !self.cached_furnaces.is_empty()
                                && furnace_kind_flags(&blk).is_some()
                            {
                                self.cached_furnaces
                                    .iter()
                                    .position(|f| f.pos == mpos)
                                    .map(|idx| {
                                        let f = self.cached_furnaces.swap_remove(idx);
                                        (f.cached_out, f.recipe_dirty)
                                    })
                            } else {
                                None
                            };
                            if !self.inventories.is_empty() {
                                if let Some(inv) = self.inventories.remove(&mpos) {
                                    moved_invs.push((mpos, inv));
                                }
                            }
                            let fstate = if !self.furnace_state.is_empty() { self.furnace_state.remove(&mpos) } else { None };
                            let bstate = if !self.brewing_state.is_empty() { self.brewing_state.remove(&mpos) } else { None };
                            let cpow = !self.crafter_powered.is_empty() && self.crafter_powered.remove(&mpos);
                            if fstate.is_some() || frecipe.is_some() || bstate.is_some() || cpow {
                                moved_bes.push((mpos, fstate, frecipe, bstate, cpow));
                            }
                        }
                        if blk.is_slime_sticky() {
                            has_slime_or_honey = true;
                            if track_ent && slime_len < 12 {
                                slime_destinations[slime_len] = mpos.offset(facing);
                                slime_len += 1;
                            }
                        } else if blk.is_honey_sticky() {
                            has_slime_or_honey = true;
                            if track_ent && honey_len < 12 {
                                honey_sources[honey_len] = mpos;
                                honey_len += 1;
                            }
                        } else if matches!(blk, Block::Tnt) {
                            if tnt_len < 12 {
                                tnt_positions[tnt_len] = mpos;
                                tnt_len += 1;
                            }
                        } else if let Block::Rail { kind, powered, .. } = blk {
                            if track_ent && rail_len < 12 {
                                rail_sources[rail_len] = mpos;
                                rail_len += 1;
                            }
                            if kind == RailKind::Detector && det_len < 12 {
                                detector_rails[det_len] = (mpos, powered);
                                det_len += 1;
                            }
                        } else if let Block::Custom { ref id, ref mut props, .. } = blk {
                            if (id.ends_with("_coral_fan") || id.ends_with("_coral_wall_fan")) && coral_len < 12 {
                                coral_positions[coral_len] = mpos;
                                coral_len += 1;
                            }
                            // Exact vanilla Java: pistons strip `waterlogged=true` when moving blocks!
                            if props.get("waterlogged").map(String::as_str) == Some("true") {
                                props.insert("waterlogged".into(), "false".into());
                            }
                        }
                        if track_ent && pushed_len < 13 {
                            pushed_cells[pushed_len] = mpos.offset(facing);
                            pushed_len += 1;
                        }
                        let pidx = moved_pairs.len();
                        if mi < 12 && pidx < 16 && (dst_was_src_mask & (1u16 << mi)) != 0 {
                            pair_dst_was_src_mask |= 1u16 << pidx;
                        }
                        moved_pairs.push((mpos, blk));
                        changed.push(mpos);
                    }
                }
                // Exact Java Edition Coral-Rail TNT Duping (push stroke): requires Slime/Honey + real Coral Fan + active Detector Rail!
                if tnt_len > 0 && has_slime_or_honey {
                    self.try_java_tnt_dupe(
                        pos,
                        &tnt_positions[..tnt_len],
                        &coral_positions[..coral_len],
                        &detector_rails[..det_len],
                        has_slime_or_honey,
                        "push",
                    );
                }

                // Push pre-existing entities occupying swept piston cells OR riding on top of horizontally moving Honey Blocks / Rails!
                // Wave 18 P0.5: Fast AABB bounding-box rejection skips scanning cells for distant entities (e.g. void-fired arrows)!
                if !self.entities.is_empty() && (pushed_len > 0 || honey_len > 0 || rail_len > 0) {
                    let mut pmin = Pos::new(i32::MAX, i32::MAX, i32::MAX);
                    let mut pmax = Pos::new(i32::MIN, i32::MIN, i32::MIN);
                    for &pc in &pushed_cells[..pushed_len] {
                        pmin.x = pmin.x.min(pc.x); pmin.y = pmin.y.min(pc.y); pmin.z = pmin.z.min(pc.z);
                        pmax.x = pmax.x.max(pc.x); pmax.y = pmax.y.max(pc.y); pmax.z = pmax.z.max(pc.z);
                    }
                    for &hp in &honey_sources[..honey_len] {
                        pmin.x = pmin.x.min(hp.x); pmin.y = pmin.y.min(hp.y); pmin.z = pmin.z.min(hp.z);
                        pmax.x = pmax.x.max(hp.x); pmax.y = pmax.y.max(hp.y + 1); pmax.z = pmax.z.max(hp.z);
                    }
                    for &rp in &rail_sources[..rail_len] {
                        pmin.x = pmin.x.min(rp.x); pmin.y = pmin.y.min(rp.y); pmin.z = pmin.z.min(rp.z);
                        pmax.x = pmax.x.max(rp.x); pmax.y = pmax.y.max(rp.y); pmax.z = pmax.z.max(rp.z);
                    }
                    let bx_lo = (pmin.x as f64) - 2.0;
                    let bx_hi = (pmax.x as f64) + 3.0;
                    let by_lo = (pmin.y as f64) - 2.5;
                    let by_hi = (pmax.y as f64) + 3.0;
                    let bz_lo = (pmin.z as f64) - 2.0;
                    let bz_hi = (pmax.z as f64) + 3.0;
                    let mut pushed_tridents: Vec<[f64; 3]> = Vec::new();
                    for ent in &mut self.entities[..pre_existing_ent_len] {
                        if !ent.alive
                            || ent.pos[0] < bx_lo || ent.pos[0] > bx_hi
                            || ent.pos[1] < by_lo || ent.pos[1] > by_hi
                            || ent.pos[2] < bz_lo || ent.pos[2] > bz_hi
                            || matches!(
                                ent.kind,
                                EntityKind::ItemFrame { .. }
                                    | EntityKind::Mob {
                                        mob_type: MobKind::Shulker,
                                        ..
                                    }
                            )
                        {
                            continue;
                        }
                        let ebp = ent.block_pos();
                        let riding_honey = fdy == 0
                            && honey_sources[..honey_len].iter().any(|&hp| {
                                (ebp == hp || ebp == hp.offset(Dir::Up))
                                    && ent.pos[1] >= (hp.y as f64 + 0.85)
                                    && ent.pos[1] <= (hp.y as f64 + 1.25)
                            });
                        let riding_moved_rail = matches!(ent.kind, EntityKind::Minecart { .. })
                            && rail_sources[..rail_len].iter().any(|&rp| ebp == rp);
                        let hw = ent.half_width();
                        let h = ent.height();
                        let hit_cell = pushed_cells[..pushed_len].iter().copied().find(|&pc| {
                            (ent.pos[0] + hw) > (pc.x as f64 + 0.01)
                                && (ent.pos[0] - hw) < (pc.x as f64 + 0.99)
                                && (ent.pos[1] + h) > (pc.y as f64 + 0.01)
                                && ent.pos[1] < (pc.y as f64 + 0.99)
                                && (ent.pos[2] + hw) > (pc.z as f64 + 0.01)
                                && (ent.pos[2] - hw) < (pc.z as f64 + 0.99)
                        });
                        if riding_honey {
                            ent.pos[0] += fdx as f64;
                            ent.pos[2] += fdz as f64;
                        } else if riding_moved_rail {
                            ent.pos[0] += fdx as f64;
                            ent.pos[1] += fdy as f64;
                            ent.pos[2] += fdz as f64;
                        } else if let Some(pc) = hit_cell {
                            let is_cart = matches!(ent.kind, EntityKind::Minecart { .. });
                            let (nx, ny, nz) = if is_cart {
                                (ent.pos[0] + fdx as f64, ent.pos[1] + fdy as f64, ent.pos[2] + fdz as f64)
                            } else {
                                let tx = if fdx > 0 {
                                    ent.pos[0].max(pc.x as f64 + 1.0 + hw + 0.01)
                                } else if fdx < 0 {
                                    ent.pos[0].min(pc.x as f64 - hw - 0.01)
                                } else {
                                    ent.pos[0]
                                };
                                let ty = if fdy > 0 {
                                    ent.pos[1].max(pc.y as f64 + 1.0 + 0.01)
                                } else if fdy < 0 {
                                    ent.pos[1].min(pc.y as f64 - h - 0.01)
                                } else {
                                    ent.pos[1]
                                };
                                let tz = if fdz > 0 {
                                    ent.pos[2].max(pc.z as f64 + 1.0 + hw + 0.01)
                                } else if fdz < 0 {
                                    ent.pos[2].min(pc.z as f64 - hw - 0.01)
                                } else {
                                    ent.pos[2]
                                };
                                (tx, ty, tz)
                            };
                            let dst_ent_bp = Pos::new(nx.floor() as i32, ny.floor() as i32, nz.floor() as i32);
                            let dst_blocked = if self.fast_grid_valid {
                                let fc = self.fast_grid.get(dst_ent_bp).copied().unwrap_or(FastCell::AIR);
                                if fc.tag() == FC_FALLBACK {
                                    get_block(&self.blocks, dst_ent_bp).is_collidable()
                                } else {
                                    fc.is_collidable()
                                }
                            } else {
                                get_block(&self.blocks, dst_ent_bp).is_collidable()
                            };
                            if !dst_blocked {
                                ent.pos[0] = nx;
                                ent.pos[1] = ny;
                                ent.pos[2] = nz;
                            }
                            if is_cart {
                                // Piston-bolt impulse: keeps curved-rail Minecart moving cleanly at 20+ bps!
                                if fdx != 0 {
                                    ent.vel[0] = (fdx as f64) * ent.vel[0].abs().max(0.85);
                                }
                                if fdy != 0 {
                                    ent.vel[1] += fdy as f64 * 0.4;
                                }
                                if fdz != 0 {
                                    ent.vel[2] = (fdz as f64) * ent.vel[2].abs().max(0.85);
                                }
                            } else {
                                ent.vel[0] += fdx as f64 * 0.25;
                                ent.vel[1] += fdy as f64 * 0.25;
                                ent.vel[2] += fdz as f64 * 0.25;
                            }
                            if matches!(
                                ent.kind,
                                EntityKind::Projectile {
                                    kind: ProjectileKind::Trident,
                                    ..
                                }
                            ) {
                                pushed_tridents.push(ent.pos);
                            }
                        }
                    }
                    // Trident Killer: any Trident pushed by a Piston strikes nearby Mobs for 8.0 damage!
                    for tpos in pushed_tridents {
                        let mut killed_drops: Vec<Entity> = Vec::new();
                        let mut cat_triggers: Vec<(Pos, Pos, u16)> = Vec::new();
                        for ent in &mut self.entities {
                            if !ent.alive
                                || matches!(
                                    ent.kind,
                                    EntityKind::ItemFrame { .. }
                                        | EntityKind::Mob {
                                            mob_type: MobKind::Shulker,
                                            ..
                                        }
                                )
                            {
                                continue;
                            }
                            let d2 = (ent.pos[0] - tpos[0]).powi(2)
                                + (ent.pos[1] - tpos[1]).powi(2)
                                + (ent.pos[2] - tpos[2]).powi(2);
                            if d2 <= 2.25 {
                                if let EntityKind::Mob {
                                    mob_type,
                                    health,
                                    max_health,
                                    sheared,
                                    hurt_cooldown,
                                    on_fire,
                                    ..
                                } = &mut ent.kind
                                {
                                    if *hurt_cooldown == 0 {
                                        *health -= 8.0;
                                        *hurt_cooldown = 10;
                                        if *health <= 0.0 {
                                            ent.alive = false;
                                            let dp = [ent.pos[0], ent.pos[1] + 0.2, ent.pos[2]];
                                            let split_sz = MobKind::slime_size_of(*max_health, self.entity_meta.get(&ent.id));
                                            if matches!(*mob_type, MobKind::Slime | MobKind::MagmaCube) && split_sz > 1 {
                                                spawn_slime_split_children(
                                                    *mob_type,
                                                    ent.pos,
                                                    split_sz,
                                                    &mut self.next_entity_id,
                                                    &mut self.entity_meta,
                                                    &mut self.world_rng_state,
                                                    &mut killed_drops,
                                                );
                                            }
                                            for (li, lc) in mob_type.death_loot_sized(*sheared, *on_fire > 0, split_sz) {
                                                let lid = self.next_entity_id;
                                                self.next_entity_id += 1;
                                                killed_drops.push(Entity {
                                                    id: lid,
                                                    pos: dp,
                                                    vel: [0.0, 0.06, 0.0],
                                                    kind: EntityKind::Item {
                                                        name: li.into(),
                                                        count: lc,
                                                    },
                                                    age: 0,
                                                    on_ground: false,
                                                    alive: true,
                                                });
                                            }
                                            let xp = mob_type.xp_value_sized(split_sz);
                                            if xp > 0 {
                                                let mut intercepted = false;
                                                if self.has_sculk_catalysts && self.rules.has_sculk {
                                                    let rad = self.rules.sculk_catalyst_radius as f64;
                                                    let rad2 = rad * rad;
                                                    let mut best_cat: Option<(f64, Pos)> = None;
                                                    for (&cp, cb) in &self.blocks {
                                                        if matches!(cb, Block::Custom { id, .. } if id == "sculk_catalyst") {
                                                            let dx = (cp.x as f64 + 0.5) - dp[0];
                                                            let dy = (cp.y as f64 + 0.5) - dp[1];
                                                            let dz = (cp.z as f64 + 0.5) - dp[2];
                                                            let d2 = dx * dx + dy * dy + dz * dz;
                                                            if d2 <= rad2 && best_cat.map(|(bd, _)| d2 < bd).unwrap_or(true) {
                                                                best_cat = Some((d2, cp));
                                                            }
                                                        }
                                                    }
                                                    if let Some((_, cat_pos)) = best_cat {
                                                        intercepted = true;
                                                        let dbp = Pos::new(dp[0].floor() as i32, dp[1].floor() as i32, dp[2].floor() as i32);
                                                        cat_triggers.push((cat_pos, dbp, xp));
                                                    }
                                                }
                                                if !intercepted {
                                                    let xid = self.next_entity_id;
                                                    self.next_entity_id += 1;
                                                    killed_drops.push(Entity {
                                                        id: xid,
                                                        pos: dp,
                                                        vel: [0.0, 0.08, 0.0],
                                                        kind: EntityKind::XpOrb { value: xp },
                                                        age: 0,
                                                        on_ground: false,
                                                        alive: true,
                                                    });
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        self.entities.extend(killed_drops);
                        for (cat_pos, dbp, xp) in cat_triggers {
                            self.trigger_sculk_catalyst(cat_pos, dbp, xp, &mut changed);
                        }
                    }

                    // Wave 19 Perf P0.3: Guard `slime_destinations` entity loop with swept AABB check!
                    if slime_len > 0 && self.entities.iter().any(|e| {
                        e.alive
                            && e.pos[0] >= bx_lo && e.pos[0] <= bx_hi
                            && e.pos[1] >= by_lo && e.pos[1] <= by_hi
                            && e.pos[2] >= bz_lo && e.pos[2] <= bz_hi
                    }) {
                    for &sd in &slime_destinations[..slime_len] {
                        let fx0 = sd.x as f64 - 0.15;
                        let fx1 = sd.x as f64 + 1.15;
                        let fy0 = if fdy == 0 { sd.y as f64 + 0.02 } else { sd.y as f64 - 0.25 };
                        let fy1 = if fdy == 0 { sd.y as f64 + 0.98 } else { sd.y as f64 + 1.25 };
                        let fz0 = sd.z as f64 - 0.15;
                        let fz1 = sd.z as f64 + 1.15;
                        for ent in &mut self.entities {
                            if !ent.alive
                                || ent.pos[0] < bx_lo || ent.pos[0] > bx_hi
                                || ent.pos[1] < by_lo || ent.pos[1] > by_hi
                                || ent.pos[2] < bz_lo || ent.pos[2] > bz_hi
                                || matches!(
                                    ent.kind,
                                    EntityKind::ItemFrame { .. }
                                        | EntityKind::Mob {
                                            mob_type: MobKind::Shulker,
                                            ..
                                        }
                                )
                            {
                                continue;
                            }
                            let hw = ent.half_width();
                            let h = ent.height();
                            let overlaps = (ent.pos[0] + hw) > fx0
                                && (ent.pos[0] - hw) < fx1
                                && (ent.pos[1] + h) > fy0
                                && ent.pos[1] < fy1
                                && (ent.pos[2] + hw) > fz0
                                && (ent.pos[2] - hw) < fz1;
                            if overlaps {
                                if fdx != 0 {
                                    ent.vel[0] = fdx as f64 * 1.0;
                                }
                                if fdy != 0 {
                                    ent.vel[1] = fdy as f64 * 1.0;
                                    ent.on_ground = false;
                                }
                                if fdz != 0 {
                                    ent.vel[2] = fdz as f64 * 1.0;
                                }
                            }
                        }
                    }
                    }
                }

                let moved_count = moved_pairs.len();
                for (pidx, (src_pos, blk)) in moved_pairs.drain(..).enumerate() {
                    let dst_pos = src_pos.offset(facing);
                    let was_src = pidx < 16 && (pair_dst_was_src_mask & (1u16 << pidx)) != 0;
                    self.set_moving_piston_sync_inplace(
                        dst_pos,
                        Block::MovingPiston {
                            moved: MovedBlock::from_block(blk),
                            facing,
                            extending: true,
                            progress: 0,
                        },
                        was_src,
                    );
                    self.insert_moving_entry(dst_pos, pos, true);
                    changed.push(dst_pos);
                }
                for (src_pos, iv) in moved_invs.drain(..) {
                    self.moving_inventories.insert(src_pos.offset(facing), iv);
                }
                for (src_pos, fstate_opt, frecipe_opt, bstate_opt, cpow) in moved_bes.drain(..) {
                    let dst_pos = src_pos.offset(facing);
                    if let Some(fs) = fstate_opt {
                        self.moving_furnace_state.insert(dst_pos, fs);
                    }
                    if let Some(fr) = frecipe_opt {
                        self.moving_furnace_recipe.insert(dst_pos, fr);
                    }
                    if let Some(bs) = bstate_opt {
                        self.moving_brewing_state.insert(dst_pos, bs);
                    }
                    if cpow {
                        self.moving_crafter_powered.insert(dst_pos);
                    }
                }
                self.piston_moved_buf = moved_pairs;
                self.piston_moved_inv_buf = moved_invs;
                self.piston_moved_be_buf = moved_bes;

                self.set_piston_extended_fast(pos, true);
                self.set_moving_piston_sync_inplace(
                    head_pos,
                    Block::MovingPiston {
                        moved: MovedBlock::PistonHead { facing, sticky },
                        facing,
                        extending: true,
                        progress: 0,
                    },
                    head_was_src,
                );
                self.insert_moving_entry(head_pos, pos, true);
                self.has_moving_pistons = true;

                if self.record_events {
                    self.events.push(SimEvent::PistonExtend {
                        gt: self.gt,
                        pos,
                        moved: moved_count,
                    });
                }
                trace_sim!(self, 
                    2,
                    pos,
                    "piston_extend",
                    format!("facing={} moved={}", facing.as_str(), moved_count),
                    causes,
                );
                self.pop_unsupported_dependents(&mut changed);
                self.pushing_piston = (!self.rules.version.is_bedrock()).then_some(pos);
                self.propagate_instant(&changed, true);
                self.pushing_piston = None;
                changed.clear();
                self.piston_changed_buf = changed;
                self.emit_vibration(pos, VIB_PISTON);
            }
            BlockEvent::PistonRetract(pos) => {
                let (facing, sticky, extended) = if self.fast_grid_valid {
                    let c = self.fast_grid.get(pos).copied().unwrap_or(FastCell::AIR);
                    if c.tag() != FC_PISTON {
                        return;
                    }
                    (c.dir(), c.b0(), c.b1())
                } else {
                    match self.blocks.get(&pos) {
                        Some(&Block::Piston { facing, sticky, extended }) => (facing, sticky, extended),
                        _ => return,
                    }
                };
                if !extended {
                    return;
                }
                // Exact Mojang `PistonBaseBlock.triggerEvent` (`if (bl && (i == 1 || i == 2)) return false;`):
                // If this piston regained power before its queued Retract ran, keep it extended!
                if is_powered_with_qc_fast(
                    self.fast_view(),
                    pos,
                    Some(facing),
                    &self.dust_graph.pointing_masks,
                ) {
                    return;
                }
                let head_pos = pos.offset(facing);
                let mut changed = std::mem::take(&mut self.piston_changed_buf);
                changed.clear();
                changed.push(pos);
                changed.push(head_pos);

                let head_moving_progress = if self.has_moving_pistons {
                    if let Some(me) = self.moving_entries.iter().find(|e| e.pos == head_pos) {
                        if me.extending { Some(me.progress) } else { None }
                    } else {
                        match self.blocks.get(&head_pos) {
                            Some(Block::MovingPiston { extending: true, progress, .. }) => Some(*progress),
                            _ => None,
                        }
                    }
                } else {
                    None
                };
                let head_is_moving = head_moving_progress.is_some();

                // In Java (`rules.sticky_piston_spit == true`), retracting while head is still MovingPiston SPITS pushed blocks!
                // In Bedrock (`rules.sticky_piston_spit == false`), sticky piston finishes extension AND STILL PULLS IT BACK!
                if head_is_moving && self.rules.sticky_piston_spit {
                    let mut owned = [Pos::new(0, 0, 0); 12];
                    let mut owned_len = 0usize;
                    for e in &self.moving_entries {
                        if e.owner == pos && e.pos != head_pos && owned_len < 12 {
                            owned[owned_len] = e.pos;
                            owned_len += 1;
                        }
                    }
                    let did_spit = owned_len > 0;
                    for &mpos in &owned[..owned_len] {
                        let owner = self.take_moving_owner(mpos);
                        if let Some(Block::MovingPiston { moved, .. }) = self.remove_block_sync(mpos) {
                            self.materialize_moved_block(mpos, moved.into_block(), owner, &mut changed);
                        }
                    }
                    self.take_moving_owner(head_pos);
                    self.remove_block_sync(head_pos);
                    self.set_piston_extended_fast(pos, false);
                    let mut pulled_count = 0usize;
                    // Mojang TRIGGER_DROP (same-tick progress==0) never pulls a stationary block;
                    // TRIGGER_CONTRACT (1-RT / progress>=1) pulls when nothing was spit!
                    if sticky && !did_spit && head_moving_progress.unwrap_or(1) > 0 {
                        pulled_count = self.try_sticky_pull(pos, facing, &mut changed);
                    }
                    // Vanilla retracting-base B36 cooldown (2 GT Java / 3 GT Bedrock): prevents instant same-cycle re-extension or pushing!
                    let retract_cd = self.rules.piston_travel_gt.saturating_sub(1) as u64;
                    if retract_cd > 0 {
                        self.set_piston_retracting(pos, self.gt + retract_cd);
                    }
                    if self.record_events {
                        self.events.push(SimEvent::PistonRetract {
                            gt: self.gt,
                            pos,
                            pulled: pulled_count,
                            spit: did_spit,
                        });
                    }
                    if self.record_trace {
                        trace_sim!(self, 
                            2,
                            pos,
                            "piston_retract",
                            format!("spit={} pulled={}", did_spit, pulled_count),
                            causes,
                        );
                    }
                    self.pop_unsupported_dependents(&mut changed);
                    self.propagate_instant(&changed, true);
                    changed.clear();
                    self.piston_changed_buf = changed;
                    self.emit_vibration(pos, VIB_PISTON_RETRACT);
                    return;
                }

                // If Bedrock retracted early (`!sticky_piston_spit`), materialize any owned in-flight blocks first so they get pulled right back!
                if head_is_moving && !self.rules.sticky_piston_spit {
                    let mut owned = [Pos::new(0, 0, 0); 12];
                    let mut owned_len = 0usize;
                    for e in &self.moving_entries {
                        if e.owner == pos && e.pos != head_pos && owned_len < 12 {
                            owned[owned_len] = e.pos;
                            owned_len += 1;
                        }
                    }
                    for &mpos in &owned[..owned_len] {
                        let owner = self.take_moving_owner(mpos);
                        if let Some(Block::MovingPiston { moved, .. }) = self.remove_block_sync(mpos) {
                            self.materialize_moved_block(mpos, moved.into_block(), owner, &mut changed);
                        }
                    }
                }

                // Normal retraction
                self.remove_block_sync(head_pos);
                self.take_moving_owner(head_pos);
                self.set_piston_extended_fast(pos, false);

                let pulled_count = if sticky {
                    self.try_sticky_pull(pos, facing, &mut changed)
                } else {
                    0
                };
                let retract_cd = self.rules.piston_travel_gt.saturating_sub(1) as u64;
                if retract_cd > 0 {
                    self.set_piston_retracting(pos, self.gt + retract_cd);
                }

                if self.record_events {
                    self.events.push(SimEvent::PistonRetract {
                        gt: self.gt,
                        pos,
                        pulled: pulled_count,
                        spit: false,
                    });
                }
                trace_sim!(self, 
                    2,
                    pos,
                    "piston_retract",
                    format!("spit=false pulled={}", pulled_count),
                    causes,
                );
                self.pop_unsupported_dependents(&mut changed);
                self.propagate_instant(&changed, true);
                changed.clear();
                self.piston_changed_buf = changed;
                self.emit_vibration(pos, VIB_PISTON_RETRACT);
            }
        }
    }

    #[inline]
    fn is_coral_fan_block(b: &Block) -> bool {
        matches!(
            b,
            Block::Custom { id, .. }
                if id.ends_with("_coral_fan") || id.ends_with("_coral_wall_fan")
        )
    }

    fn try_java_tnt_dupe(
        &mut self,
        piston_pos: Pos,
        tnt_positions: &[Pos],
        coral_positions: &[Pos],
        detector_rails: &[(Pos, bool)],
        has_slime_or_honey: bool,
        stroke: &'static str,
    ) {
        if self.rules.bedrock_random_order
            || !has_slime_or_honey
            || tnt_positions.is_empty()
            || coral_positions.is_empty()
            || detector_rails.is_empty()
        {
            return;
        }
        let has_active_detector = detector_rails.iter().any(|&(rpos, rail_powered)| {
            rail_powered
                || self.entities.iter().any(|e| {
                    e.alive
                        && matches!(e.kind, EntityKind::Minecart { .. })
                        && (e.block_pos() == rpos
                            || ((e.pos[0] - (rpos.x as f64 + 0.5)).abs() < 0.75
                                && (e.pos[2] - (rpos.z as f64 + 0.5)).abs() < 0.75
                                && (e.pos[1] - rpos.y as f64).abs() < 0.75))
                })
        });
        if !has_active_detector {
            return;
        }
        for &tp in tnt_positions {
            if !coral_positions.iter().any(|&cp| tp.manhattan(cp) <= 2) {
                continue;
            }
            let tid = self.next_entity_id;
            self.next_entity_id += 1;
            self.entities.push(Entity {
                id: tid,
                pos: [tp.x as f64 + 0.5, tp.y as f64, tp.z as f64 + 0.5],
                vel: primed_tnt_velocity(self.world_rng_state, tid),
                kind: EntityKind::PrimedTnt { fuse: 80 },
                age: 0,
                on_ground: false,
                alive: true,
            });
            if self.record_events {
                self.events.push(SimEvent::TntIgnited { gt: self.gt, pos: tp });
            }
            trace_sim!(
                self,
                2,
                tp,
                "tnt_dupe",
                format!("Java coral+rail TNT dupe ({}, fuse=80 GT)", stroke),
                vec![piston_pos]
            );
        }
    }

    fn try_sticky_pull(&mut self, pos: Pos, facing: Dir, changed: &mut Vec<Pos>) -> usize {
        let pull_origin = pos.offset_n(facing, 2);
        let mut pullable_confirmed = false;
        if self.fast_grid_valid {
            let fc = self.fast_grid.get(pull_origin).copied().unwrap_or(FastCell::AIR);
            if matches!(fc.tag(), FC_AIR | FC_MOVING_PISTON) {
                return 0;
            }
            if fc.tag() != FC_FALLBACK {
                if !fc.is_pullable() {
                    return 0;
                }
                pullable_confirmed = true;
            }
        }
        if !pullable_confirmed {
            let pull_blk = get_block(&self.blocks, pull_origin);
            if !pull_blk.is_pullable_in(self.rules) {
                return 0;
            }
        }
        let Some(structure) = resolve_piston_structure_fast(
            self.fast_view(),
            pos,
            facing.opposite(),
            pull_origin,
        ) else {
            return 0;
        };
        if !self.retracting_pistons.is_empty()
            && structure
                .to_move()
                .iter()
                .any(|&mp| self.is_piston_retracting(mp))
        {
            return 0;
        }
        let pre_existing_ent_len = self.entities.len();
        let mut pull_coral_positions = [Pos::new(0, 0, 0); 12];
        let mut pull_coral_len = 0usize;
        for dpos in structure.destroy_iter() {
            if let Some(destroyed) = self.remove_block_sync(dpos) {
                self.waterlogged.remove(&dpos);
                if Self::is_coral_fan_block(&destroyed) && pull_coral_len < 12 {
                    pull_coral_positions[pull_coral_len] = dpos;
                    pull_coral_len += 1;
                }
                let removed_inv = self.inventories.remove(&dpos);
                self.furnace_state.remove(&dpos);
                self.brewing_state.remove(&dpos);
                self.campfire_state.remove(&dpos);
                self.crafter_powered.remove(&dpos);
                if let Block::Custom { ref id, .. } = destroyed {
                    if id == "melon" || id == "pumpkin" {
                        self.detach_adjacent_fruit_stems(dpos, Some(id.as_str()), changed);
                    }
                }
                if self.has_tripwire_hooks && is_tripwire_string(&destroyed) {
                    self.sync_tripwire_hooks_for_ex(dpos, changed, true, true);
                }
                let is_dec_pot = matches!(&destroyed, Block::Custom { id, .. } if id == "decorated_pot");
                let shulk_item_name: Option<String> = match &destroyed {
                    Block::Container {
                        kind: ContainerKind::ShulkerBox,
                        ..
                    } => Some("shulker_box".into()),
                    Block::Custom { id, .. } if id == "shulker_box" || id.ends_with("_shulker_box") => {
                        Some(id.clone())
                    }
                    _ => None,
                };
                if is_dec_pot {
                    let pid = self.next_entity_id;
                    self.next_entity_id += 1;
                    self.entities.push(Entity {
                        id: pid,
                        pos: [dpos.x as f64 + 0.5, dpos.y as f64 + 0.25, dpos.z as f64 + 0.5],
                        vel: [0.0, 0.06, 0.0],
                        kind: EntityKind::Item { name: "decorated_pot".into(), count: 1 },
                        age: 0,
                        on_ground: false,
                        alive: true,
                    });
                    if let Some(pinv) = removed_inv {
                        for st in pinv.slots.into_iter().flatten() {
                            if st.count > 0 {
                                let iid = self.next_entity_id;
                                self.next_entity_id += 1;
                                self.entities.push(Entity {
                                    id: iid,
                                    pos: [dpos.x as f64 + 0.5, dpos.y as f64 + 0.25, dpos.z as f64 + 0.5],
                                    vel: [0.0, 0.08, 0.0],
                                    kind: EntityKind::Item { name: st.item, count: st.count as u16 },
                                    age: 0,
                                    on_ground: false,
                                    alive: true,
                                });
                            }
                        }
                    }
                } else if let Some(shulk_name) = shulk_item_name {
                    let id = self.next_entity_id;
                    self.next_entity_id += 1;
                    if let Some(inv) = removed_inv {
                        self.entity_meta.entry(id).or_default().shulker_contents = Some(inv);
                    }
                    self.entities.push(Entity {
                        id,
                        pos: [dpos.x as f64 + 0.5, dpos.y as f64 + 0.25, dpos.z as f64 + 0.5],
                        vel: [0.0, 0.05, 0.0],
                        kind: EntityKind::Item {
                            name: shulk_name,
                            count: 1,
                        },
                        age: 0,
                        on_ground: false,
                        alive: true,
                    });
                } else if let Some(sap_item) = destroyed.leaf_sapling_drop() {
                    let h = dpos
                        .x
                        .wrapping_mul(73_856_093)
                        ^ dpos.y.wrapping_mul(19_349_663)
                        ^ dpos.z.wrapping_mul(83_492_791)
                        ^ (self.gt as i32);
                    if h.rem_euclid(16) == 0 {
                        let id = self.next_entity_id;
                        self.next_entity_id += 1;
                        self.entities.push(Entity {
                            id,
                            pos: [dpos.x as f64 + 0.5, dpos.y as f64 + 0.25, dpos.z as f64 + 0.5],
                            vel: [0.0, 0.08, 0.0],
                            kind: EntityKind::Item {
                                name: sap_item.into(),
                                count: 1,
                            },
                            age: 0,
                            on_ground: false,
                            alive: true,
                        });
                    }
                } else if destroyed.is_kelp() {
                    self.break_kelp_column_to_water(dpos, true, changed);
                } else if let Some((drop_item, drop_cnt)) = destroyed.harvest_item_drop() {
                    let id = self.next_entity_id;
                    self.next_entity_id += 1;
                    self.entities.push(Entity {
                        id,
                        pos: [dpos.x as f64 + 0.5, dpos.y as f64 + 0.25, dpos.z as f64 + 0.5],
                        vel: [0.0, 0.08, 0.0],
                        kind: EntityKind::Item {
                            name: drop_item.into(),
                            count: drop_cnt,
                        },
                        age: 0,
                        on_ground: false,
                        alive: true,
                    });
                }
            }
            changed.push(dpos);
        }
        let pull_dir = facing.opposite();
        let (pdx, pdy, pdz) = pull_dir.delta();
        let track_ent = !self.entities.is_empty();
        let to_move_slice = structure.to_move();
        let n_move = to_move_slice.len().min(12);
        let mut overwritten_src_mask: u16 = 0;
        let mut dst_was_src_mask: u16 = 0;
        for i in 0..n_move {
            let dp = to_move_slice[i].offset(pull_dir);
            for j in 0..n_move {
                if to_move_slice[j] == dp {
                    overwritten_src_mask |= 1u16 << j;
                    dst_was_src_mask |= 1u16 << i;
                }
            }
        }
        let mut pulled_pairs = std::mem::take(&mut self.piston_moved_buf);
        pulled_pairs.clear();
        let mut pulled_invs = std::mem::take(&mut self.piston_moved_inv_buf);
        pulled_invs.clear();
        let mut pulled_bes = std::mem::take(&mut self.piston_moved_be_buf);
        pulled_bes.clear();
        let mut pull_slime_dsts = [Pos::new(0, 0, 0); 12];
        let mut pull_slime_len = 0usize;
        let mut pull_honey_srcs = [Pos::new(0, 0, 0); 12];
        let mut pull_honey_len = 0usize;
        let mut pull_rail_srcs = [Pos::new(0, 0, 0); 12];
        let mut pull_rail_len = 0usize;
        let mut pull_tnt_positions = [Pos::new(0, 0, 0); 12];
        let mut pull_tnt_len = 0usize;
        let mut pull_detector_rails = [(Pos::new(0, 0, 0), false); 12];
        let mut pull_det_len = 0usize;
        let mut pull_has_slime_or_honey = false;
        let mut pull_cells = [Pos::new(0, 0, 0); 12];
        let mut pull_cells_len = 0usize;
        let mut pair_dst_was_src_mask: u16 = 0;
        for (mi, &mpos) in to_move_slice.iter().enumerate() {
            let keep_ph = mi < 12 && (overwritten_src_mask & (1u16 << mi)) != 0;
            if let Some(mut blk) = self.remove_block_sync_opt(mpos, keep_ph) {
                if self.has_zero_tick_plants {
                    self.handle_zero_tick_plant_soil_shift(mpos, changed);
                }
                if self.has_campfires {
                    self.sync_campfire_signal_fire(mpos, changed);
                }
                if !self.waterlogged.is_empty() { self.waterlogged.remove(&mpos); }
                let maybe_be = matches!(
                    &blk,
                    Block::Container { .. }
                        | Block::Hopper { .. }
                        | Block::Dropper { .. }
                        | Block::Dispenser { .. }
                        | Block::Custom { .. }
                );
                if maybe_be {
                    // Wave 19 Perf P0.2: Gate `cached_furnaces` scan by `maybe_be` AND evict `mpos` via `swap_remove`!
                    let frecipe = if self.has_furnaces
                        && !self.cached_furnaces.is_empty()
                        && furnace_kind_flags(&blk).is_some()
                    {
                        self.cached_furnaces
                            .iter()
                            .position(|f| f.pos == mpos)
                            .map(|idx| {
                                let f = self.cached_furnaces.swap_remove(idx);
                                (f.cached_out, f.recipe_dirty)
                            })
                    } else {
                        None
                    };
                    if !self.inventories.is_empty() {
                        if let Some(inv) = self.inventories.remove(&mpos) {
                            pulled_invs.push((mpos, inv));
                        }
                    }
                    let fstate = if !self.furnace_state.is_empty() { self.furnace_state.remove(&mpos) } else { None };
                    let bstate = if !self.brewing_state.is_empty() { self.brewing_state.remove(&mpos) } else { None };
                    let cpow = !self.crafter_powered.is_empty() && self.crafter_powered.remove(&mpos);
                    if fstate.is_some() || frecipe.is_some() || bstate.is_some() || cpow {
                        pulled_bes.push((mpos, fstate, frecipe, bstate, cpow));
                    }
                }
                if blk.is_slime_sticky() {
                    pull_has_slime_or_honey = true;
                    if track_ent && pull_slime_len < 12 {
                        pull_slime_dsts[pull_slime_len] = mpos.offset(pull_dir);
                        pull_slime_len += 1;
                    }
                } else if blk.is_honey_sticky() {
                    pull_has_slime_or_honey = true;
                    if track_ent && pull_honey_len < 12 {
                        pull_honey_srcs[pull_honey_len] = mpos;
                        pull_honey_len += 1;
                    }
                } else if matches!(blk, Block::Tnt) {
                    if pull_tnt_len < 12 {
                        pull_tnt_positions[pull_tnt_len] = mpos;
                        pull_tnt_len += 1;
                    }
                } else if let Block::Rail { kind, powered, .. } = blk {
                    if track_ent && pull_rail_len < 12 {
                        pull_rail_srcs[pull_rail_len] = mpos;
                        pull_rail_len += 1;
                    }
                    if kind == RailKind::Detector && pull_det_len < 12 {
                        pull_detector_rails[pull_det_len] = (mpos, powered);
                        pull_det_len += 1;
                    }
                } else if let Block::Custom { ref id, ref mut props, .. } = blk {
                    if (id.ends_with("_coral_fan") || id.ends_with("_coral_wall_fan")) && pull_coral_len < 12 {
                        pull_coral_positions[pull_coral_len] = mpos;
                        pull_coral_len += 1;
                    }
                    if props.get("waterlogged").map(String::as_str) == Some("true") {
                        props.insert("waterlogged".into(), "false".into());
                    }
                }
                if track_ent && pull_cells_len < 12 {
                    pull_cells[pull_cells_len] = mpos.offset(pull_dir);
                    pull_cells_len += 1;
                }
                let pidx = pulled_pairs.len();
                if mi < 12 && pidx < 16 && (dst_was_src_mask & (1u16 << mi)) != 0 {
                    pair_dst_was_src_mask |= 1u16 << pidx;
                }
                pulled_pairs.push((mpos, blk));
                changed.push(mpos);
            }
        }
        // Exact Java Edition Coral-Rail TNT Duping (pull stroke): also dupes on retraction!
        if pull_tnt_len > 0 && pull_has_slime_or_honey {
            self.try_java_tnt_dupe(
                pos,
                &pull_tnt_positions[..pull_tnt_len],
                &pull_coral_positions[..pull_coral_len],
                &pull_detector_rails[..pull_det_len],
                pull_has_slime_or_honey,
                "pull",
            );
        }
        // Vanilla PistonMovingBlockEntity entity transport during sticky retraction (Honey top-riding + rail minecart carry + colliding push + Trident Killer + Slime launch)!
        // Wave 18 P0.5: Fast AABB bounding-box rejection skips scanning cells for distant entities!
        if !self.entities.is_empty() && (pull_cells_len > 0 || pull_honey_len > 0 || pull_rail_len > 0) {
            let mut pmin = Pos::new(i32::MAX, i32::MAX, i32::MAX);
            let mut pmax = Pos::new(i32::MIN, i32::MIN, i32::MIN);
            for &pc in &pull_cells[..pull_cells_len] {
                pmin.x = pmin.x.min(pc.x); pmin.y = pmin.y.min(pc.y); pmin.z = pmin.z.min(pc.z);
                pmax.x = pmax.x.max(pc.x); pmax.y = pmax.y.max(pc.y); pmax.z = pmax.z.max(pc.z);
            }
            for &hp in &pull_honey_srcs[..pull_honey_len] {
                pmin.x = pmin.x.min(hp.x); pmin.y = pmin.y.min(hp.y); pmin.z = pmin.z.min(hp.z);
                pmax.x = pmax.x.max(hp.x); pmax.y = pmax.y.max(hp.y + 1); pmax.z = pmax.z.max(hp.z);
            }
            for &rp in &pull_rail_srcs[..pull_rail_len] {
                pmin.x = pmin.x.min(rp.x); pmin.y = pmin.y.min(rp.y); pmin.z = pmin.z.min(rp.z);
                pmax.x = pmax.x.max(rp.x); pmax.y = pmax.y.max(rp.y); pmax.z = pmax.z.max(rp.z);
            }
            let bx_lo = (pmin.x as f64) - 2.0;
            let bx_hi = (pmax.x as f64) + 3.0;
            let by_lo = (pmin.y as f64) - 2.5;
            let by_hi = (pmax.y as f64) + 3.0;
            let bz_lo = (pmin.z as f64) - 2.0;
            let bz_hi = (pmax.z as f64) + 3.0;
            let mut retract_tridents: Vec<[f64; 3]> = Vec::new();
            for ent in &mut self.entities[..pre_existing_ent_len] {
                if !ent.alive
                    || ent.pos[0] < bx_lo || ent.pos[0] > bx_hi
                    || ent.pos[1] < by_lo || ent.pos[1] > by_hi
                    || ent.pos[2] < bz_lo || ent.pos[2] > bz_hi
                    || matches!(
                        ent.kind,
                        EntityKind::ItemFrame { .. }
                            | EntityKind::Mob {
                                mob_type: MobKind::Shulker,
                                ..
                            }
                    )
                {
                    continue;
                }
                let ebp = ent.block_pos();
                let riding_honey = pdy == 0
                    && pull_honey_srcs[..pull_honey_len].iter().any(|&hp| {
                        (ebp == hp || ebp == hp.offset(Dir::Up))
                            && ent.pos[1] >= (hp.y as f64 + 0.85)
                            && ent.pos[1] <= (hp.y as f64 + 1.25)
                    });
                let riding_moved_rail = matches!(ent.kind, EntityKind::Minecart { .. })
                    && pull_rail_srcs[..pull_rail_len].iter().any(|&rp| ebp == rp);
                let hw = ent.half_width();
                let h = ent.height();
                let hit_cell = pull_cells[..pull_cells_len].iter().copied().find(|&pc| {
                    (ent.pos[0] + hw) > (pc.x as f64 + 0.01)
                        && (ent.pos[0] - hw) < (pc.x as f64 + 0.99)
                        && (ent.pos[1] + h) > (pc.y as f64 + 0.01)
                        && ent.pos[1] < (pc.y as f64 + 0.99)
                        && (ent.pos[2] + hw) > (pc.z as f64 + 0.01)
                        && (ent.pos[2] - hw) < (pc.z as f64 + 0.99)
                });
                if riding_honey {
                    ent.pos[0] += pdx as f64;
                    ent.pos[2] += pdz as f64;
                } else if riding_moved_rail {
                    ent.pos[0] += pdx as f64;
                    ent.pos[1] += pdy as f64;
                    ent.pos[2] += pdz as f64;
                } else if let Some(pc) = hit_cell {
                    let nx = if pdx > 0 {
                        ent.pos[0].max(pc.x as f64 + 1.0 + hw + 0.01)
                    } else if pdx < 0 {
                        ent.pos[0].min(pc.x as f64 - hw - 0.01)
                    } else {
                        ent.pos[0]
                    };
                    let ny = if pdy > 0 {
                        ent.pos[1].max(pc.y as f64 + 1.0 + 0.01)
                    } else if pdy < 0 {
                        ent.pos[1].min(pc.y as f64 - h - 0.01)
                    } else {
                        ent.pos[1]
                    };
                    let nz = if pdz > 0 {
                        ent.pos[2].max(pc.z as f64 + 1.0 + hw + 0.01)
                    } else if pdz < 0 {
                        ent.pos[2].min(pc.z as f64 - hw - 0.01)
                    } else {
                        ent.pos[2]
                    };
                    let dst_ent_bp = Pos::new(nx.floor() as i32, ny.floor() as i32, nz.floor() as i32);
                    if !get_block(&self.blocks, dst_ent_bp).is_collidable() {
                        ent.pos[0] = nx;
                        ent.pos[1] = ny;
                        ent.pos[2] = nz;
                    }
                    ent.vel[0] += pdx as f64 * 0.25;
                    ent.vel[1] += pdy as f64 * 0.25;
                    ent.vel[2] += pdz as f64 * 0.25;
                    if matches!(
                        ent.kind,
                        EntityKind::Projectile {
                            kind: ProjectileKind::Trident,
                            ..
                        }
                    ) {
                        retract_tridents.push(ent.pos);
                    }
                }
            }
            for tpos in retract_tridents {
                let mut killed_drops: Vec<Entity> = Vec::new();
                let mut cat_triggers: Vec<(Pos, Pos, u16)> = Vec::new();
                for ent in &mut self.entities {
                    if !ent.alive {
                        continue;
                    }
                    let d2 = (ent.pos[0] - tpos[0]).powi(2)
                        + (ent.pos[1] - tpos[1]).powi(2)
                        + (ent.pos[2] - tpos[2]).powi(2);
                    if d2 <= 2.25 {
                        if let EntityKind::Mob {
                            mob_type,
                            health,
                            max_health,
                            sheared,
                            hurt_cooldown,
                            on_fire,
                            ..
                        } = &mut ent.kind
                        {
                            if *hurt_cooldown == 0 {
                                *health -= 8.0;
                                *hurt_cooldown = 10;
                                if *health <= 0.0 {
                                    ent.alive = false;
                                    let dp = [ent.pos[0], ent.pos[1] + 0.2, ent.pos[2]];
                                    let split_sz = MobKind::slime_size_of(*max_health, self.entity_meta.get(&ent.id));
                                    if matches!(*mob_type, MobKind::Slime | MobKind::MagmaCube) && split_sz > 1 {
                                        spawn_slime_split_children(
                                            *mob_type,
                                            ent.pos,
                                            split_sz,
                                            &mut self.next_entity_id,
                                            &mut self.entity_meta,
                                            &mut self.world_rng_state,
                                            &mut killed_drops,
                                        );
                                    }
                                    for (li, lc) in mob_type.death_loot_sized(*sheared, *on_fire > 0, split_sz) {
                                        let lid = self.next_entity_id;
                                        self.next_entity_id += 1;
                                        killed_drops.push(Entity {
                                            id: lid,
                                            pos: dp,
                                            vel: [0.0, 0.06, 0.0],
                                            kind: EntityKind::Item {
                                                name: li.into(),
                                                count: lc,
                                            },
                                            age: 0,
                                            on_ground: false,
                                            alive: true,
                                        });
                                    }
                                    let xp = mob_type.xp_value_sized(split_sz);
                                    if xp > 0 {
                                        let mut intercepted = false;
                                        if self.has_sculk_catalysts && self.rules.has_sculk {
                                            let rad = self.rules.sculk_catalyst_radius as f64;
                                            let rad2 = rad * rad;
                                            let mut best_cat: Option<(f64, Pos)> = None;
                                            for (&cp, cb) in &self.blocks {
                                                if matches!(cb, Block::Custom { id, .. } if id == "sculk_catalyst") {
                                                    let dx = (cp.x as f64 + 0.5) - dp[0];
                                                    let dy = (cp.y as f64 + 0.5) - dp[1];
                                                    let dz = (cp.z as f64 + 0.5) - dp[2];
                                                    let cd2 = dx * dx + dy * dy + dz * dz;
                                                    if cd2 <= rad2 && best_cat.map(|(bd, _)| cd2 < bd).unwrap_or(true) {
                                                        best_cat = Some((cd2, cp));
                                                    }
                                                }
                                            }
                                            if let Some((_, cat_pos)) = best_cat {
                                                intercepted = true;
                                                let dbp = Pos::new(dp[0].floor() as i32, dp[1].floor() as i32, dp[2].floor() as i32);
                                                cat_triggers.push((cat_pos, dbp, xp));
                                            }
                                        }
                                        if !intercepted {
                                            let xid = self.next_entity_id;
                                            self.next_entity_id += 1;
                                            killed_drops.push(Entity {
                                                id: xid,
                                                pos: dp,
                                                vel: [0.0, 0.08, 0.0],
                                                kind: EntityKind::XpOrb { value: xp },
                                                age: 0,
                                                on_ground: false,
                                                alive: true,
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                self.entities.extend(killed_drops);
                for (cat_pos, dbp, xp) in cat_triggers {
                    self.trigger_sculk_catalyst(cat_pos, dbp, xp, changed);
                }
            }
            if pull_slime_len > 0 && !self.entities.is_empty() {
                let (mut ux0, mut ux1, mut uy0, mut uy1, mut uz0, mut uz1) =
                    (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
                for &sd in &pull_slime_dsts[..pull_slime_len] {
                    ux0 = ux0.min(sd.x as f64 - 0.15);
                    ux1 = ux1.max(sd.x as f64 + 1.15);
                    uy0 = uy0.min(if pdy == 0 { sd.y as f64 + 0.02 } else { sd.y as f64 - 0.25 });
                    uy1 = uy1.max(if pdy == 0 { sd.y as f64 + 0.98 } else { sd.y as f64 + 1.25 });
                    uz0 = uz0.min(sd.z as f64 - 0.15);
                    uz1 = uz1.max(sd.z as f64 + 1.15);
                }
                for ent in &mut self.entities {
                    if !ent.alive
                        || matches!(
                            ent.kind,
                            EntityKind::ItemFrame { .. }
                                | EntityKind::Mob {
                                    mob_type: MobKind::Shulker,
                                    ..
                                }
                        )
                    {
                        continue;
                    }
                    let hw = ent.half_width();
                    let h = ent.height();
                    if (ent.pos[0] + hw) <= ux0
                        || (ent.pos[0] - hw) >= ux1
                        || (ent.pos[1] + h) <= uy0
                        || ent.pos[1] >= uy1
                        || (ent.pos[2] + hw) <= uz0
                        || (ent.pos[2] - hw) >= uz1
                    {
                        continue;
                    }
                    for &sd in &pull_slime_dsts[..pull_slime_len] {
                        let fx0 = sd.x as f64 - 0.15;
                        let fx1 = sd.x as f64 + 1.15;
                        let fy0 = if pdy == 0 { sd.y as f64 + 0.02 } else { sd.y as f64 - 0.25 };
                        let fy1 = if pdy == 0 { sd.y as f64 + 0.98 } else { sd.y as f64 + 1.25 };
                        let fz0 = sd.z as f64 - 0.15;
                        let fz1 = sd.z as f64 + 1.15;
                        if (ent.pos[0] + hw) > fx0
                            && (ent.pos[0] - hw) < fx1
                            && (ent.pos[1] + h) > fy0
                            && ent.pos[1] < fy1
                            && (ent.pos[2] + hw) > fz0
                            && (ent.pos[2] - hw) < fz1
                        {
                            if pdx != 0 { ent.vel[0] = pdx as f64 * 1.0; }
                            if pdy != 0 { ent.vel[1] = pdy as f64 * 1.0; ent.on_ground = false; }
                            if pdz != 0 { ent.vel[2] = pdz as f64 * 1.0; }
                            break;
                        }
                    }
                }
            }
        }
        let pulled_count = pulled_pairs.len();
        for (pidx, (src_pos, blk)) in pulled_pairs.drain(..).enumerate() {
            let dst_pos = src_pos.offset(pull_dir);
            let was_src = pidx < 16 && (pair_dst_was_src_mask & (1u16 << pidx)) != 0;
            self.set_moving_piston_sync_inplace(
                dst_pos,
                Block::MovingPiston {
                    moved: MovedBlock::from_block(blk),
                    facing: pull_dir,
                    extending: false,
                    progress: 0,
                },
                was_src,
            );
            self.insert_moving_entry(dst_pos, pos, false);
            self.has_moving_pistons = true;
            changed.push(dst_pos);
        }
        for (src_pos, iv) in pulled_invs.drain(..) {
            self.moving_inventories.insert(src_pos.offset(pull_dir), iv);
        }
        for (src_pos, fstate_opt, frecipe_opt, bstate_opt, cpow) in pulled_bes.drain(..) {
            let dst_pos = src_pos.offset(pull_dir);
            if let Some(fs) = fstate_opt {
                self.moving_furnace_state.insert(dst_pos, fs);
            }
            if let Some(fr) = frecipe_opt {
                self.moving_furnace_recipe.insert(dst_pos, fr);
            }
            if let Some(bs) = bstate_opt {
                self.moving_brewing_state.insert(dst_pos, bs);
            }
            if cpow {
                self.moving_crafter_powered.insert(dst_pos);
            }
        }
        self.piston_moved_buf = pulled_pairs;
        self.piston_moved_inv_buf = pulled_invs;
        self.piston_moved_be_buf = pulled_bes;
        pulled_count
    }

    /// Shared B36 materialization helper used by early-spit, Bedrock-cancel, and normal arrival!
    fn materialize_moved_block(
        &mut self,
        mpos: Pos,
        mut moved: Block,
        owner: Option<Pos>,
        changed: &mut Vec<Pos>,
    ) {
        let mut schedule_obs_pulse = false;
        if let Block::Observer { powered, .. } = &mut moved {
            if *powered {
                *powered = false;
            } else {
                schedule_obs_pulse = true;
            }
        }
        if moved.is_air() {
            if !self.moving_inventories.is_empty() { self.moving_inventories.remove(&mpos); }
            if !self.moving_furnace_state.is_empty() { self.moving_furnace_state.remove(&mpos); }
            if !self.moving_furnace_recipe.is_empty() { self.moving_furnace_recipe.remove(&mpos); }
            if !self.moving_brewing_state.is_empty() { self.moving_brewing_state.remove(&mpos); }
            if !self.moving_crafter_powered.is_empty() { self.moving_crafter_powered.remove(&mpos); }
        } else {
            let new_furn = furnace_kind_flags(&moved);
            let new_brew = is_brewing_stand_block(&moved);
            let needs_rail_phys = matches!(
                &moved,
                Block::Rail { .. } | Block::PressurePlate { .. } | Block::Tripwire { .. }
            ) || matches!(&moved, Block::Custom { id, .. } if id == "beehive" || id == "bee_nest" || id == "turtle_egg");
            let needs_be_rebuild = matches!(&moved, Block::Hopper { .. })
                || (self.has_hoppers && is_be_or_container_block(&moved));
            let needs_dust = matches!(&moved, Block::Dust { .. });
            self.note_block_inserted(&moved);
            self.set_block_sync(mpos, moved);
            self.light_cache_dirty = true;
            if needs_rail_phys {
                self.rail_cache_dirty = true;
                self.physics_cache_dirty = true;
            }
            if needs_be_rebuild {
                self.be_cache_dirty = true;
            }
            if let Some((bl, sm)) = new_furn {
                self.has_furnaces = true;
                let (saved_out, saved_dirty) = self
                    .moving_furnace_recipe
                    .remove(&mpos)
                    .unwrap_or((None, true));
                if !self.be_cache_dirty {
                    if let Some(existing) = self.cached_furnaces.iter_mut().find(|f| f.pos == mpos) {
                        existing.cached_out = saved_out;
                        existing.recipe_dirty = saved_dirty;
                        existing.fast_active = false;
                    } else {
                        self.cached_furnaces.push(CachedFurnace::new(mpos, bl, sm, saved_dirty, saved_out));
                    }
                }
                self.furnaces_need_wake = true;
                self.all_furnaces_sleeping = false;
            }
            if new_brew {
                self.has_brewing_stands = true;
                if !self.be_cache_dirty && !self.cached_brewing_stands.contains(&mpos) {
                    self.cached_brewing_stands.push(mpos);
                }
                self.brewing_need_wake = true;
                self.all_brewing_sleeping = false;
            }
            if needs_dust {
                self.has_dust = true;
                self.dust_graph_dirty = true;
                self.dust_positions_dirty = true;
            }
            if self.has_hoppers {
                self.wake_hoppers_if_near(mpos);
            }
            if !self.moving_inventories.is_empty() {
                if let Some(iv) = self.moving_inventories.remove(&mpos) {
                    self.inventories.insert(mpos, iv);
                }
            }
            if !self.moving_furnace_state.is_empty() {
                if let Some(fs) = self.moving_furnace_state.remove(&mpos) {
                    self.furnace_state.insert(mpos, fs);
                }
            }
            if !self.moving_brewing_state.is_empty() {
                if let Some(bs) = self.moving_brewing_state.remove(&mpos) {
                    self.brewing_state.insert(mpos, bs);
                }
            }
            if !self.moving_crafter_powered.is_empty() && self.moving_crafter_powered.remove(&mpos) {
                self.crafter_powered.insert(mpos);
            }
            if self.has_sponges {
                self.try_dry_wet_sponge_nether(mpos, changed);
                self.try_absorb_sponge(mpos, changed);
            }
            if self.has_campfires {
                self.sync_campfire_signal_fire(mpos, changed);
            }
        }
        if schedule_obs_pulse {
            self.schedule_tick_caused(mpos, TickKind::ObserverOn, 2, 0, owner);
        }
        changed.push(mpos);
    }

    fn tick_block_entities(&mut self) {
        if !self.hoppers_eligible_suck_buf.is_empty() {
            self.hoppers_eligible_suck_buf.clear();
        }
        if !self.has_moving_pistons
            && self.retracting_pistons.is_empty()
            && self.campfire_state.is_empty()
            && self.jukebox_state.is_empty()
            && !self.has_hoppers
            && !self.has_furnaces
            && !self.has_brewing_stands
        {
            return;
        }
        let mut changed = std::mem::take(&mut self.be_changed_buf);
        changed.clear();
        let finish_threshold = self.rules.piston_travel_gt;

        if !self.retracting_pistons.is_empty() {
            let cur_gt = self.gt;
            self.retracting_pistons.retain(|&(ppos, until)| {
                if cur_gt >= until {
                    changed.push(ppos);
                    false
                } else {
                    true
                }
            });
        }

        if self.has_moving_pistons {
            if !self.moving_entries.is_empty() {
                // Wave 17 Perf P0: O(k) progress advance on non-finishing ticks (ZERO copy, ZERO sort, ZERO take_moving_owner)!
                let mut any_finishing = false;
                let mut still_moving = false;
                for me in &mut self.moving_entries {
                    me.progress += 1;
                    if me.progress >= finish_threshold {
                        any_finishing = true;
                    } else {
                        still_moving = true;
                    }
                }
                if !any_finishing {
                    // Wave 18 P0.3: Skip BTreeMap::get_mut progress writes on non-finishing B36 ticks inside `step_ticks` / `defer_block_sync`!
                    if !(self.defer_b36_progress || self.defer_block_sync) || self.track_dirty {
                        let track = self.track_dirty;
                        for i in 0..self.moving_entries.len() {
                            let mpos = self.moving_entries[i].pos;
                            let prog = self.moving_entries[i].progress;
                            if track {
                                self.note_dirty_before(mpos);
                            }
                            if let Some(Block::MovingPiston { progress, .. }) = self.blocks.get_mut(&mpos) {
                                *progress = prog;
                            }
                        }
                    }
                    self.has_moving_pistons = still_moving;
                } else {
                    // Split finishing entries out, update non-finishing progress in-place, sort ONLY finishing entries by Pos!
                    let mut finishing: [(Pos, Pos); 16] = [(Pos::new(0, 0, 0), Pos::new(0, 0, 0)); 16];
                    let mut fin_len = 0usize;
                    let mut fin_overflow: Vec<(Pos, Pos)> = Vec::new();
                    let mut keep_i = 0usize;
                    let sync_prog = !(self.defer_b36_progress || self.defer_block_sync) || self.track_dirty;
                    while keep_i < self.moving_entries.len() {
                        if self.moving_entries[keep_i].progress >= finish_threshold {
                            let me = self.moving_entries.swap_remove(keep_i);
                            if fin_len < 16 {
                                finishing[fin_len] = (me.pos, me.owner);
                                fin_len += 1;
                            } else {
                                fin_overflow.push((me.pos, me.owner));
                            }
                        } else {
                            if sync_prog {
                                let mpos = self.moving_entries[keep_i].pos;
                                let prog = self.moving_entries[keep_i].progress;
                                if self.track_dirty {
                                    self.note_dirty_before(mpos);
                                }
                                if let Some(Block::MovingPiston { progress, .. }) = self.blocks.get_mut(&mpos) {
                                    *progress = prog;
                                }
                            }
                            keep_i += 1;
                        }
                    }
                    let fin_iter_slice: Vec<(Pos, Pos)> = if fin_overflow.is_empty() {
                        if fin_len > 1 {
                            finishing[..fin_len].sort_unstable_by_key(|&(p, _)| p);
                        }
                        Vec::new()
                    } else {
                        let mut all = Vec::with_capacity(fin_len + fin_overflow.len());
                        all.extend_from_slice(&finishing[..fin_len]);
                        all.extend(fin_overflow);
                        all.sort_unstable_by_key(|&(p, _)| p);
                        all
                    };
                    let slice_ref: &[(Pos, Pos)] = if fin_iter_slice.is_empty() {
                        &finishing[..fin_len]
                    } else {
                        &fin_iter_slice[..]
                    };
                    for &(mpos, owner_pos) in slice_ref {
                        self.note_dirty_before(mpos);
                        let mut removed_air = false;
                        let mut obs_pulse = false;
                        let mut aname = String::new();
                        let mut sync_cell: Option<FastCell> = None;
                        let mut new_furn: Option<(bool, bool)> = None;
                        let mut new_brew = false;
                        let mut needs_rail_phys = false;
                        let mut needs_be_rebuild = false;
                        let mut needs_dust = false;
                        let mut new_simple_rt = false;
                        let mut new_special_rt = false;
                        let mut new_slippery = false;
                        let mut maybe_has_be = false;
                        let mut materialized = false;
                        if let Some(entry) = self.blocks.get_mut(&mpos) {
                            if matches!(entry, Block::MovingPiston { .. }) {
                                let prev = std::mem::replace(entry, Block::Air);
                                if let Block::MovingPiston { moved, .. } = prev {
                                    let mut moved = moved.into_block();
                                    if let Block::Observer { powered, .. } = &mut moved {
                                        if *powered {
                                            *powered = false;
                                        } else {
                                            obs_pulse = true;
                                        }
                                    }
                                    if self.record_trace {
                                        aname = moved.kind_name();
                                    }
                                    if moved.is_air() {
                                        removed_air = true;
                                    } else {
                                        materialized = true;
                                        maybe_has_be = matches!(
                                            &moved,
                                            Block::Container { .. }
                                                | Block::Hopper { .. }
                                                | Block::Dropper { .. }
                                                | Block::Dispenser { .. }
                                                | Block::Custom { .. }
                                        );
                                        if matches!(&moved, Block::Container { .. } | Block::Custom { .. }) {
                                            new_furn = furnace_kind_flags(&moved);
                                            new_brew = is_brewing_stand_block(&moved);
                                        }
                                        needs_rail_phys = matches!(
                                            &moved,
                                            Block::Rail { .. } | Block::PressurePlate { .. } | Block::Tripwire { .. }
                                        ) || matches!(&moved, Block::Custom { id, .. } if id == "beehive" || id == "bee_nest" || id == "turtle_egg");
                                        needs_be_rebuild = matches!(&moved, Block::Hopper { .. })
                                            || (self.has_hoppers && is_be_or_container_block(&moved));
                                        needs_dust = matches!(&moved, Block::Dust { .. });
                                        new_simple_rt = is_simple_random_tickable(&moved);
                                        new_special_rt = matches!(&moved, Block::Custom { id, .. } if id == "cactus" || id == "spawner");
                                        new_slippery = is_slippery_block(&moved);
                                        if self.fast_grid_valid {
                                            sync_cell = Some(FastCell::from_block(&moved, self.rules));
                                        }
                                        *entry = moved;
                                    }
                                }
                            }
                        }
                        if !removed_air && !materialized {
                            continue;
                        }
                        let owner = Some(owner_pos);
                        let old_cell = if self.fast_grid_valid {
                            self.fast_grid.get(mpos).copied().unwrap_or(FastCell::AIR)
                        } else {
                            FastCell::AIR
                        };
                        let mut arrived_cell = FastCell::AIR;
                        let (arrived_name, schedule_obs_pulse) = {
                            if removed_air {
                                self.blocks.remove(&mpos);
                                if self.fast_grid_valid {
                                    self.fast_grid.set_if_in_bounds(mpos, FastCell::AIR);
                                }
                                if !self.moving_inventories.is_empty() { self.moving_inventories.remove(&mpos); }
                                if !self.moving_furnace_state.is_empty() { self.moving_furnace_state.remove(&mpos); }
                                if !self.moving_furnace_recipe.is_empty() { self.moving_furnace_recipe.remove(&mpos); }
                                if !self.moving_brewing_state.is_empty() { self.moving_brewing_state.remove(&mpos); }
                                if !self.moving_crafter_powered.is_empty() { self.moving_crafter_powered.remove(&mpos); }
                            } else {
                                self.light_cache_dirty = true;
                                if new_slippery {
                                    self.has_slippery_blocks = true;
                                }
                                if new_special_rt {
                                    self.has_random_tickables = true;
                                    self.rt_cache_dirty = true;
                                } else if new_simple_rt {
                                    self.has_random_tickables = true;
                                    self.rt_cache_insert(mpos);
                                }
                                if needs_rail_phys {
                                    self.rail_cache_dirty = true;
                                    self.physics_cache_dirty = true;
                                }
                                if needs_be_rebuild {
                                    self.be_cache_dirty = true;
                                }
                                if let Some((bl, sm)) = new_furn {
                                    self.has_furnaces = true;
                                    let (saved_out, saved_dirty) = self
                                        .moving_furnace_recipe
                                        .remove(&mpos)
                                        .unwrap_or((None, true));
                                    if !self.be_cache_dirty {
                                        if let Some(existing) = self.cached_furnaces.iter_mut().find(|f| f.pos == mpos) {
                                            existing.cached_out = saved_out;
                                            existing.recipe_dirty = saved_dirty;
                                            existing.fast_active = false;
                                        } else {
                                            self.cached_furnaces.push(CachedFurnace::new(mpos, bl, sm, saved_dirty, saved_out));
                                        }
                                    }
                                    self.furnaces_need_wake = true;
                                    self.all_furnaces_sleeping = false;
                                }
                                if new_brew {
                                    self.has_brewing_stands = true;
                                    if !self.be_cache_dirty && !self.cached_brewing_stands.contains(&mpos) {
                                        self.cached_brewing_stands.push(mpos);
                                    }
                                    self.brewing_need_wake = true;
                                    self.all_brewing_sleeping = false;
                                }
                                if needs_dust {
                                    self.has_dust = true;
                                    self.dust_graph_dirty = true;
                                    self.dust_positions_dirty = true;
                                }
                                if self.has_hoppers {
                                    self.wake_hoppers_if_near(mpos);
                                }
                                let (coral, egg) = match self.blocks.get(&mpos) {
                                    Some(Block::Custom { id, .. }) => (is_living_coral_id(id), id == "frogspawn" || id == "sniffer_egg"),
                                    _ => (false, false),
                                };
                                if coral && !self.is_coral_hydrated(mpos) {
                                    let dly = 60 + (splitmix64(&mut self.world_rng_state) % 40);
                                    self.schedule_tick(mpos, TickKind::CoralDry, dly, 0);
                                } else if egg {
                                    self.schedule_hatch(mpos);
                                }
                                if let Some(c) = sync_cell {
                                    arrived_cell = c;
                                    if c.is_dependent() {
                                        self.has_dependents = true;
                                        self.note_dependent_bbox(mpos);
                                    }
                                    if !self.fast_grid.set_if_in_bounds(mpos, c) {
                                        self.fast_grid_valid = false;
                                        self.dust_graph_dirty = true;
                                        self.dust_positions_dirty = true;
                                    }
                                }
                                // Wave 18 P0.2 + Wave 19 Perf P0.2: Restore `(burn, cook, fast_active)` into arrived `CachedFurnace`!
                                if maybe_has_be {
                                    if !self.moving_inventories.is_empty() {
                                        if let Some(iv) = self.moving_inventories.remove(&mpos) {
                                            self.inventories.insert(mpos, iv);
                                        }
                                    }
                                    if new_furn.is_some() && !self.moving_furnace_state.is_empty() {
                                        if let Some(fs) = self.moving_furnace_state.remove(&mpos) {
                                            self.furnace_state.insert(mpos, fs);
                                            if !self.be_cache_dirty {
                                                if let Some(cf) = self.cached_furnaces.iter_mut().find(|f| f.pos == mpos) {
                                                    cf.burn = fs.0;
                                                    cf.cook = fs.1;
                                                    cf.fast_active = !cf.recipe_dirty
                                                        && cf.cached_out.is_some()
                                                        && !self.has_hoppers
                                                        && fs.0 > 1
                                                        && fs.1 + 1 < cf.cook_total;
                                                }
                                            }
                                        }
                                    }
                                    if new_brew && !self.moving_brewing_state.is_empty() {
                                        if let Some(bs) = self.moving_brewing_state.remove(&mpos) {
                                            self.brewing_state.insert(mpos, bs);
                                        }
                                    }
                                    if !self.moving_crafter_powered.is_empty() && self.moving_crafter_powered.remove(&mpos) {
                                        self.crafter_powered.insert(mpos);
                                    }
                                }
                                if self.has_sponges {
                                    self.try_dry_wet_sponge_nether(mpos, &mut changed);
                                    self.try_absorb_sponge(mpos, &mut changed);
                                }
                                if self.has_campfires {
                                    self.sync_campfire_signal_fire(mpos, &mut changed);
                                }
                            }
                            (aname, obs_pulse)
                        };
                        if self.has_dust && !needs_dust {
                            if self.fast_grid_valid {
                                self.mark_dust_dirty_exact(mpos, old_cell, arrived_cell);
                            } else {
                                self.mark_dust_dirty_if_near(mpos);
                            }
                        }
                        if schedule_obs_pulse {
                            self.schedule_tick_caused(mpos, TickKind::ObserverOn, 2, 0, owner);
                        }
                        if self.record_trace {
                            trace_sim!(self, 
                                3,
                                mpos,
                                "piston_arrive",
                                format!("{} arrived", arrived_name),
                                owner.into_iter().collect(),
                            );
                        }
                        changed.push(mpos);
                    }
                    self.has_moving_pistons = !self.moving_entries.is_empty();
                }
            } else {
                // Fallback for circuits loaded with pre-existing MovingPiston blocks in `blocks` (not via PistonExtend/Retract)
                let mut moving_positions = std::mem::take(&mut self.moving_positions_buf);
                moving_positions.clear();
                moving_positions.extend(
                    self.blocks
                        .iter()
                        .filter_map(|(&p, b)| matches!(b, Block::MovingPiston { .. }).then_some(p)),
                );
                let mut still_moving = false;
                for &mpos in &moving_positions {
                    self.note_dirty_before(mpos);
                    let mut finished_blk: Option<Block> = None;
                    if let Some(entry) = self.blocks.get_mut(&mpos) {
                        if let Block::MovingPiston { progress, .. } = entry {
                            *progress += 1;
                            if *progress < finish_threshold {
                                still_moving = true;
                            } else {
                                let prev = std::mem::replace(entry, Block::Air);
                                if let Block::MovingPiston { moved, .. } = prev {
                                    finished_blk = Some(moved.into_block());
                                }
                            }
                        }
                    }
                    if let Some(blk) = finished_blk {
                        if blk.is_air() {
                            self.remove_block_sync(mpos);
                            changed.push(mpos);
                        } else {
                            self.materialize_moved_block(mpos, blk, None, &mut changed);
                        }
                    }
                }
                moving_positions.clear();
                self.moving_positions_buf = moving_positions;
                self.has_moving_pistons = still_moving;
            }
        }

        if self.be_cache_dirty {
            self.cached_hoppers.clear();
            self.cached_furnaces.clear();
            self.cached_brewing_stands.clear();
            if self.has_hoppers || self.has_furnaces || self.has_brewing_stands {
                for (&p, b) in &self.blocks {
                    match b {
                        Block::Hopper { facing, .. } => {
                            let dst = p.offset(*facing);
                            let above = p.offset(Dir::Up);
                            let dst_blk = get_block(&self.blocks, dst);
                            let above_blk = get_block(&self.blocks, above);
                            let (dst_slots, dst_is_shulker) = Inventory::slot_spec_for_block(dst_blk)
                                .map(|(s, sh)| (s as u8, sh))
                                .unwrap_or((0, false));
                            let dst_is_chest = matches!(
                                dst_blk,
                                Block::Container { kind: ContainerKind::Chest | ContainerKind::CopperChest, .. }
                            ) || matches!(dst_blk, Block::Custom { id, .. } if id == "chest" || id == "trapped_chest" || id == "copper_chest" || id.ends_with("_copper_chest"));
                            let dst_is_composter = matches!(
                                dst_blk,
                                Block::Container { kind: ContainerKind::Composter, .. }
                            ) || matches!(dst_blk, Block::Custom { id, .. } if id == "composter");
                            let above_slots = Inventory::slot_spec_for_block(above_blk)
                                .map(|(s, _)| s as u8)
                                .unwrap_or(0);
                            let above_is_furnace = matches!(
                                above_blk,
                                Block::Container { kind: ContainerKind::Furnace, .. }
                            ) || matches!(above_blk, Block::Custom { id, .. } if matches!(id.as_str(), "furnace" | "blast_furnace" | "smoker"));
                            let above_is_brewing = matches!(above_blk, Block::Custom { id, .. } if id == "brewing_stand");
                            let above_is_bookshelf = matches!(above_blk, Block::Custom { id, .. } if id == "chiseled_bookshelf");
                            let above_is_jukebox = matches!(above_blk, Block::Custom { id, .. } if id == "jukebox");
                            let above_is_chest = matches!(
                                above_blk,
                                Block::Container { kind: ContainerKind::Chest | ContainerKind::CopperChest, .. }
                            ) || matches!(above_blk, Block::Custom { id, .. } if id == "chest" || id == "trapped_chest" || id == "copper_chest" || id.ends_with("_copper_chest"));
                            let above_is_composter = matches!(
                                above_blk,
                                Block::Container { kind: ContainerKind::Composter, .. }
                            ) || matches!(above_blk, Block::Custom { id, .. } if id == "composter");
                            self.cached_hoppers.push(CachedHopper {
                                pos: p,
                                facing: *facing,
                                dst,
                                above,
                                dst_slots,
                                dst_is_shulker,
                                dst_is_chest,
                                dst_is_composter,
                                above_slots,
                                above_is_furnace,
                                above_is_brewing,
                                above_is_bookshelf,
                                above_is_jukebox,
                                above_is_chest,
                                above_is_composter,
                                sleeping: false,
                            });
                        }
                        Block::Container { kind: ContainerKind::Furnace, .. } => self.cached_furnaces.push(CachedFurnace::new(p, false, false, true, None)),
                        Block::Custom { id, .. } if id == "furnace" => self.cached_furnaces.push(CachedFurnace::new(p, false, false, true, None)),
                        Block::Custom { id, .. } if id == "blast_furnace" => self.cached_furnaces.push(CachedFurnace::new(p, true, false, true, None)),
                        Block::Custom { id, .. } if id == "smoker" => self.cached_furnaces.push(CachedFurnace::new(p, false, true, true, None)),
                        Block::Custom { id, .. } if id == "brewing_stand" => self.cached_brewing_stands.push(p),
                        _ => {}
                    }
                }
            }
            if self.cached_hoppers.is_empty() {
                self.hopper_bbox = None;
            } else {
                let mut hmin = Pos::new(i32::MAX, i32::MAX, i32::MAX);
                let mut hmax = Pos::new(i32::MIN, i32::MIN, i32::MIN);
                for h in &self.cached_hoppers {
                    hmin.x = hmin.x.min(h.pos.x);
                    hmin.y = hmin.y.min(h.pos.y);
                    hmin.z = hmin.z.min(h.pos.z);
                    hmax.x = hmax.x.max(h.pos.x);
                    hmax.y = hmax.y.max(h.pos.y);
                    hmax.z = hmax.z.max(h.pos.z);
                }
                self.hopper_bbox = Some((hmin.add(-2, -2, -2), hmax.add(2, 2, 2)));
            }
            self.be_cache_dirty = false;
            self.all_hoppers_sleeping = false;
            self.all_furnaces_sleeping = false;
            self.all_brewing_sleeping = false;
        }

        let mut inv_changed = std::mem::take(&mut self.be_inv_changed_buf);
        inv_changed.clear();
        let any_cart_inv = (self.entity_presence_mask & EPM_CONTAINER_ENT) != 0;
        let n_hop = self.cached_hoppers.len();
        if self.hoppers_need_wake || any_cart_inv {
            for ch in &mut self.cached_hoppers {
                ch.sleeping = false;
            }
            self.hoppers_need_wake = false;
            self.all_hoppers_sleeping = false;
        }
        if !self.all_hoppers_sleeping {
        for hi_idx in 0..n_hop {
            let h = self.cached_hoppers[hi_idx];
            if h.sleeping {
                continue;
            }
            let hpos = h.pos;
            if self.track_dirty {
                if matches!(self.blocks.get(&hpos), Some(Block::Hopper { cooldown, .. }) if *cooldown > 0) {
                    self.note_dirty_before(hpos);
                }
            }
            let (facing, items, locked) = match self.blocks.get_mut(&hpos) {
                Some(Block::Hopper {
                    facing,
                    items,
                    cooldown,
                    locked,
                }) => {
                    if *cooldown > 0 {
                        *cooldown -= 1;
                        if *cooldown > 0 {
                            continue;
                        }
                    }
                    (*facing, *items, *locked)
                }
                _ => continue,
            };
            if locked {
                self.cached_hoppers[hi_idx].sleeping = true;
                continue;
            }
            if !any_cart_inv
                && h.dst_slots == 0
                && !h.dst_is_composter
                && h.above_slots == 0
                && !h.above_is_composter
            {
                self.cached_hoppers[hi_idx].sleeping = true;
                continue;
            }

            let dst = h.dst;
            let above = h.above;
            let cart_at_dst = any_cart_inv && self.entities.iter().any(|e| entity_container_intersects_block(e, dst));
            let cart_above = any_cart_inv && self.entities.iter().any(|e| entity_container_intersects_block(e, above));
            let typed_mode = h.above_is_composter
                || self.inventories.contains_key(&hpos)
                || self.inventories.contains_key(&dst)
                || self.inventories.contains_key(&above)
                || cart_at_dst
                || cart_above;

            if typed_mode {
                let mut did_action = false;

                // 1. PUSH 1 item from `hpos` into `dst` (zero-alloc slot_spec + shared WorldlyContainer rules!)
                let dst_chest_blocked = h.dst_is_chest && chest_closed_to_hoppers(&self.blocks, dst, self.rules);
                if !dst_chest_blocked && h.dst_slots > 0 && self.inventories.contains_key(&hpos) {
                    if !self.inventories.contains_key(&dst) {
                        let new_inv = if h.dst_is_shulker {
                            Inventory::shulker()
                        } else {
                            Inventory::new(h.dst_slots as usize)
                        };
                        self.inventories.insert(dst, new_inv);
                    }
                    let chosen = match (
                        self.blocks.get(&dst),
                        self.inventories.get(&dst),
                        self.inventories.get(&hpos),
                    ) {
                        (Some(db), Some(di), Some(hi)) => hi
                            .slots
                            .iter()
                            .flatten()
                            .find(|st| st.count > 0 && can_insert_worldly(db, di, facing, st))
                            .cloned(),
                        _ => None,
                    };
                    if let Some(pick) = chosen {
                        let dst_was_empty = self
                            .inventories
                            .get(&dst)
                            .map(|di| di.total_items() == 0)
                            .unwrap_or(true);
                        self.note_dirty_before(hpos);
                        self.note_dirty_before(dst);
                        if let Some(hi) = self.inventories.get_mut(&hpos) {
                            hi.extract_one_where(|s| s.item == pick.item && s.max_stack == pick.max_stack);
                        }
                        let mut dst_bs_changed = false;
                        if let (Some(db), Some(di)) = (self.blocks.get_mut(&dst), self.inventories.get_mut(&dst)) {
                            let (_, bs_ch) = insert_one_worldly(db, di, facing, pick.clone());
                            dst_bs_changed = bs_ch;
                            if dst_was_empty {
                                if let Block::Hopper { cooldown: dst_cd, .. } = db {
                                    if *dst_cd <= 8 {
                                        *dst_cd = if self.rules.version.is_bedrock() || dst > hpos { 8 } else { 7 };
                                    }
                                }
                            }
                        }
                        if let (Some(sb), Some(hi)) = (self.blocks.get_mut(&hpos), self.inventories.get(&hpos)) {
                            sync_block_from_inventory(sb, hi);
                        }
                        if dst_bs_changed {
                            if matches!(self.blocks.get(&dst), Some(Block::Custom { id, .. }) if id == "jukebox") {
                                self.start_jukebox_if_needed(dst, &pick.item);
                            }
                            self.sync_fast_cell_at(dst);
                            changed.push(dst);
                        }
                        if self.record_events {
                            self.events.push(SimEvent::HopperTransfer {
                                gt: self.gt,
                                from: hpos,
                                to: dst,
                            });
                        }
                        trace_sim!(self, 
                            3,
                            dst,
                            "hopper_push",
                            format!("1x {} from {}", pick.item, hpos),
                            vec![hpos],
                        );
                        inv_changed.push(hpos);
                        inv_changed.push(dst);
                        if h.dst_is_chest {
                            if let Some(partner) = double_chest_partner(&self.blocks, dst) {
                                inv_changed.push(partner);
                            }
                        }
                        did_action = true;
                    }
                }
                // 1a. Double Chest spillover push OR Composter hopper push!
                if !did_action && self.inventories.contains_key(&hpos) {
                    if let Some(partner) = if h.dst_is_chest && !dst_chest_blocked {
                        double_chest_partner(&self.blocks, dst)
                    } else {
                        None
                    } {
                        if !self.inventories.contains_key(&partner) {
                            if let Some((pslots, pshulk)) = self.blocks.get(&partner).and_then(Inventory::slot_spec_for_block) {
                                self.inventories.insert(partner, if pshulk { Inventory::shulker() } else { Inventory::new(pslots) });
                            }
                        }
                        let chosen = self.inventories.get(&hpos).and_then(|hi| {
                            let pi = self.inventories.get(&partner)?;
                            hi.slots
                                .iter()
                                .flatten()
                                .find(|st| st.count > 0 && pi.can_insert_one(&st.item, st.max_stack))
                                .cloned()
                        });
                        if let Some(pick) = chosen {
                            if let Some(hi) = self.inventories.get_mut(&hpos) {
                                hi.extract_one_where(|s| s.item == pick.item && s.max_stack == pick.max_stack);
                            }
                            if let Some(pi) = self.inventories.get_mut(&partner) {
                                pi.insert_one_stack(pick.clone());
                            }
                            self.note_dirty_before(hpos);
                            self.note_dirty_before(partner);
                            if let (Some(sb), Some(hi)) = (self.blocks.get_mut(&hpos), self.inventories.get(&hpos)) {
                                sync_block_from_inventory(sb, hi);
                            }
                            if let (Some(pb), Some(pi)) = (self.blocks.get_mut(&partner), self.inventories.get(&partner)) {
                                sync_block_from_inventory(pb, pi);
                            }
                            inv_changed.push(hpos);
                            inv_changed.push(dst);
                            inv_changed.push(partner);
                            did_action = true;
                        }
                    } else if facing == Dir::Down && h.dst_is_composter {
                        let comp_level: Option<u8> = match get_block(&self.blocks, dst) {
                            Block::Container { kind: ContainerKind::Composter, signal, .. } if *signal < 7 => Some(*signal),
                            Block::Custom { id, props, .. } if id == "composter" => {
                                let lv = props.get("level").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
                                if lv < 7 { Some(lv) } else { None }
                            }
                            _ => None,
                        };
                        if let Some(cur_lv) = comp_level {
                            let chosen = self.inventories.get(&hpos).and_then(|hi| {
                                hi.slots
                                    .iter()
                                    .flatten()
                                    .find(|st| st.count > 0 && composter_fill_percent(&st.item).is_some())
                                    .cloned()
                            });
                            if let Some(pick) = chosen {
                                let pct = composter_fill_percent(&pick.item).unwrap_or(50) as u64;
                                if let Some(hi) = self.inventories.get_mut(&hpos) {
                                    hi.extract_one_where(|s| s.item == pick.item);
                                }
                                self.note_dirty_before(hpos);
                                if let (Some(sb), Some(hi)) = (self.blocks.get_mut(&hpos), self.inventories.get(&hpos)) {
                                    sync_block_from_inventory(sb, hi);
                                }
                                let roll = splitmix64(&mut self.world_rng_state) % 100;
                                // Exact vanilla `ComposterBlock.addItem`: empty (level == 0) composter ALWAYS succeeds (100%)!
                                if cur_lv == 0 || roll < pct {
                                    let mut reached_7 = false;
                                    self.note_dirty_before(dst);
                                    match self.blocks.get_mut(&dst) {
                                        Some(Block::Container { kind: ContainerKind::Composter, signal, .. }) => {
                                            *signal = (*signal + 1).min(7);
                                            if *signal == 7 {
                                                reached_7 = true;
                                            }
                                        }
                                        Some(Block::Custom { id, props, .. }) if id == "composter" => {
                                            let next = (cur_lv + 1).min(7);
                                            props.insert("level".into(), next.to_string());
                                            if next == 7 {
                                                reached_7 = true;
                                            }
                                        }
                                        _ => {}
                                    }
                                    self.sync_fast_cell_at(dst);
                                    if reached_7 {
                                        self.schedule_tick(dst, TickKind::ComposterReady, 20, 0);
                                    }
                                    changed.push(dst);
                                }
                                inv_changed.push(hpos);
                                inv_changed.push(dst);
                                did_action = true;
                            }
                        }
                    }
                }
                // 1b. PUSH 1 item from `hpos` into ANY Chest/Hopper Minecart OR Chest Boat intersecting `dst` (handles stacked carts!)
                if !did_action && cart_at_dst && self.inventories.contains_key(&hpos) {
                    let mut target_pick: Option<(usize, ItemStack)> = None;
                    for (ci, ent) in self.entities.iter().enumerate() {
                        if !entity_container_intersects_block(ent, dst) {
                            continue;
                        }
                        if let Some(pick) = entity_inventory_ref(ent).and_then(|minv| {
                            self.inventories.get(&hpos).and_then(|hi| {
                                hi.slots
                                    .iter()
                                    .flatten()
                                    .find(|st| st.count > 0 && minv.can_insert_one(&st.item, st.max_stack))
                                    .cloned()
                            })
                        }) {
                            target_pick = Some((ci, pick));
                            break;
                        }
                    }
                    if let Some((ci, pick)) = target_pick {
                        if let Some(hi) = self.inventories.get_mut(&hpos) {
                            hi.extract_one_where(|s| s.item == pick.item && s.max_stack == pick.max_stack);
                        }
                        if let Some(minv) = entity_inventory_mut(&mut self.entities[ci]) {
                            minv.insert_one_stack(pick.clone());
                        }
                        self.note_dirty_before(hpos);
                        if let (Some(sb), Some(hi)) = (self.blocks.get_mut(&hpos), self.inventories.get(&hpos)) {
                            sync_block_from_inventory(sb, hi);
                        }
                        trace_sim!(self, 
                            3,
                            dst,
                            "hopper_push_cart",
                            format!("1x {} -> entity_container", pick.item),
                            vec![hpos],
                        );
                        inv_changed.push(hpos);
                        inv_changed.push(dst);
                        did_action = true;
                    }
                }

                // 2. PULL 1 item from container directly ABOVE `hpos` (ZERO Block::Custom clone!)
                let mut pulled = false;
                let above_chest_blocked = h.above_is_chest && chest_closed_to_hoppers(&self.blocks, above, self.rules);
                let above_jukebox_playing = h.above_is_jukebox
                    && self.jukebox_state.get(&above).copied().unwrap_or(0) > 0;
                if !above_chest_blocked && !above_jukebox_playing && h.above_slots > 0 && self.inventories.contains_key(&above) {
                    if !self.inventories.contains_key(&hpos) {
                        self.inventories.insert(hpos, Inventory::new(5));
                    }
                    let chosen = self.inventories.get(&above).and_then(|ai| {
                        let hi = self.inventories.get(&hpos)?;
                        if h.above_is_furnace {
                            for &(si, only_bucket) in &[(2usize, false), (1usize, true)] {
                                if let Some(Some(st)) = ai.slots.get(si) {
                                    if st.count > 0
                                        && (!only_bucket || matches!(st.item.as_str(), "bucket" | "water_bucket"))
                                        && hi.can_insert_one(&st.item, st.max_stack)
                                    {
                                        return Some((Some(si), st.clone()));
                                    }
                                }
                            }
                            None
                        } else if h.above_is_brewing {
                            // Brewing Stand bottom extraction: bottle slots 0..3 OR spent `glass_bottle` from slot 3 (dragon_breath)!
                            for si in 0..ai.slots.len().min(3) {
                                if let Some(st) = ai.slots[si].as_ref() {
                                    if st.count > 0 && hi.can_insert_one(&st.item, st.max_stack) {
                                        return Some((Some(si), st.clone()));
                                    }
                                }
                            }
                            if let Some(Some(st)) = ai.slots.get(3) {
                                if st.item == "glass_bottle" && st.count > 0 && hi.can_insert_one(&st.item, st.max_stack) {
                                    return Some((Some(3), st.clone()));
                                }
                            }
                            None
                        } else if h.above_is_bookshelf {
                            for si in 0..ai.slots.len().min(6) {
                                if let Some(st) = ai.slots[si].as_ref() {
                                    if st.count > 0 && hi.can_insert_one(&st.item, st.max_stack) {
                                        return Some((Some(si), st.clone()));
                                    }
                                }
                            }
                            None
                        } else {
                            ai.slots
                                .iter()
                                .flatten()
                                .find(|st| st.count > 0 && hi.can_insert_one(&st.item, st.max_stack))
                                .cloned()
                                .map(|st| (None, st))
                        }
                    });
                    if let Some((slot_opt, pick)) = chosen {
                        if let Some(ai) = self.inventories.get_mut(&above) {
                            if let Some(si) = slot_opt {
                                if let Some(Some(st)) = ai.slots.get_mut(si) {
                                    st.count = st.count.saturating_sub(1);
                                    if st.count == 0 {
                                        ai.slots[si] = None;
                                    }
                                }
                            } else {
                                ai.extract_one_where(|s| s.item == pick.item && s.max_stack == pick.max_stack);
                            }
                        }
                        if let Some(hi) = self.inventories.get_mut(&hpos) {
                            hi.insert_one_stack(pick.clone());
                        }
                        self.note_dirty_before(above);
                        self.note_dirty_before(hpos);
                        if let (Some(ab), Some(ai)) = (self.blocks.get_mut(&above), self.inventories.get(&above)) {
                            sync_block_from_inventory(ab, ai);
                            if h.above_is_bookshelf {
                                if let Block::Custom { id, props, .. } = ab {
                                    if id == "chiseled_bookshelf" {
                                        for (si, sl) in ai.slots.iter().enumerate().take(6) {
                                            let occ = sl.as_ref().map(|s| s.count > 0).unwrap_or(false);
                                            props.insert(format!("slot_{}_occupied", si), if occ { "true" } else { "false" }.into());
                                        }
                                        if let Some(si) = slot_opt {
                                            props.insert("last_interacted_slot".into(), (si + 1).to_string());
                                        }
                                        changed.push(above);
                                    }
                                }
                            } else if h.above_is_jukebox || h.above_is_brewing {
                                changed.push(above);
                            }
                        }
                        if let (Some(hb), Some(hi)) = (self.blocks.get_mut(&hpos), self.inventories.get(&hpos)) {
                            sync_block_from_inventory(hb, hi);
                        }
                        if self.record_events {
                            self.events.push(SimEvent::HopperTransfer {
                                gt: self.gt,
                                from: above,
                                to: hpos,
                            });
                        }
                        trace_sim!(self, 
                            3,
                            hpos,
                            "hopper_pull",
                            format!("1x {} from {}", pick.item, above),
                            vec![above],
                        );
                        inv_changed.push(above);
                        if h.above_is_chest {
                            if let Some(partner) = double_chest_partner(&self.blocks, above) {
                                inv_changed.push(partner);
                            }
                        }
                        inv_changed.push(hpos);
                        did_action = true;
                        pulled = true;
                    }
                }
                // 2a. Composter bone_meal extraction (level == 8 -> 1x bone_meal, reset level to 0) OR Double Chest spillover pull!
                if !pulled {
                    let composter_ready = h.above_is_composter
                        && (matches!(
                            get_block(&self.blocks, above),
                            Block::Container { kind: ContainerKind::Composter, signal: 8, .. }
                        ) || matches!(
                            get_block(&self.blocks, above),
                            Block::Custom { id, props, .. } if id == "composter" && props.get("level").map(String::as_str) == Some("8")
                        ));
                    if composter_ready {
                        if !self.inventories.contains_key(&hpos) {
                            self.inventories.insert(hpos, Inventory::new(5));
                        }
                        if self.inventories.get_mut(&hpos).map(|hi| hi.insert_one("bone_meal", 64)).unwrap_or(false) {
                            self.note_dirty_before(above);
                            self.note_dirty_before(hpos);
                            match self.blocks.get_mut(&above) {
                                Some(Block::Container { kind: ContainerKind::Composter, signal, .. }) => *signal = 0,
                                Some(Block::Custom { id, props, .. }) if id == "composter" => {
                                    props.insert("level".into(), "0".into());
                                }
                                _ => {}
                            }
                            self.sync_fast_cell_at(above);
                            if let (Some(hb), Some(hi)) = (self.blocks.get_mut(&hpos), self.inventories.get(&hpos)) {
                                sync_block_from_inventory(hb, hi);
                            }
                            changed.push(above);
                            inv_changed.push(above);
                            inv_changed.push(hpos);
                            did_action = true;
                            pulled = true;
                        }
                    } else if let Some(partner) = if h.above_is_chest && !above_chest_blocked {
                        double_chest_partner(&self.blocks, above)
                    } else {
                        None
                    } {
                        if self.inventories.contains_key(&partner) {
                            if !self.inventories.contains_key(&hpos) {
                                self.inventories.insert(hpos, Inventory::new(5));
                            }
                            let chosen = self.inventories.get(&partner).and_then(|pi| {
                                let hi = self.inventories.get(&hpos)?;
                                pi.slots
                                    .iter()
                                    .flatten()
                                    .find(|st| st.count > 0 && hi.can_insert_one(&st.item, st.max_stack))
                                    .cloned()
                            });
                            if let Some(pick) = chosen {
                                if let Some(pi) = self.inventories.get_mut(&partner) {
                                    pi.extract_one_where(|s| s.item == pick.item && s.max_stack == pick.max_stack);
                                }
                                if let Some(hi) = self.inventories.get_mut(&hpos) {
                                    hi.insert_one_stack(pick.clone());
                                }
                                self.note_dirty_before(partner);
                                self.note_dirty_before(hpos);
                                if let (Some(pb), Some(pi)) = (self.blocks.get_mut(&partner), self.inventories.get(&partner)) {
                                    sync_block_from_inventory(pb, pi);
                                }
                                if let (Some(hb), Some(hi)) = (self.blocks.get_mut(&hpos), self.inventories.get(&hpos)) {
                                    sync_block_from_inventory(hb, hi);
                                }
                                inv_changed.push(above);
                                inv_changed.push(partner);
                                inv_changed.push(hpos);
                                did_action = true;
                                pulled = true;
                            }
                        }
                    }
                }
                // 2b. PULL 1 item from ANY Chest/Hopper Minecart OR Chest Boat intersecting `above` (handles stacked carts & respects Mojang block-container-above priority!)
                if !pulled && cart_above && h.above_slots == 0 && !h.above_is_composter {
                    if !self.inventories.contains_key(&hpos) {
                        self.inventories.insert(hpos, Inventory::new(5));
                    }
                    let mut source_pick: Option<(usize, ItemStack)> = None;
                    for (ci, ent) in self.entities.iter().enumerate() {
                        if !entity_container_intersects_block(ent, above) {
                            continue;
                        }
                        if let Some(pick) = entity_inventory_ref(ent).and_then(|minv| {
                            let hi = self.inventories.get(&hpos)?;
                            minv.slots
                                .iter()
                                .flatten()
                                .find(|st| st.count > 0 && hi.can_insert_one(&st.item, st.max_stack))
                                .cloned()
                        }) {
                            source_pick = Some((ci, pick));
                            break;
                        }
                    }
                    if let Some((ci, pick)) = source_pick {
                        if let Some(minv) = entity_inventory_mut(&mut self.entities[ci]) {
                            minv.extract_one_where(|s| s.item == pick.item && s.max_stack == pick.max_stack);
                        }
                        if let Some(hi) = self.inventories.get_mut(&hpos) {
                            hi.insert_one_stack(pick.clone());
                        }
                        self.note_dirty_before(hpos);
                        if let (Some(hb), Some(hi)) = (self.blocks.get_mut(&hpos), self.inventories.get(&hpos)) {
                            sync_block_from_inventory(hb, hi);
                        }
                        if self.record_events {
                            self.events.push(SimEvent::HopperTransfer {
                                gt: self.gt,
                                from: above,
                                to: hpos,
                            });
                        }
                        trace_sim!(self, 
                            3,
                            hpos,
                            "hopper_pull_cart",
                            format!("1x {} from entity_container", pick.item),
                            vec![above],
                        );
                        inv_changed.push(above);
                        inv_changed.push(hpos);
                        did_action = true;
                    }
                }

                if did_action {
                    if self.has_furnaces {
                        self.furnaces_need_wake = true;
                        self.furnaces_recipes_dirty = true;
                        self.all_furnaces_sleeping = false;
                    }
                    if self.has_brewing_stands {
                        self.brewing_need_wake = true;
                        self.all_brewing_sleeping = false;
                    }
                    // Exact vanilla `HopperBlockEntity.tryMoveItems`: a hopper that pushed in Phase 3 without
                    // pulling from a container above may STILL suck 1 world item entity on this SAME tick!
                    if !pulled && h.above_slots == 0 && !h.above_is_composter && !cart_above {
                        self.hoppers_eligible_suck_buf.push(hpos);
                    }
                    self.note_dirty_before(hpos);
                    if let Some(Block::Hopper { cooldown: src_cd, .. }) = self.blocks.get_mut(&hpos) {
                        *src_cd = 8;
                    }
                    // Wake neighbor hoppers immediately (including downstream hoppers later in this tick!)
                    for oh in &mut self.cached_hoppers {
                        if oh.sleeping
                            && (h.dst_is_chest
                                || h.above_is_chest
                                || oh.pos == dst
                                || oh.pos == above
                                || oh.dst == hpos
                                || oh.above == hpos
                                || oh.dst == dst
                                || oh.above == above)
                        {
                            oh.sleeping = false;
                        }
                    }
                } else if !any_cart_inv {
                    self.cached_hoppers[hi_idx].sleeping = true;
                }
                continue;
            }

            if items == 0 {
                if !any_cart_inv {
                    self.cached_hoppers[hi_idx].sleeping = true;
                }
                continue;
            }
            let mut transferred = false;
            let dst_untyped_blocked = self.has_chests && chest_closed_to_hoppers(&self.blocks, dst, self.rules);
            if !dst_untyped_blocked {
                self.note_dirty_before(dst);
                match self.blocks.get_mut(&dst) {
                    Some(Block::Hopper {
                        items: dst_i,
                        cooldown: dst_cd,
                        ..
                    }) if *dst_i < 320 => {
                        let dst_was_empty = *dst_i == 0;
                        *dst_i += 1;
                        if dst_was_empty && *dst_cd <= 8 {
                            *dst_cd = if self.rules.version.is_bedrock() || dst > hpos { 8 } else { 7 };
                        }
                        transferred = true;
                    }
                    Some(Block::Dropper { items: dst_i, .. }) | Some(Block::Dispenser { items: dst_i, .. })
                        if *dst_i < 576 =>
                    {
                        *dst_i += 1;
                        transferred = true;
                    }
                    Some(Block::Container {
                        kind: ContainerKind::Barrel | ContainerKind::Chest | ContainerKind::CopperChest | ContainerKind::ShulkerBox,
                        items: dst_i,
                        signal,
                    }) if *dst_i < 1728 => {
                        *dst_i += 1;
                        *signal = container_items_to_signal(*dst_i, 27);
                        transferred = true;
                    }
                    _ => {}
                }
            }
            if transferred {
                if h.above_slots == 0 && !h.above_is_composter && !cart_above {
                    self.hoppers_eligible_suck_buf.push(hpos);
                }
                self.note_dirty_before(hpos);
                if let Some(Block::Hopper {
                    items: src_i,
                    cooldown: src_cd,
                    ..
                }) = self.blocks.get_mut(&hpos)
                {
                    *src_i -= 1;
                    *src_cd = 8;
                }
                if self.record_events {
                    self.events.push(SimEvent::HopperTransfer {
                        gt: self.gt,
                        from: hpos,
                        to: dst,
                    });
                }
                trace_sim!(self, 3, dst, "hopper_push", format!("1 item from {}", hpos), vec![hpos]);
                inv_changed.push(hpos);
                inv_changed.push(dst);
                for oh in &mut self.cached_hoppers {
                    if oh.sleeping
                        && (h.dst_is_chest
                            || oh.pos == dst
                            || oh.dst == hpos
                            || oh.above == hpos
                            || oh.dst == dst)
                    {
                        oh.sleeping = false;
                    }
                }
            } else if !any_cart_inv {
                self.cached_hoppers[hi_idx].sleeping = true;
            }
        }
        if !self.hoppers_need_wake && !any_cart_inv && self.cached_hoppers.iter().all(|h| h.sleeping) {
            self.all_hoppers_sleeping = true;
        }
        }

        // Phase 3c: Furnace (200 GT), Blast Furnace (100 GT ores), Smoker (100 GT food) smelting ticks!
        // Single-probe `furnace_state.get_mut` + dirty-gated recipe cache + sleep gating when all furnaces are idle!
        if self.has_furnaces
            && !self.cached_furnaces.is_empty()
            && (!self.all_furnaces_sleeping || self.furnaces_need_wake)
        {
            let global_recipes_dirty = self.furnaces_recipes_dirty;
            self.furnaces_need_wake = false;
            self.furnaces_recipes_dirty = false;
            let mut any_furnace_active = false;
            let n_furn = self.cached_furnaces.len();
            for fi in 0..n_furn {
                let cf = self.cached_furnaces[fi];
                let (fpos, is_blast, is_smoker) = (cf.pos, cf.is_blast, cf.is_smoker);
                // Wave 18 P0.4: Mid-smelt hot-tick fast-path skips `self.inventories.get_mut` BTreeMap lookup for 199/200 GTs!
                if cf.fast_active
                    && !global_recipes_dirty
                    && !cf.recipe_dirty
                    && !self.has_hoppers
                    && cf.burn > 1
                    && cf.cook + 1 < cf.cook_total
                {
                    let nb = cf.burn - 1;
                    let nc = cf.cook + 1;
                    self.cached_furnaces[fi].burn = nb;
                    self.cached_furnaces[fi].cook = nc;
                    if let Some(st) = self.furnace_state.get_mut(&fpos) {
                        *st = (nb, nc);
                    }
                    any_furnace_active = true;
                    continue;
                }
                let Some(inv) = self.inventories.get_mut(&fpos) else {
                    self.cached_furnaces[fi].fast_active = false;
                    continue;
                };
                if inv.slots.len() < 3 {
                    self.cached_furnaces[fi].fast_active = false;
                    continue;
                }
                let mut f_entry = self.furnace_state.get_mut(&fpos);
                let (mut burn, mut cook) = match f_entry.as_deref() {
                    Some(&(b, c)) => (b, c),
                    None => (0, 0),
                };
                let has_input = inv.slots[0].as_ref().map(|s| s.count > 0).unwrap_or(false);
                if burn == 0 && cook == 0 && !has_input {
                    continue;
                }
                let cook_time = if is_blast || is_smoker { 100u16 } else { 200u16 };
                let was_lit = burn > 0;
                let out_recipe = if !has_input {
                    if cf.cached_out.is_some() {
                        self.cached_furnaces[fi].cached_out = None;
                        self.cached_furnaces[fi].recipe_dirty = false;
                    }
                    None
                } else if cf.recipe_dirty || global_recipes_dirty {
                    let r = inv.slots[0]
                        .as_ref()
                        .and_then(|s| smelt_recipe(&s.item, is_blast, is_smoker));
                    self.cached_furnaces[fi].cached_out = r;
                    self.cached_furnaces[fi].recipe_dirty = false;
                    r
                } else {
                    cf.cached_out
                };
                let can_output = match (out_recipe, &inv.slots[2]) {
                    (Some(out_name), None) => Some(out_name),
                    (Some(out_name), Some(st)) if st.item == out_name && st.count < st.max_stack => Some(out_name),
                    _ => None,
                };
                let mut inv_mutated = false;
                if burn == 0 && can_output.is_some() {
                    if let Some(fuel_st) = inv.slots[1].as_mut() {
                        let bt = fuel_burn_ticks_in(&fuel_st.item, self.rules);
                        if bt > 0 && fuel_st.count > 0 {
                            let is_lava_bucket = fuel_st.item == "lava_bucket";
                            burn = if is_blast || is_smoker { bt / 2 } else { bt };
                            fuel_st.count -= 1;
                            if fuel_st.count == 0 {
                                inv.slots[1] = if is_lava_bucket {
                                    Some(ItemStack::new("bucket", 1))
                                } else {
                                    None
                                };
                            }
                            inv_changed.push(fpos);
                            inv_mutated = true;
                        }
                    }
                }
                if burn > 0 {
                    burn -= 1;
                    if let Some(out_name) = can_output {
                        cook += 1;
                        if cook >= cook_time {
                            cook = 0;
                            let smelted_wet_sponge = inv.slots[0]
                                .as_ref()
                                .map(|ist| ist.item == "wet_sponge")
                                .unwrap_or(false);
                            if let Some(ist) = inv.slots[0].as_mut() {
                                ist.count -= 1;
                                if ist.count == 0 {
                                    inv.slots[0] = None;
                                    self.cached_furnaces[fi].recipe_dirty = true;
                                }
                            }
                            // Exact vanilla: smelting `wet_sponge` with a SINGLE empty `bucket` (`count == 1`) in fuel slot 1 turns it into `water_bucket`!
                            if smelted_wet_sponge {
                                if let Some(Some(fst)) = inv.slots.get_mut(1) {
                                    if fst.item == "bucket" && fst.count == 1 {
                                        inv.slots[1] = Some(ItemStack::new("water_bucket", 1));
                                    }
                                }
                            }
                            match &mut inv.slots[2] {
                                Some(ost) => ost.count += 1,
                                slot @ None => *slot = Some(ItemStack::new(out_name, 1)),
                            }
                            inv_changed.push(fpos);
                            inv_mutated = true;
                        }
                    } else {
                        cook = 0;
                    }
                } else if can_output.is_some() {
                    // Exact vanilla Mojang `AbstractFurnaceBlockEntity.serverTick`: unlit furnace cools down by 2 GT/tick!
                    cook = cook.saturating_sub(2);
                } else {
                    cook = 0;
                }
                let now_lit = burn > 0;
                if burn > 0 || cook > 0 || inv_mutated {
                    any_furnace_active = true;
                }
                if let Some(st) = f_entry.as_deref_mut() {
                    *st = (burn, cook);
                } else if burn != 0 || cook != 0 || was_lit {
                    self.furnace_state.insert(fpos, (burn, cook));
                }
                self.cached_furnaces[fi].burn = burn;
                self.cached_furnaces[fi].cook = cook;
                self.cached_furnaces[fi].cook_total = cook_time;
                self.cached_furnaces[fi].fast_active =
                    burn > 1 && cook + 1 < cook_time && can_output.is_some() && !self.has_hoppers;
                if inv_mutated || now_lit != was_lit {
                    if inv_mutated {
                        self.hoppers_need_wake = true;
                        self.all_hoppers_sleeping = false;
                    }
                    if self.track_dirty {
                        self.dirty_orig
                            .entry(fpos)
                            .or_insert_with(|| self.blocks.get(&fpos).cloned());
                    }
                    if let Some(fb) = self.blocks.get_mut(&fpos) {
                        sync_block_from_inventory(fb, inv);
                        if now_lit != was_lit {
                            if let Block::Custom { props, .. } = fb {
                                props.insert("lit".into(), if now_lit { "true" } else { "false" }.into());
                            }
                            self.light_cache_dirty = true;
                            changed.push(fpos);
                        }
                    }
                    if now_lit != was_lit {
                        self.sync_fast_cell_at(fpos);
                    }
                }
            }
            if !any_furnace_active && !self.furnaces_need_wake {
                self.all_furnaces_sleeping = true;
            }
        }

        // Phase 3d: Full Vanilla Brewing Stand 400-GT Brewing Loop (Blaze Powder 20 charges, multi-stage recipes,
        // `dragon_breath` -> `glass_bottle` in slot 3, `has_bottle_0..2` Observer updates & comparator signal)!
        if self.has_brewing_stands
            && !self.cached_brewing_stands.is_empty()
            && (!self.all_brewing_sleeping || self.brewing_need_wake)
        {
            self.brewing_need_wake = false;
            let mut any_brew_active = false;
            let n_brew = self.cached_brewing_stands.len();
            for bi in 0..n_brew {
                let bpos = self.cached_brewing_stands[bi];
                let Some(inv) = self.inventories.get_mut(&bpos) else {
                    continue;
                };
                if inv.slots.len() < 5 {
                    continue;
                }
                let b_entry = self.brewing_state.get_mut(&bpos);
                let (mut fuel, mut brew_left, had_entry) = match b_entry {
                    Some(st) => (st.0, st.1, true),
                    None => (0, 0, false),
                };
                let mut inv_mutated = false;
                // Consume 1 blaze_powder from slot 4 when fuel charges == 0 -> +20 charges!
                if fuel == 0 {
                    if let Some(Some(fst)) = inv.slots.get_mut(4) {
                        if fst.item == "blaze_powder" && fst.count > 0 {
                            fst.count -= 1;
                            if fst.count == 0 {
                                inv.slots[4] = None;
                            }
                            fuel = 20;
                            inv_mutated = true;
                            inv_changed.push(bpos);
                        }
                    }
                }
                let ing_opt: Option<String> = inv.slots[3]
                    .as_ref()
                    .filter(|s| s.count > 0)
                    .map(|s| s.item.clone());
                let has_trial = self.rules.has_trial_spawner;
                let can_brew = fuel > 0
                    && ing_opt.as_deref().map_or(false, |ing| {
                        (0..3).any(|si| {
                            inv.slots[si]
                                .as_ref()
                                .filter(|b| b.count > 0)
                                .and_then(|b| brew_recipe_v(&b.item, ing, has_trial))
                                .is_some()
                        })
                    });
                let mut finished_brew = false;
                let mut drop_dragon_bottle = false;
                if can_brew {
                    if brew_left == 0 {
                        brew_left = 400;
                    }
                    brew_left -= 1;
                    if brew_left == 0 {
                        let ing = ing_opt.as_deref().unwrap();
                        for si in 0..3 {
                            if let Some(bst) = inv.slots[si].as_mut() {
                                if bst.count > 0 {
                                    if let Some(out_potion) = brew_recipe_v(&bst.item, ing, has_trial) {
                                        bst.item = out_potion.into();
                                        bst.max_stack = 1;
                                    }
                                }
                            }
                        }
                        if let Some(ist) = inv.slots[3].as_mut() {
                            ist.count = ist.count.saturating_sub(1);
                            if ist.count == 0 {
                                inv.slots[3] = if ing == "dragon_breath" {
                                    Some(ItemStack::new("glass_bottle", 1))
                                } else {
                                    None
                                };
                            } else if ing == "dragon_breath" {
                                drop_dragon_bottle = true;
                            }
                        }
                        fuel = fuel.saturating_sub(1);
                        inv_mutated = true;
                        finished_brew = true;
                        inv_changed.push(bpos);
                    }
                    any_brew_active = true;
                } else if brew_left > 0 {
                    brew_left = 0;
                }
                if drop_dragon_bottle {
                    let bid = self.next_entity_id;
                    self.next_entity_id += 1;
                    self.entities.push(Entity {
                        id: bid,
                        pos: [bpos.x as f64 + 0.5, bpos.y as f64 + 0.65, bpos.z as f64 + 0.5],
                        vel: [0.0, 0.1, 0.0],
                        kind: EntityKind::Item {
                            name: "glass_bottle".into(),
                            count: 1,
                        },
                        age: 0,
                        on_ground: false,
                        alive: true,
                    });
                    self.entity_presence_mask |= EPM_ITEM;
                }
                if had_entry {
                    if let Some(st) = self.brewing_state.get_mut(&bpos) {
                        *st = (fuel, brew_left);
                    }
                } else if fuel > 0 || brew_left > 0 {
                    self.brewing_state.insert(bpos, (fuel, brew_left));
                }
                if inv_mutated {
                    self.hoppers_need_wake = true;
                    self.all_hoppers_sleeping = false;
                    if self.track_dirty {
                        self.dirty_orig
                            .entry(bpos)
                            .or_insert_with(|| self.blocks.get(&bpos).cloned());
                    }
                    let mut bs_ch = false;
                    if let Some(bb) = self.blocks.get_mut(&bpos) {
                        sync_block_from_inventory(bb, inv);
                        bs_ch = sync_brewing_stand_bottle_props(bb, inv);
                    }
                    if bs_ch {
                        self.sync_fast_cell_at(bpos);
                        changed.push(bpos);
                    }
                    if finished_brew {
                        trace_sim!(self, 3, bpos, "brewing_stand", "brewed 400 GT batch", vec![]);
                    }
                }
            }
            if !any_brew_active && !self.brewing_need_wake {
                self.all_brewing_sleeping = true;
            }
        }

        // Phase 3e (Wave 16 Gap 2): Campfire 4-slot 600-GT cooking & unlit -2/GT cooldown!
        if !self.campfire_state.is_empty() {
            let mut finished_pops: Vec<(Pos, &'static str)> = Vec::new();
            let mut empty_keys: Vec<Pos> = Vec::new();
            let keys: Vec<Pos> = self.campfire_state.keys().copied().collect();
            for cpos in keys {
                let (exists, is_lit) = match self.blocks.get(&cpos) {
                    Some(Block::Custom { id, props, .. })
                        if matches!(id.as_str(), "campfire" | "soul_campfire") =>
                    {
                        (true, props.get("lit").map(String::as_str) != Some("false"))
                    }
                    _ => (false, false),
                };
                if !exists {
                    empty_keys.push(cpos);
                    continue;
                }
                if let Some(slots) = self.campfire_state.get_mut(&cpos) {
                    let mut any_occ = false;
                    for slot in slots.iter_mut() {
                        if let Some((ref raw_item, ref mut cook_gt)) = slot {
                            if is_lit {
                                *cook_gt += 1;
                                if *cook_gt >= 600 {
                                    if let Some(out_item) = campfire_cook_recipe(raw_item) {
                                        finished_pops.push((cpos, out_item));
                                    }
                                    *slot = None;
                                } else {
                                    any_occ = true;
                                }
                            } else {
                                *cook_gt = cook_gt.saturating_sub(2);
                                any_occ = true;
                            }
                        }
                    }
                    if !any_occ {
                        empty_keys.push(cpos);
                    }
                }
            }
            for ek in empty_keys {
                self.campfire_state.remove(&ek);
            }
            for (cpos, out_item) in finished_pops {
                let eid = self.next_entity_id;
                self.next_entity_id += 1;
                self.entities.push(Entity {
                    id: eid,
                    pos: [cpos.x as f64 + 0.5, cpos.y as f64 + 0.55, cpos.z as f64 + 0.5],
                    vel: [0.0, 0.16, 0.0],
                    kind: EntityKind::Item {
                        name: out_item.into(),
                        count: 1,
                    },
                    age: 0,
                    on_ground: false,
                    alive: true,
                });
                self.entity_presence_mask |= EPM_ITEM;
                trace_sim!(self, 3, cpos, "campfire_cook", format!("popped 1x {}", out_item), vec![]);
            }
        }

        // Phase 3f (Wave 17 Gap #7): Jukebox real song-duration countdown (`ticks_left -> 0`: playing=false, power 15->0, unlock Hopper!)
        if !self.jukebox_state.is_empty() {
            let mut finished_jukes: Vec<Pos> = Vec::new();
            for (&jpos, rem) in &mut self.jukebox_state {
                let exists_playing = matches!(
                    self.blocks.get(&jpos),
                    Some(Block::Custom { id, props, .. })
                        if id == "jukebox" && props.get("has_record").map(String::as_str) == Some("true")
                );
                if !exists_playing {
                    finished_jukes.push(jpos);
                    continue;
                }
                if *rem > 0 {
                    *rem -= 1;
                }
                if *rem == 0 {
                    finished_jukes.push(jpos);
                }
            }
            for jpos in finished_jukes {
                self.jukebox_state.remove(&jpos);
                if let Some(Block::Custom { id, props: _, .. }) = self.blocks.get_mut(&jpos) {
                    if id == "jukebox" {
                        self.note_dirty_before(jpos);
                        if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&jpos) {
                            props.insert("playing".into(), "false".into());
                        }
                        self.sync_fast_cell_at(jpos);
                        changed.push(jpos);
                        if self.has_hoppers {
                            self.wake_hoppers_if_near(jpos);
                        }
                        trace_sim!(self, 3, jpos, "jukebox", "song finished (playing=false)", vec![]);
                    }
                }
            }
        }

        if !changed.is_empty() {
            self.pop_unsupported_dependents(&mut changed);
            self.propagate_instant(&changed, true);
        }
        changed.clear();
        self.be_changed_buf = changed;
        if !inv_changed.is_empty() {
            self.propagate_instant_ex(&inv_changed, true, false);
        }
        inv_changed.clear();
        self.be_inv_changed_buf = inv_changed;
    }

    /// Break any support-dependent blocks (`Dust`, `Torch`, `Repeater`, `Comparator`, `Lever`,
    /// `Button`, `Rail`, `PressurePlate`, plus Custom carpets/lanterns/coral/buttons/torches) whose support was removed!
    /// Uses a zero-alloc stack buffer for small change sets and preserves Water source when a waterlogged dependent pops!
    fn pop_unsupported_dependents(&mut self, changed: &mut Vec<Pos>) {
        if !self.has_dependents {
            return;
        }
        // Wave 17 Perf P1: O(k) bounding-box guard skips 95%+ of piston strokes when flying machine is away from stationary levers/torches!
        if let Some((dmin, dmax)) = self.dependent_bbox {
            if !changed.iter().any(|p| {
                p.x >= dmin.x
                    && p.x <= dmax.x
                    && p.y >= dmin.y
                    && p.y <= dmax.y
                    && p.z >= dmin.z
                    && p.z <= dmax.z
            }) {
                return;
            }
        }
        let mut check_buf = std::mem::take(&mut self.dep_check_buf);
        check_buf.clear();
        let mut heap_check: Option<FastSet<Pos>> = None;
        let fg_valid = self.fast_grid_valid;
        if fg_valid {
            for &cpos in changed.iter() {
                let mut add_dep_pos = |p: Pos| {
                    if let Some(ref mut set) = heap_check {
                        set.insert(p);
                    } else if !check_buf.contains(&p) {
                        if check_buf.len() < 128 {
                            check_buf.push(p);
                        } else {
                            let mut set = fast_set();
                            for &ep in &check_buf {
                                set.insert(ep);
                            }
                            set.insert(p);
                            heap_check = Some(set);
                        }
                    }
                };
                if let Some((idx, deltas)) = self.fast_grid.interior_idx(cpos, 1) {
                    let cells = self.fast_grid.as_slice();
                    if cells[idx].is_dependent() {
                        add_dep_pos(cpos);
                    }
                    const DIR_ALL_ORDER: [Dir; 6] = [Dir::North, Dir::East, Dir::South, Dir::West, Dir::Up, Dir::Down];
                    for (di, &d) in DIR_ALL_ORDER.iter().enumerate() {
                        if cells[(idx as isize + deltas[di]) as usize].is_dependent() {
                            add_dep_pos(cpos.offset(d));
                        }
                    }
                } else {
                    if self.fast_grid.get(cpos).copied().unwrap_or(FastCell::AIR).is_dependent() {
                        add_dep_pos(cpos);
                    }
                    for d in Dir::ALL {
                        let p = cpos.offset(d);
                        if self.fast_grid.get(p).copied().unwrap_or(FastCell::AIR).is_dependent() {
                            add_dep_pos(p);
                        }
                    }
                }
            }
            if check_buf.is_empty() && heap_check.is_none() {
                self.dep_check_buf = check_buf;
                return;
            }
        } else if changed.len() <= 16 {
            for &cpos in changed.iter() {
                let mut add_u = |p: Pos| {
                    if check_buf.len() < 128 && !check_buf.contains(&p) {
                        check_buf.push(p);
                    }
                };
                add_u(cpos);
                for d in Dir::ALL {
                    add_u(cpos.offset(d));
                }
            }
        } else {
            let mut set = fast_set();
            for &cpos in changed.iter() {
                set.insert(cpos);
                for d in Dir::ALL {
                    set.insert(cpos.offset(d));
                }
            }
            heap_check = Some(set);
        }
        let mut popped = Vec::new();
        let check_one = |pos: Pos,
                         fg: &DenseGrid3D<FastCell>,
                         fg_valid: bool,
                         blocks: &BTreeMap<Pos, Block>,
                         rules: VersionRules|
         -> bool {
            if fg_valid {
                let c = fg.get(pos).copied().unwrap_or(FastCell::AIR);
                if matches!(c.tag(), FC_DUST | FC_REPEATER | FC_COMPARATOR | FC_PLATE | FC_RAIL) {
                    let below = fg.get(pos.offset(Dir::Down)).copied().unwrap_or(FastCell::AIR);
                    if below.tag() != FC_FALLBACK {
                        return !below.has_sturdy_top();
                    }
                }
            }
            lost_support(blocks, pos, rules)
        };
        if let Some(set) = heap_check {
            for pos in set {
                if check_one(pos, &self.fast_grid, fg_valid, &self.blocks, self.rules) {
                    popped.push(pos);
                }
            }
        } else {
            for &pos in &check_buf {
                if check_one(pos, &self.fast_grid, fg_valid, &self.blocks, self.rules) {
                    popped.push(pos);
                }
            }
        }
        check_buf.clear();
        self.dep_check_buf = check_buf;
        self.drop_unsupported(popped, changed);
    }

    fn drop_unsupported(&mut self, popped: Vec<Pos>, changed: &mut Vec<Pos>) {
        if !popped.is_empty() && self.has_dust {
            self.dust_graph_dirty = true;
        }
        for p in popped {
            let old = self.remove_block_sync(p);
            let was_wl = self.waterlogged.remove(&p)
                || old.as_ref().map(|b| b.is_waterlogged()).unwrap_or(false);
            if was_wl {
                // Exact vanilla: popping a waterlogged dependent leaves a Water source block behind!
                self.set_block_sync(p, Block::Fluid { kind: FluidKind::Water, level: 0 });
                self.has_fluids = true;
            }
            changed.push(p);
            if let Some(ob) = old {
                if let Some((drop_item, drop_cnt)) = ob.harvest_item_drop() {
                    let eid = self.next_entity_id;
                    self.next_entity_id += 1;
                    self.entities.push(Entity {
                        id: eid,
                        pos: [p.x as f64 + 0.5, p.y as f64 + 0.25, p.z as f64 + 0.5],
                        vel: [0.0, 0.08, 0.0],
                        kind: EntityKind::Item {
                            name: drop_item.into(),
                            count: drop_cnt,
                        },
                        age: 0,
                        on_ground: false,
                        alive: true,
                    });
                    self.entity_presence_mask |= EPM_ITEM;
                }
                match ob {
                    Block::Repeater { facing, .. } | Block::Comparator { facing, .. } => {
                        changed.push(p.offset(facing));
                    }
                    Block::Torch { .. } => {
                        changed.push(p.offset(Dir::Up));
                    }
                    Block::Lever { attached, .. } | Block::Button { attached, .. } => {
                        changed.push(p.offset(attached));
                    }
                    Block::PressurePlate { .. }
                    | Block::Rail {
                        kind: RailKind::Detector,
                        ..
                    } => {
                        changed.push(p.offset(Dir::Down));
                    }
                    Block::Dust { .. } => {
                        for d in Dir::ALL {
                            changed.push(p.offset(d));
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// Each block update next to a gravity block starts its fall timer (vanilla `FallingBlock.updateShape`).
    fn schedule_gravity_near(&mut self, changed: &[Pos]) {
        for &c in changed {
            for p in [c].into_iter().chain(Dir::ALL.iter().map(|&d| c.offset(d))) {
                if let Some(kind) = self.blocks.get(&p).and_then(gravity_kind_of) {
                    self.schedule_tick_caused(p, TickKind::GravityFall, gravity_delay(kind), 0, Some(c));
                }
            }
        }
    }

    /// A circuit that starts keeps its pistons, droppers and dispensers that wait for an update (only quasi-connectivity
    /// powers them), unless dust that has just lit up or a lit torch powers them: both update two blocks around.
    /// Recorded on 1.21.4: such a piston is out, in whatever order the circuit is built.
    fn lit_at_start_near(&self, p: Pos) -> bool {
        let near = |d: &Pos| (d.x - p.x).abs() + (d.y - p.y).abs() + (d.z - p.z).abs() <= 2;
        self.lit_at_start.iter().any(near)
            || Dir::ALL.iter().flat_map(|&a| Dir::ALL.iter().map(move |&b| (a, b))).any(|(a, b)| {
                let q = p.offset(a);
                [q, q.offset(b)].iter().any(|c| matches!(self.blocks.get(c), Some(Block::Torch { lit: true, .. })))
            })
    }

    fn propagate_instant(&mut self, initial_changed: &[Pos], trigger_observers: bool) {
        self.propagate_instant_internal(initial_changed, trigger_observers, trigger_observers, false);
    }

    fn propagate_instant_ex(
        &mut self,
        initial_changed: &[Pos],
        trigger_observers: bool,
        initial_blockstate_changed: bool,
    ) {
        self.propagate_instant_internal(initial_changed, trigger_observers, initial_blockstate_changed, false);
    }

    fn propagate_instant_internal(
        &mut self,
        initial_changed: &[Pos],
        trigger_observers: bool,
        initial_blockstate_changed: bool,
        skip_pass0_dust_rail: bool,
    ) {
        let mut newly_changed = std::mem::take(&mut self.newly_changed_buf);
        newly_changed.clear();
        newly_changed.extend_from_slice(initial_changed);
        let mut pending_vibs = std::mem::take(&mut self.pending_vibs_buf);
        pending_vibs.clear();
        let mut dust_changed = std::mem::take(&mut self.dust_changed_buf);
        dust_changed.clear();

        for pass in 0..64 {
            let allow_bud_qc = trigger_observers || pass > 0;
            let initial_len = newly_changed.len();
            let prev_sources = if self.record_trace {
                newly_changed.clone()
            } else {
                Vec::new()
            };
            let force_all_dust = self.dust_graph_dirty;
            if self.dust_graph_dirty || self.rail_cache_dirty || self.physics_cache_dirty || !self.fast_grid_valid {
                self.rebuild_dust_and_rail_caches();
                if trigger_observers && !self.dust_graph.last_shape_changed.is_empty() {
                    for p in self.dust_graph.last_shape_changed.drain(..) {
                        if !newly_changed.contains(&p) {
                            newly_changed.push(p);
                        }
                    }
                } else if !self.dust_graph.last_shape_changed.is_empty() {
                    self.dust_graph.last_shape_changed.clear();
                }
            }
            let skip_dr = pass == 0 && skip_pass0_dust_rail;
            if self.has_dust
                && !skip_dr
                && (force_all_dust
                    || !self.dust_graph.has_bounds
                    || newly_changed.iter().any(|&p| self.dust_graph.pos_near_dust(p)))
            {
                dust_changed.clear();
                {
                    let dirty_opt = if self.track_dirty { Some(&mut self.dirty_orig) } else { None };
                    let defer_opt = if self.defer_block_sync && self.fast_grid_valid && !self.track_dirty {
                        Some(&mut self.dirty_sync_indices)
                    } else {
                        None
                    };
                    self.dust_graph.recompute_dirty_fast(
                        &mut self.blocks,
                        Some(&mut self.fast_grid),
                        self.fast_grid_valid,
                        self.rules,
                        &newly_changed,
                        force_all_dust,
                        &mut dust_changed,
                        dirty_opt,
                        defer_opt,
                    );
                }
                if self.record_trace && !dust_changed.is_empty() {
                    for &dp in &dust_changed {
                        let pwr = match self.blocks.get(&dp) {
                            Some(Block::Dust { power, .. }) => *power,
                            _ => 0,
                        };
                        let cause = prev_sources
                            .iter()
                            .min_by_key(|&&sp| sp.manhattan(dp))
                            .copied()
                            .into_iter()
                            .collect();
                        trace_sim!(self, 5, dp, "dust", format!("power={}", pwr), cause);
                    }
                }
                newly_changed.extend_from_slice(&dust_changed);
            }

            if !skip_dr
                && self.has_powered_rails
                && !self.cached_powered_rails.is_empty()
                && newly_changed.iter().any(|&p| self.pos_near_rails(p))
            {
                let mut rail_changed = std::mem::take(&mut self.rail_changed_buf);
                let dirty_opt = if self.track_dirty { Some(&mut self.dirty_orig) } else { None };
                recompute_all_rails_ordered_rails_v(
                    &mut self.blocks,
                    Some(&mut self.fast_grid),
                    self.fast_grid_valid,
                    self.rules,
                    &newly_changed,
                    &self.cached_powered_rails,
                    Some(&self.dust_graph.pointing_masks),
                    dirty_opt,
                    Some((&mut self.rail_direct_mask, &mut self.rail_direct_mask_valid)),
                    &mut rail_changed,
                );
                if self.record_trace && !rail_changed.is_empty() {
                    for &rp in &rail_changed {
                        let pwr = matches!(self.blocks.get(&rp), Some(Block::Rail { powered: true, .. }));
                        let cause = prev_sources
                            .iter()
                            .min_by_key(|&&sp| sp.manhattan(rp))
                            .copied()
                            .into_iter()
                            .collect();
                        trace_sim!(self, 5, rp, "rail", format!("powered={}", pwr), cause);
                    }
                }
                newly_changed.extend_from_slice(&rail_changed);
                rail_changed.clear();
                self.rail_changed_buf = rail_changed;
            }
            if !skip_dr
                && !self.cached_t_junction_rails.is_empty()
                && newly_changed.iter().any(|&p| self.pos_near_rails(p))
            {
                let dirty_opt = if self.track_dirty { Some(&mut self.dirty_orig) } else { None };
                let tj_changed = recompute_t_junction_rails_fast_v(
                    &mut self.blocks,
                    Some(&mut self.fast_grid),
                    self.fast_grid_valid,
                    self.rules,
                    &self.cached_t_junction_rails,
                    &self.dust_graph.pointing_masks,
                    dirty_opt,
                );
                if self.record_trace && !tj_changed.is_empty() {
                    for &rp in &tj_changed {
                        let ax = match self.blocks.get(&rp) {
                            Some(Block::Rail { axis, .. }) => axis.as_str(),
                            _ => "?",
                        };
                        trace_sim!(self, 5, rp, "rail_t_junction", format!("axis={}", ax), vec![]);
                    }
                }
                newly_changed.extend(tj_changed);
            }

            if newly_changed.is_empty() {
                break;
            }
            if self.has_falling {
                self.schedule_gravity_near(&newly_changed);
            }

            if self.has_observers && trigger_observers && self.rules.has_observers {
                let obs_start = if pass == 0 && !initial_blockstate_changed {
                    initial_len
                } else {
                    0
                };
                if self.fast_grid_valid {
                    const OBS_UPDATE_IDX: [(Dir, usize); 6] = [
                        (Dir::West, 3),
                        (Dir::East, 1),
                        (Dir::Down, 5),
                        (Dir::Up, 4),
                        (Dir::North, 0),
                        (Dir::South, 2),
                    ];
                    let mut obs_to_sched: [Option<(Pos, Pos)>; 16] = [None; 16];
                    let mut obs_n = 0usize;
                    let mut obs_extra: Vec<(Pos, Pos)> = Vec::new();
                    for &cpos in &newly_changed[obs_start..] {
                        if let Some((cidx, deltas)) = self.fast_grid.interior_idx(cpos, 1) {
                            let cells = self.fast_grid.as_slice();
                            for &(d, ui) in &OBS_UPDATE_IDX {
                                let oc = cells[(cidx as isize + deltas[ui]) as usize];
                                if oc.tag() == FC_OBSERVER && !oc.b0() {
                                    let opos = cpos.offset(d);
                                    if opos.offset(oc.dir()) == cpos {
                                        if obs_n < 16 {
                                            obs_to_sched[obs_n] = Some((opos, cpos));
                                            obs_n += 1;
                                        } else {
                                            obs_extra.push((opos, cpos));
                                        }
                                    }
                                }
                            }
                        } else {
                            for d in Dir::UPDATE_ORDER {
                                let opos = cpos.offset(d);
                                let oc = self.fast_view().cell(opos);
                                if oc.tag() == FC_OBSERVER && !oc.b0() && opos.offset(oc.dir()) == cpos {
                                    if obs_n < 16 {
                                        obs_to_sched[obs_n] = Some((opos, cpos));
                                        obs_n += 1;
                                    } else {
                                        obs_extra.push((opos, cpos));
                                    }
                                }
                            }
                        }
                    }
                    for item in obs_to_sched[..obs_n].iter().flatten() {
                        self.schedule_tick_caused(item.0, TickKind::ObserverOn, 2, 0, Some(item.1));
                    }
                    for (opos, cpos) in obs_extra {
                        self.schedule_tick_caused(opos, TickKind::ObserverOn, 2, 0, Some(cpos));
                    }
                } else {
                    for &cpos in &newly_changed[obs_start..] {
                        for d in Dir::UPDATE_ORDER {
                            let opos = cpos.offset(d);
                            let oc = self.fast_view().cell(opos);
                            if oc.tag() == FC_OBSERVER && !oc.b0() && opos.offset(oc.dir()) == cpos {
                                self.schedule_tick_caused(opos, TickKind::ObserverOn, 2, 0, Some(cpos));
                            }
                        }
                    }
                }
            }

            self.scratch.clear_targets_idx();
            if self.record_trace {
                self.scratch.cause_map.clear();
            }
            let fg_v = self.fast_grid_valid;
            let view = FastBlockView::new_with_dust(&self.fast_grid, &self.blocks, fg_v, self.has_dust, self.rules);
            for &cpos in &newly_changed {
                let c_idx_opt = if fg_v { self.fast_grid.index_of(cpos) } else { None };
                let c_cell = match c_idx_opt {
                    Some(ci) => self.fast_grid.get_idx_copy(ci),
                    None => view.cell(cpos),
                };
                if c_cell.is_reactive() {
                    self.scratch.mark_target_idx(cpos, c_idx_opt.map_or(u32::MAX, |i| i as u32));
                    if self.record_trace {
                        self.scratch.cause_map.entry(cpos).or_insert(cpos);
                    }
                }
                // Exact Mojang Java `NeighborUpdater` + `DiodeBlock`/`ObserverBlock`/`RedstoneWireBlock`
                // + `updateNeighbourForOutputSignal` rules accelerated by 8-byte `FastCell` L1 grid!
                let c_tag = c_cell.tag();
                let c_is_dust = c_tag == FC_DUST;
                let diode_obs_out: Option<Dir> = match c_tag {
                    FC_REPEATER | FC_COMPARATOR => Some(c_cell.dir()),
                    FC_OBSERVER => Some(c_cell.dir().opposite()),
                    _ => None,
                };
                let strong_dir_opt: Option<Dir> = match c_tag {
                    FC_TORCH => Some(Dir::Up),
                    FC_LEVER | FC_BUTTON => Some(c_cell.dir()),
                    FC_PLATE => Some(Dir::Down),
                    FC_RAIL if c_cell.sub() == 2 => Some(Dir::Down),
                    FC_FALLBACK => match get_block(&self.blocks, cpos) {
                        Block::Custom { id, props, .. } if id == "lightning_rod" || id.ends_with("_lightning_rod") => Some(
                            props
                                .get("facing")
                                .and_then(|s| Dir::from_str(s))
                                .map(Dir::opposite)
                                .unwrap_or(Dir::Down),
                        ),
                        Block::Custom { id, .. } if id == "trapped_chest" || id == "lectern" => Some(Dir::Down),
                        Block::Container { kind: ContainerKind::Lectern, .. } => Some(Dir::Down),
                        _ => None,
                    },
                    _ => None,
                };
                let c_all_cond_cascade = c_tag == FC_TARGET
                    || (c_tag == FC_FALLBACK
                        && matches!(get_block(&self.blocks, cpos), Block::Custom { id, .. } if id == "tripwire_hook"));
                let c_is_air = c_tag == FC_AIR;

                if fg_v {
                    if let Some((cidx, deltas)) = self.fast_grid.interior_idx(cpos, 2) {
                        const UPDATE_DIR_IDX: [(Dir, usize); 6] = [
                            (Dir::West, 3),
                            (Dir::East, 1),
                            (Dir::Down, 5),
                            (Dir::Up, 4),
                            (Dir::North, 0),
                            (Dir::South, 2),
                        ];
                        let cells = self.fast_grid.as_slice();
                        for &(d1, ui1) in &UPDATE_DIR_IDX {
                            let n1_idx = (cidx as isize + deltas[ui1]) as usize;
                            let n1_cell = cells[n1_idx];
                            if n1_cell.is_reactive() {
                                let n1 = cpos.offset(d1);
                                self.scratch.mark_target_idx(n1, n1_idx as u32);
                                if self.record_trace {
                                    self.scratch.cause_map.entry(n1).or_insert(cpos);
                                }
                            }
                            let n1_is_cond = n1_cell.is_conductor();
                            let cascade_through_air =
                                diode_obs_out == Some(d1) || (c_is_dust && !n1_is_cond);
                            let cascade_through_cond = n1_is_cond
                                && (c_is_dust
                                    || diode_obs_out == Some(d1)
                                    || strong_dir_opt == Some(d1)
                                    || c_all_cond_cascade);

                            if cascade_through_cond || diode_obs_out == Some(d1) {
                                let n1 = cpos.offset(d1);
                                for &(d2, ui2) in &UPDATE_DIR_IDX {
                                    let n2_idx = (n1_idx as isize + deltas[ui2]) as usize;
                                    let n2_cell = cells[n2_idx];
                                    if n2_cell.is_reactive() {
                                        let n2 = n1.offset(d2);
                                        self.scratch.mark_target_idx(n2, n2_idx as u32);
                                        if self.record_trace {
                                            self.scratch.cause_map.entry(n2).or_insert(cpos);
                                        }
                                    }
                                }
                            } else if cascade_through_air && self.has_qc_blocks {
                                let n1 = cpos.offset(d1);
                                for &(d2, ui2) in &UPDATE_DIR_IDX {
                                    let n2_idx = (n1_idx as isize + deltas[ui2]) as usize;
                                    if cells[n2_idx].is_qc_block() {
                                        let n2 = n1.offset(d2);
                                        self.scratch.mark_target_idx(n2, n2_idx as u32);
                                        if self.record_trace {
                                            self.scratch.cause_map.entry(n2).or_insert(cpos);
                                        }
                                    }
                                }
                            } else if n1_is_cond && (self.pos_near_comparators(cpos) || c_is_air) {
                                let n1 = cpos.offset(d1);
                                for &(d2, ui2) in &UPDATE_DIR_IDX {
                                    let n2_idx = (n1_idx as isize + deltas[ui2]) as usize;
                                    let n2_cell = cells[n2_idx];
                                    let should_mark = if n2_cell.tag() == FC_COMPARATOR {
                                        true
                                    } else if c_is_air {
                                        n2_cell.is_reactive() && !n2_cell.is_qc_block()
                                    } else {
                                        false
                                    };
                                    if should_mark {
                                        let n2 = n1.offset(d2);
                                        self.scratch.mark_target_idx(n2, n2_idx as u32);
                                        if self.record_trace {
                                            self.scratch.cause_map.entry(n2).or_insert(cpos);
                                        }
                                    }
                                }
                            } else if self.rules.soft_inversion_piston_torch
                                && n1_cell.tag() == FC_PISTON
                            {
                                let n1 = cpos.offset(d1);
                                for &(d2, ui2) in &UPDATE_DIR_IDX {
                                    let n2_idx = (n1_idx as isize + deltas[ui2]) as usize;
                                    if cells[n2_idx].tag() == FC_TORCH {
                                        let n2 = n1.offset(d2);
                                        self.scratch.mark_target_idx(n2, n2_idx as u32);
                                        if self.record_trace {
                                            self.scratch.cause_map.entry(n2).or_insert(cpos);
                                        }
                                    }
                                }
                            }
                        }
                        continue;
                    }
                }

                for d1 in Dir::UPDATE_ORDER {
                    let n1 = cpos.offset(d1);
                    let n1_idx = if fg_v { self.fast_grid.index_of(n1) } else { None };
                    let n1_cell = match n1_idx {
                        Some(i) => self.fast_grid.get_idx_copy(i),
                        None => view.cell(n1),
                    };
                    if n1_cell.is_reactive() {
                        self.scratch.mark_target_idx(n1, n1_idx.map_or(u32::MAX, |i| i as u32));
                        if self.record_trace {
                            self.scratch.cause_map.entry(n1).or_insert(cpos);
                        }
                    }
                    let n1_is_cond = n1_cell.is_conductor();
                    let cascade_through_air =
                        diode_obs_out == Some(d1) || (c_is_dust && !n1_is_cond);
                    let cascade_through_cond = n1_is_cond
                        && (c_is_dust
                            || diode_obs_out == Some(d1)
                            || strong_dir_opt == Some(d1)
                            || c_all_cond_cascade);

                    if cascade_through_cond || diode_obs_out == Some(d1) {
                        for d2 in Dir::UPDATE_ORDER {
                            let n2 = n1.offset(d2);
                            let n2_idx = if fg_v { self.fast_grid.index_of(n2) } else { None };
                            let n2_cell = match n2_idx {
                                Some(i) => self.fast_grid.get_idx_copy(i),
                                None => view.cell(n2),
                            };
                            if n2_cell.is_reactive() {
                                self.scratch.mark_target_idx(n2, n2_idx.map_or(u32::MAX, |i| i as u32));
                                if self.record_trace {
                                    self.scratch.cause_map.entry(n2).or_insert(cpos);
                                }
                            }
                        }
                    } else if cascade_through_air && self.has_qc_blocks {
                        // Redstone Dust sends Manhattan distance-2 neighbor updates across Air to ALL 6 neighbors of n1!
                        for d2 in Dir::UPDATE_ORDER {
                            let n2 = n1.offset(d2);
                            let n2_idx = if fg_v { self.fast_grid.index_of(n2) } else { None };
                            let n2_cell = match n2_idx {
                                Some(i) => self.fast_grid.get_idx_copy(i),
                                None => view.cell(n2),
                            };
                            if n2_cell.is_qc_block() {
                                self.scratch.mark_target_idx(n2, n2_idx.map_or(u32::MAX, |i| i as u32));
                                if self.record_trace {
                                    self.scratch.cause_map.entry(n2).or_insert(cpos);
                                }
                            }
                        }
                    } else if n1_is_cond && (self.pos_near_comparators(cpos) || c_is_air) {
                        // `Level.updateNeighbourForOutputSignal`: Comparators reading containers/analog blocks through a conductor!
                        // When a block was removed (`c_is_air`), also notify non-QC reactive blocks around `n1` without breaking BUDs!
                        for d2 in Dir::UPDATE_ORDER {
                            let n2 = n1.offset(d2);
                            let n2_idx = if fg_v { self.fast_grid.index_of(n2) } else { None };
                            let n2_cell = match n2_idx {
                                Some(i) => self.fast_grid.get_idx_copy(i),
                                None => view.cell(n2),
                            };
                            let should_mark = if n2_cell.tag() == FC_COMPARATOR {
                                true
                            } else if c_is_air {
                                n2_cell.is_reactive() && !n2_cell.is_qc_block()
                            } else {
                                false
                            };
                            if should_mark {
                                self.scratch.mark_target_idx(n2, n2_idx.map_or(u32::MAX, |i| i as u32));
                                if self.record_trace {
                                    self.scratch.cause_map.entry(n2).or_insert(cpos);
                                }
                            }
                        }
                    } else if self.rules.soft_inversion_piston_torch
                        && n1_cell.tag() == FC_PISTON
                    {
                        // Bedrock soft-inversion: Torches attached to a Piston whose power changed!
                        for d2 in Dir::UPDATE_ORDER {
                            let n2 = n1.offset(d2);
                            let n2_idx = if fg_v { self.fast_grid.index_of(n2) } else { None };
                            let n2_cell = match n2_idx {
                                Some(i) => self.fast_grid.get_idx_copy(i),
                                None => view.cell(n2),
                            };
                            if n2_cell.tag() == FC_TORCH {
                                self.scratch.mark_target_idx(n2, n2_idx.map_or(u32::MAX, |i| i as u32));
                                if self.record_trace {
                                    self.scratch.cause_map.entry(n2).or_insert(cpos);
                                }
                            }
                        }
                    }
                }
            }

            let exp_origin = if self.rules.experimental_wire_order {
                newly_changed
                    .iter()
                    .copied()
                    .find(|&p| self.dust_graph.orient_at(p).is_some())
                    .or_else(|| newly_changed.first().copied())
            } else {
                None
            };
            newly_changed.clear();
            let mut sorted_targets_idx = std::mem::take(&mut self.scratch.sorted_targets_idx);
            if let Some(orig) = exp_origin {
                // Exact Mojang Java 1.21.2+ `ExperimentalRedstoneWireEvaluator` / `Orientation.getDirections`:
                // rotationally symmetric orientation-relative order:
                // `Back -> Front -> Left -> Right -> Down -> Up`!
                let (fx, fz): (i32, i32) = match self.dust_graph.orient_at(orig).unwrap_or(Dir::North) {
                    Dir::North => (0, -1),
                    Dir::East => (1, 0),
                    Dir::South => (0, 1),
                    Dir::West => (-1, 0),
                    _ => (0, -1),
                };
                let (rx, rz) = (-fz, fx); // Right unit vector in XZ plane (Left = -Right)
                sorted_targets_idx.sort_unstable_by_key(|&(p, _)| {
                    let dist = p.manhattan(orig);
                    let dx = p.x - orig.x;
                    let dy = p.y - orig.y;
                    let dz = p.z - orig.z;
                    let along_fwd = dx * fx + dz * fz;
                    let along_right = dx * rx + dz * rz;
                    let orient = if along_right == 0 && along_fwd < 0 {
                        0u8 // Back
                    } else if along_right == 0 && along_fwd > 0 {
                        1u8 // Front
                    } else if along_right < 0 {
                        2u8 // Left
                    } else if along_right > 0 {
                        3u8 // Right
                    } else if dy < 0 {
                        4u8 // Down
                    } else {
                        5u8 // Up
                    };
                    (dist, orient, along_right, -along_fwd, dy, p.x, p.z)
                });
            }
            // Note: Vanilla Java preserves exact causal + rail-wave + `Dir::UPDATE_ORDER` (W-E-D-U-N-S) insertion order!

            enum ReactiveSnap {
                Tnt,
                Lamp(bool),
                CopperBulb(bool, bool),
                NoteBlock(bool, u8),
                Trapdoor(bool),
                Door(bool),
                FenceGate(bool),
                Hopper(bool),
                Repeater(Dir, u8, bool, bool),
                Comparator(Dir, ComparatorMode, u8),
                Crafter,
                Torch(Dir, bool),
                Dropper(bool),
                Dispenser(bool),
                Piston(Dir, bool),
                CustomDoorLike(bool),
                CustomBell(bool),
                CustomCopperBulb(bool, bool),
                CustomTnt,
                CustomLamp(bool),
                CustomWall,
                CustomLeaves,
                CustomScaffolding,
                CustomNoteBlock(bool, u8),
                CustomBigDripleaf,
                Other,
            }

            for &(tpos, tidx) in &sorted_targets_idx {
                let snap = if self.fast_grid_valid {
                    let c = if tidx != u32::MAX {
                        self.fast_grid.get_idx_copy(tidx as usize)
                    } else {
                        self.fast_grid.get(tpos).copied().unwrap_or(FastCell::AIR)
                    };
                    match c.tag() {
                        FC_AIR => continue,
                        FC_TNT => ReactiveSnap::Tnt,
                        FC_LAMP => ReactiveSnap::Lamp(c.b0()),
                        FC_BULB => ReactiveSnap::CopperBulb(c.b0(), c.b1()),
                        FC_HOPPER => ReactiveSnap::Hopper(c.b0()),
                        FC_REPEATER => ReactiveSnap::Repeater(c.dir(), c.sig(), c.b0(), c.b1()),
                        FC_COMPARATOR => ReactiveSnap::Comparator(
                            c.dir(),
                            if c.b0() { ComparatorMode::Subtract } else { ComparatorMode::Compare },
                            c.sig(),
                        ),
                        FC_TORCH => ReactiveSnap::Torch(c.dir(), c.b0()),
                        FC_DROPPER => ReactiveSnap::Dropper(c.b0()),
                        FC_DISPENSER => ReactiveSnap::Dispenser(c.b0()),
                        FC_PISTON => ReactiveSnap::Piston(c.dir(), c.b1()),
                        FC_LEAVES => ReactiveSnap::CustomLeaves,
                        FC_NOTEBLOCK => ReactiveSnap::NoteBlock(c.b0(), c.sub()),
                        FC_STATIC | FC_FALLBACK => match self.blocks.get(&tpos) {
                            Some(&Block::NoteBlock { powered, note }) => ReactiveSnap::NoteBlock(powered, note),
                            Some(&Block::Trapdoor { open }) => ReactiveSnap::Trapdoor(open),
                            Some(&Block::Door { open, .. }) => ReactiveSnap::Door(open),
                            Some(&Block::FenceGate { open }) => ReactiveSnap::FenceGate(open),
                            Some(Block::Container { kind: ContainerKind::Crafter, .. }) if self.rules.has_crafter => {
                                ReactiveSnap::Crafter
                            }
                            Some(Block::Custom { id, props, .. }) => {
                                if id == "crafter" && self.rules.has_crafter {
                                    ReactiveSnap::Crafter
                                } else if id.ends_with("_trapdoor") || id.ends_with("_door") || id.ends_with("_fence_gate") {
                                    ReactiveSnap::CustomDoorLike(props.get("open").map(String::as_str) == Some("true"))
                                } else if id == "bell" {
                                    ReactiveSnap::CustomBell(props.get("powered").map(String::as_str) == Some("true"))
                                } else if id == "tnt" || id == "underwater_tnt" {
                                    ReactiveSnap::CustomTnt
                                } else if id == "redstone_lamp" {
                                    ReactiveSnap::CustomLamp(props.get("lit").map(String::as_str) == Some("true"))
                                } else if id.ends_with("copper_bulb") {
                                    ReactiveSnap::CustomCopperBulb(
                                        props.get("powered").map(String::as_str) == Some("true"),
                                        props.get("lit").map(String::as_str) == Some("true"),
                                    )
                                } else if id.ends_with("_wall") {
                                    ReactiveSnap::CustomWall
                                } else if id.ends_with("_leaves") {
                                    ReactiveSnap::CustomLeaves
                                } else if id == "scaffolding" {
                                    ReactiveSnap::CustomScaffolding
                                } else if id == "note_block" {
                                    let p = props.get("powered").map(String::as_str) == Some("true");
                                    let n = props.get("note").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0).min(24);
                                    ReactiveSnap::CustomNoteBlock(p, n)
                                } else if id == "big_dripleaf" {
                                    ReactiveSnap::CustomBigDripleaf
                                } else {
                                    ReactiveSnap::Other
                                }
                            }
                            _ => continue,
                        },
                        _ => continue,
                    }
                } else {
                    match self.blocks.get(&tpos) {
                        Some(Block::Tnt) => ReactiveSnap::Tnt,
                        Some(&Block::Lamp { lit }) => ReactiveSnap::Lamp(lit),
                        Some(&Block::CopperBulb { lit, powered }) => ReactiveSnap::CopperBulb(lit, powered),
                        Some(&Block::NoteBlock { powered, note }) => ReactiveSnap::NoteBlock(powered, note),
                        Some(&Block::Trapdoor { open }) => ReactiveSnap::Trapdoor(open),
                        Some(&Block::Door { open, .. }) => ReactiveSnap::Door(open),
                        Some(&Block::FenceGate { open }) => ReactiveSnap::FenceGate(open),
                        Some(&Block::Hopper { locked, .. }) => ReactiveSnap::Hopper(locked),
                        Some(&Block::Repeater { facing, delay, powered, locked }) => {
                            ReactiveSnap::Repeater(facing, delay, powered, locked)
                        }
                        Some(&Block::Comparator { facing, mode, output }) => {
                            ReactiveSnap::Comparator(facing, mode, output)
                        }
                        Some(Block::Container { kind: ContainerKind::Crafter, .. }) if self.rules.has_crafter => {
                            ReactiveSnap::Crafter
                        }
                        Some(&Block::Torch { attached, lit }) => ReactiveSnap::Torch(attached, lit),
                        Some(&Block::Dropper { triggered, .. }) => ReactiveSnap::Dropper(triggered),
                        Some(&Block::Dispenser { triggered, .. }) => ReactiveSnap::Dispenser(triggered),
                        Some(&Block::Piston { facing, extended, .. }) => ReactiveSnap::Piston(facing, extended),
                        Some(Block::Custom { id, props, .. }) => {
                            if id == "crafter" && self.rules.has_crafter {
                                ReactiveSnap::Crafter
                            } else if id.ends_with("_trapdoor") || id.ends_with("_door") || id.ends_with("_fence_gate") {
                                ReactiveSnap::CustomDoorLike(props.get("open").map(String::as_str) == Some("true"))
                            } else if id == "bell" {
                                ReactiveSnap::CustomBell(props.get("powered").map(String::as_str) == Some("true"))
                            } else if id == "tnt" {
                                ReactiveSnap::CustomTnt
                            } else if id == "redstone_lamp" {
                                ReactiveSnap::CustomLamp(props.get("lit").map(String::as_str) == Some("true"))
                            } else if id.ends_with("copper_bulb") {
                                ReactiveSnap::CustomCopperBulb(
                                    props.get("powered").map(String::as_str) == Some("true"),
                                    props.get("lit").map(String::as_str) == Some("true"),
                                )
                            } else if id.ends_with("_wall") {
                                ReactiveSnap::CustomWall
                            } else if id.ends_with("_leaves") {
                                ReactiveSnap::CustomLeaves
                            } else if id == "scaffolding" {
                                ReactiveSnap::CustomScaffolding
                            } else if id == "note_block" {
                                let p = props.get("powered").map(String::as_str) == Some("true");
                                let n = props.get("note").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0).min(24);
                                ReactiveSnap::CustomNoteBlock(p, n)
                            } else if id == "big_dripleaf" {
                                ReactiveSnap::CustomBigDripleaf
                            } else {
                                ReactiveSnap::Other
                            }
                        }
                        _ => continue,
                    }
                };
                let cause_opt = if self.record_trace {
                    self.scratch.cause_map.get(&tpos).copied()
                } else {
                    None
                };
                match snap {
                    ReactiveSnap::Tnt => {
                        if component_power_fast(self.fast_view(), tpos, None, &self.dust_graph.pointing_masks) > 0 {
                            self.remove_block_sync(tpos);
                            let id = self.next_entity_id;
                            self.next_entity_id += 1;
                            self.entities.push(Entity {
                                id,
                                pos: [tpos.x as f64 + 0.5, tpos.y as f64, tpos.z as f64 + 0.5],
                                vel: primed_tnt_velocity(self.world_rng_state, id),
                                kind: EntityKind::PrimedTnt { fuse: 80 },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                            if self.record_events {
                                self.events.push(SimEvent::TntIgnited { gt: self.gt, pos: tpos });
                            }
                            trace_sim!(self, 5, tpos, "tnt_ignite", "fuse=80 GT", cause_opt.into_iter().collect());
                            newly_changed.push(tpos);
                            pending_vibs.push((tpos, VIB_ACTIVATE));
                        }
                    }
                    ReactiveSnap::Lamp(lit) => {
                        let pow = component_power_fast(self.fast_view(), tpos, None, &self.dust_graph.pointing_masks) > 0;
                        if pow && !lit {
                            if self.defer_block_sync && self.fast_grid_valid && !self.track_dirty {
                                if let Some(&c) = self.fast_grid.get(tpos) {
                                    self.write_fast_cell_deferred(tpos, c.with_b0(true));
                                }
                            } else {
                                self.note_dirty_before(tpos);
                                if let Some(Block::Lamp { lit: l }) = self.blocks.get_mut(&tpos) {
                                    *l = true;
                                }
                                if self.fast_grid_valid {
                                    if let Some(cell) = self.fast_grid.get_mut(tpos) {
                                        *cell = cell.with_b0(true);
                                    }
                                }
                            }
                            self.light_cache_dirty = true;
                            trace_sim!(self, 5, tpos, "lamp", "lit false -> true", cause_opt.into_iter().collect());
                            newly_changed.push(tpos);
                        } else if !pow && lit {
                            self.schedule_tick_caused(tpos, TickKind::LampOff, 4, 0, cause_opt);
                        }
                    }
                    ReactiveSnap::CopperBulb(lit, powered) => {
                        let now_pow = component_power_fast(self.fast_view(), tpos, None, &self.dust_graph.pointing_masks) > 0;
                        if now_pow != powered {
                            let new_lit = if now_pow && !powered { !lit } else { lit };
                            self.note_dirty_before(tpos);
                            if let Some(Block::CopperBulb {
                                lit: l,
                                powered: p,
                            }) = self.blocks.get_mut(&tpos)
                            {
                                *l = new_lit;
                                *p = now_pow;
                            }
                            if self.fast_grid_valid {
                                if let Some(cell) = self.fast_grid.get_mut(tpos) {
                                    *cell = cell.with_b0(new_lit).with_b1(now_pow);
                                }
                            }
                            if new_lit != lit {
                                self.light_cache_dirty = true;
                                pending_vibs.push((tpos, VIB_ACTIVATE));
                                if self.record_events {
                                    self.events.push(SimEvent::CopperBulbToggle {
                                        gt: self.gt,
                                        pos: tpos,
                                        lit: new_lit,
                                    });
                                }
                            }
                            if self.record_trace {
                                trace_sim!(self, 
                                    5,
                                    tpos,
                                    "copper_bulb",
                                    format!("lit={} powered={}", new_lit, now_pow),
                                    cause_opt.into_iter().collect(),
                                );
                            }
                            newly_changed.push(tpos);
                        }
                    }
                    ReactiveSnap::NoteBlock(powered, note) => {
                        let now_pow = component_power_fast(self.fast_view(), tpos, None, &self.dust_graph.pointing_masks) > 0;
                        if now_pow != powered {
                            self.note_dirty_before(tpos);
                            if let Some(Block::NoteBlock { powered: p, .. }) =
                                self.blocks.get_mut(&tpos)
                            {
                                *p = now_pow;
                            }
                            if self.fast_grid_valid {
                                if let Some(cell) = self.fast_grid.get_mut(tpos) {
                                    *cell = cell.with_b0(now_pow);
                                }
                            }
                            if now_pow && !powered && self.note_block_sounds(tpos) {
                                let inst = self.record_note_play(tpos, note);
                                if self.record_trace {
                                    trace_sim!(self, 
                                        5,
                                        tpos,
                                        "note_block",
                                        format!("instrument={} note={}", inst, note),
                                        cause_opt.into_iter().collect(),
                                    );
                                }
                                pending_vibs.push((tpos, VIB_NOTE_BLOCK));
                            }
                            newly_changed.push(tpos);
                        }
                    }
                    ReactiveSnap::Trapdoor(open) => {
                        let now_pow = component_power_fast(self.fast_view(), tpos, None, &self.dust_graph.pointing_masks) > 0;
                        let was_pow = self.door_powered.contains(&tpos);
                        if now_pow != was_pow {
                            if now_pow {
                                self.door_powered.insert(tpos);
                            } else {
                                self.door_powered.remove(&tpos);
                            }
                            if now_pow != open {
                                self.note_dirty_before(tpos);
                                if let Some(Block::Trapdoor { open: o }) = self.blocks.get_mut(&tpos) {
                                    *o = now_pow;
                                }
                                self.sync_fast_cell_at(tpos);
                                pending_vibs.push((tpos, if now_pow { VIB_ACTIVATE } else { VIB_DEACTIVATE }));
                            }
                            // `powered` is a real blockstate property on Trapdoors -> always triggers Observers!
                            newly_changed.push(tpos);
                        }
                    }
                    ReactiveSnap::Door(open) => {
                        let now_pow = component_power_fast(self.fast_view(), tpos, None, &self.dust_graph.pointing_masks) > 0;
                        let was_pow = self.door_powered.contains(&tpos);
                        if now_pow != was_pow {
                            if now_pow {
                                self.door_powered.insert(tpos);
                            } else {
                                self.door_powered.remove(&tpos);
                            }
                            if now_pow != open {
                                self.note_dirty_before(tpos);
                                if let Some(Block::Door { open: o, .. }) = self.blocks.get_mut(&tpos) {
                                    *o = now_pow;
                                }
                                self.sync_fast_cell_at(tpos);
                                pending_vibs.push((tpos, if now_pow { VIB_ACTIVATE } else { VIB_DEACTIVATE }));
                            }
                            newly_changed.push(tpos);
                        }
                    }
                    ReactiveSnap::FenceGate(open) => {
                        let now_pow = component_power_fast(self.fast_view(), tpos, None, &self.dust_graph.pointing_masks) > 0;
                        let was_pow = self.door_powered.contains(&tpos);
                        if now_pow != was_pow {
                            if now_pow {
                                self.door_powered.insert(tpos);
                            } else {
                                self.door_powered.remove(&tpos);
                            }
                            if now_pow != open {
                                self.note_dirty_before(tpos);
                                if let Some(Block::FenceGate { open: o }) = self.blocks.get_mut(&tpos) {
                                    *o = now_pow;
                                }
                                self.sync_fast_cell_at(tpos);
                                pending_vibs.push((tpos, if now_pow { VIB_ACTIVATE } else { VIB_DEACTIVATE }));
                            }
                            newly_changed.push(tpos);
                        }
                    }
                    ReactiveSnap::CustomDoorLike(was_open) => {
                        let now_pow = component_power_fast(self.fast_view(), tpos, None, &self.dust_graph.pointing_masks) > 0;
                        let was_pow = self.door_powered.contains(&tpos);
                        if now_pow != was_pow {
                            if now_pow {
                                self.door_powered.insert(tpos);
                            } else {
                                self.door_powered.remove(&tpos);
                            }
                            self.note_dirty_before(tpos);
                            if let Some(Block::Custom { id: cid, props: cp, flags: cf }) = self.blocks.get_mut(&tpos) {
                                cp.insert("powered".into(), if now_pow { "true" } else { "false" }.into());
                                if now_pow != was_open {
                                    cp.insert("open".into(), if now_pow { "true" } else { "false" }.into());
                                }
                                *cf = classify_mc_block_flags(cid, cp);
                            }
                            self.sync_fast_cell_at(tpos);
                            if now_pow != was_open {
                                pending_vibs.push((tpos, if now_pow { VIB_ACTIVATE } else { VIB_DEACTIVATE }));
                            }
                            newly_changed.push(tpos);
                        }
                    }
                    ReactiveSnap::CustomBell(was_pow) => {
                        let now_pow = component_power_fast(self.fast_view(), tpos, None, &self.dust_graph.pointing_masks) > 0;
                        if now_pow != was_pow {
                            self.note_dirty_before(tpos);
                            if let Some(Block::Custom { props: cp, .. }) = self.blocks.get_mut(&tpos) {
                                cp.insert("powered".into(), if now_pow { "true" } else { "false" }.into());
                            }
                            self.sync_fast_cell_at(tpos);
                            if now_pow {
                                pending_vibs.push((tpos, VIB_BLOCK_CHANGE));
                                self.start_bell(tpos);
                            }
                            newly_changed.push(tpos);
                        }
                    }
                    ReactiveSnap::CustomCopperBulb(was_pow, was_lit) => {
                        let now_pow = component_power_fast(self.fast_view(), tpos, None, &self.dust_graph.pointing_masks) > 0;
                        if now_pow != was_pow {
                            let new_lit = if now_pow && !was_pow { !was_lit } else { was_lit };
                            self.note_dirty_before(tpos);
                            if let Some(Block::Custom { props: cp, .. }) = self.blocks.get_mut(&tpos) {
                                cp.insert("powered".into(), if now_pow { "true" } else { "false" }.into());
                                cp.insert("lit".into(), if new_lit { "true" } else { "false" }.into());
                            }
                            self.sync_fast_cell_at(tpos);
                            if new_lit != was_lit {
                                self.light_cache_dirty = true;
                                pending_vibs.push((tpos, VIB_ACTIVATE));
                                if self.record_events {
                                    self.events.push(SimEvent::CopperBulbToggle {
                                        gt: self.gt,
                                        pos: tpos,
                                        lit: new_lit,
                                    });
                                }
                            }
                            newly_changed.push(tpos);
                        }
                    }
                    ReactiveSnap::CustomTnt => {
                        if component_power_fast(self.fast_view(), tpos, None, &self.dust_graph.pointing_masks) > 0 {
                            let is_uw = matches!(self.blocks.get(&tpos), Some(Block::Custom { id, .. }) if id == "underwater_tnt");
                            self.remove_block_sync(tpos);
                            let id = self.next_entity_id;
                            self.next_entity_id += 1;
                            self.entities.push(Entity {
                                id,
                                pos: [tpos.x as f64 + 0.5, tpos.y as f64, tpos.z as f64 + 0.5],
                                vel: primed_tnt_velocity(self.world_rng_state, id),
                                kind: EntityKind::PrimedTnt { fuse: 80 },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                            if is_uw && self.rules.has_underwater_tnt {
                                self.entity_meta.entry(id).or_default().underwater_tnt = true;
                                self.entity_meta_flags |= EM_HAS_STATUS;
                            }
                            if self.record_events {
                                self.events.push(SimEvent::TntIgnited { gt: self.gt, pos: tpos });
                            }
                            trace_sim!(self, 5, tpos, "tnt_ignite", "fuse=80 GT", cause_opt.into_iter().collect());
                            newly_changed.push(tpos);
                            pending_vibs.push((tpos, VIB_ACTIVATE));
                        }
                    }
                    ReactiveSnap::CustomLamp(lit) => {
                        let pow = component_power_fast(self.fast_view(), tpos, None, &self.dust_graph.pointing_masks) > 0;
                        if pow && !lit {
                            self.note_dirty_before(tpos);
                            if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&tpos) {
                                props.insert("lit".into(), "true".into());
                            }
                            self.sync_fast_cell_at(tpos);
                            self.light_cache_dirty = true;
                            trace_sim!(self, 5, tpos, "lamp", "lit false -> true", cause_opt.into_iter().collect());
                            newly_changed.push(tpos);
                        } else if !pow && lit {
                            self.schedule_tick_caused(tpos, TickKind::LampOff, 4, 0, cause_opt);
                        }
                    }
                    // A wall takes its new shape at once, and a changed post carries on down the column (1.16+).
                    ReactiveSnap::CustomWall => {
                        if !self.rules.has_wallstone_pillar {
                            continue;
                        }
                        let new = wall_shape(&self.blocks, tpos, self.rules);
                        let Some(Block::Custom { props, .. }) = self.blocks.get(&tpos) else { continue };
                        let old = WallShape::from_props(props, WallShape { up: true, sides: [0; 4] });
                        if new != old {
                            self.note_dirty_before(tpos);
                            if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&tpos) {
                                new.write(props);
                            }
                            self.sync_fast_cell_at(tpos);
                            trace_sim!(self, 5, tpos, "wallstone", format!("up {} -> {}", old.up, new.up), cause_opt.into_iter().collect());
                            newly_changed.push(tpos);
                        }
                    }
                    // 1-GT Leafstone & Scaffolding distance wire propagation!
                    ReactiveSnap::CustomLeaves => {
                        self.schedule_tick_caused(tpos, TickKind::LeafDistance, 1, 0, cause_opt);
                    }
                    ReactiveSnap::CustomScaffolding => {
                        self.schedule_tick_caused(tpos, TickKind::ScaffoldingTick, 1, 0, cause_opt);
                    }
                    ReactiveSnap::CustomNoteBlock(powered, note) => {
                        let now_pow = component_power_fast(self.fast_view(), tpos, None, &self.dust_graph.pointing_masks) > 0;
                        if now_pow != powered {
                            self.note_dirty_before(tpos);
                            if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&tpos) {
                                props.insert("powered".into(), if now_pow { "true" } else { "false" }.into());
                            }
                            self.sync_fast_cell_at(tpos);
                            if now_pow && !powered && self.note_block_sounds(tpos) {
                                let inst = self.record_note_play(tpos, note);
                                if self.record_trace {
                                    trace_sim!(
                                        self,
                                        5,
                                        tpos,
                                        "note_block",
                                        format!("instrument={} note={}", inst, note),
                                        cause_opt.into_iter().collect(),
                                    );
                                }
                                pending_vibs.push((tpos, VIB_NOTE_BLOCK));
                            }
                            newly_changed.push(tpos);
                        }
                    }
                    ReactiveSnap::CustomBigDripleaf => {
                        // Vanilla Mojang: redstone power on `big_dripleaf` HEAD immediately locks & resets tilt="none"!
                        if self.rules.has_big_dripleaf
                            && component_power_fast(self.fast_view(), tpos, None, &self.dust_graph.pointing_masks) > 0
                        {
                            let needs_reset = matches!(
                                self.blocks.get(&tpos),
                                Some(Block::Custom { id, props, .. })
                                    if id == "big_dripleaf" && props.get("tilt").map(String::as_str).unwrap_or("none") != "none"
                            );
                            if needs_reset {
                                self.set_big_dripleaf_tilt(tpos, "none", &mut newly_changed);
                                pending_vibs.push((tpos, VIB_BLOCK_CHANGE));
                            }
                        }
                    }
                    ReactiveSnap::Hopper(locked) => {
                        let now_locked = component_power_fast(
                            self.fast_view(),
                            tpos,
                            None,
                            &self.dust_graph.pointing_masks,
                        ) > 0;
                        if now_locked != locked {
                            self.note_dirty_before(tpos);
                            if let Some(Block::Hopper { locked: l, .. }) =
                                self.blocks.get_mut(&tpos)
                            {
                                *l = now_locked;
                            }
                            if self.fast_grid_valid {
                                if let Some(cell) = self.fast_grid.get_mut(tpos) {
                                    *cell = cell.with_b0(now_locked);
                                }
                            }
                            self.hoppers_need_wake = true;
                            self.all_hoppers_sleeping = false;
                            trace_sim!(self, 
                                5,
                                tpos,
                                "hopper_lock",
                                format!("locked={}", now_locked),
                                cause_opt.into_iter().collect(),
                            );
                            newly_changed.push(tpos);
                        }
                    }
                    ReactiveSnap::Repeater(facing, delay, powered, locked) => {
                        let now_locked = repeater_is_locked_fast(self.fast_view(), tpos, facing);
                        if now_locked != locked {
                            self.note_dirty_before(tpos);
                            if let Some(Block::Repeater { locked: l, .. }) =
                                self.blocks.get_mut(&tpos)
                            {
                                *l = now_locked;
                            }
                            if self.fast_grid_valid {
                                if let Some(cell) = self.fast_grid.get_mut(tpos) {
                                    *cell = cell.with_b1(now_locked);
                                }
                            }
                            trace_sim!(self, 
                                5,
                                tpos,
                                "repeater_lock",
                                format!("locked={}", now_locked),
                                cause_opt.into_iter().collect(),
                            );
                            newly_changed.push(tpos);
                        }
                        if !now_locked {
                            let want = diode_rear_signal_fast(
                                self.fast_view(),
                                tpos,
                                facing,
                                &self.dust_graph.pointing_masks,
                            ) > 0;
                            if want != powered {
                                let front_cell = self.fast_view().cell(tpos.offset(facing));
                                let front_tag = front_cell.tag();
                                // Exact Mojang `DiodeBlock.shouldPrioritize`: `-3` only when front is a diode facing a DIFFERENT direction!
                                let should_prioritize = (front_tag == FC_REPEATER || front_tag == FC_COMPARATOR)
                                    && front_cell.dir() != facing;
                                let prio = if should_prioritize {
                                    -3
                                } else if !want {
                                    -2
                                } else {
                                    -1
                                };
                                self.schedule_tick_caused(
                                    tpos,
                                    TickKind::Repeater,
                                    (delay as u64) * 2,
                                    prio,
                                    cause_opt,
                                );
                            }
                        }
                    }
                    ReactiveSnap::Comparator(facing, mode, output) => {
                        let desired = comparator_desired_output_fast(
                            self.fast_view(),
                            Some(&self.inventories),
                            Some(&self.entities),
                            (self.entity_presence_mask & EPM_MINECART) != 0,
                            (self.entity_presence_mask & EPM_ITEM_FRAME) != 0,
                            &self.dust_graph.pointing_masks,
                            tpos,
                            facing,
                            mode,
                        );
                        if desired != output {
                            let front_cell = self.fast_view().cell(tpos.offset(facing));
                            let front_tag = front_cell.tag();
                            // Exact Mojang `DiodeBlock.shouldPrioritize`: priority bump ONLY when front is a diode facing a DIFFERENT direction!
                            let into_diode = (front_tag == FC_REPEATER || front_tag == FC_COMPARATOR)
                                && front_cell.dir() != facing;
                            // `HIGH` into a diode, else `NORMAL`: an observer's pulse, which ends first, often goes unnoticed.
                            let prio = if into_diode { -1 } else { 0 };
                            self.schedule_tick_caused(tpos, TickKind::Comparator, 2, prio, cause_opt);
                        }
                    }
                    ReactiveSnap::Crafter => {
                        let now_pow = component_power_fast(self.fast_view(), tpos, None, &self.dust_graph.pointing_masks) > 0;
                        let was_pow = self.crafter_powered.contains(&tpos);
                        if now_pow && !was_pow {
                            self.crafter_powered.insert(tpos);
                            self.note_dirty_before(tpos);
                            if let Some(Block::Custom { id, props, .. }) = self.blocks.get_mut(&tpos) {
                                if id == "crafter" {
                                    props.insert("triggered".into(), "true".into());
                                }
                            }
                            self.sync_fast_cell_at(tpos);
                            self.schedule_tick_caused(tpos, TickKind::CrafterFire, 4, 0, cause_opt);
                            newly_changed.push(tpos);
                        } else if !now_pow && was_pow {
                            self.crafter_powered.remove(&tpos);
                            self.note_dirty_before(tpos);
                            if let Some(Block::Custom { id, props, .. }) = self.blocks.get_mut(&tpos) {
                                if id == "crafter" {
                                    props.insert("triggered".into(), "false".into());
                                }
                            }
                            self.sync_fast_cell_at(tpos);
                            newly_changed.push(tpos);
                        }
                    }
                    ReactiveSnap::Torch(attached, lit) => {
                        // Vanilla Java rapid-fire burnout clock recovery: if a burned-out torch receives a block update
                        // after the 60-GT window drops below 8 toggles, it recovers immediately!
                        if self.burned_out_torches.contains(&tpos) {
                            let can_recover = self
                                .torch_toggles
                                .get_mut(&tpos)
                                .map(|hist| {
                                    while let Some(&old_gt) = hist.front() {
                                        if self.gt.saturating_sub(old_gt) > 60 {
                                            hist.pop_front();
                                        } else {
                                            break;
                                        }
                                    }
                                    hist.len() < 8
                                })
                                .unwrap_or(true);
                            if can_recover {
                                self.burned_out_torches.remove(&tpos);
                            }
                        }
                        if !self.burned_out_torches.contains(&tpos) {
                            let sup_pow = torch_support_powered_fast(
                                self.fast_view(),
                                tpos,
                                attached,
                                &self.dust_graph.pointing_masks,
                            );
                            if lit == sup_pow {
                                self.schedule_tick_caused(tpos, TickKind::Torch, 2, 0, cause_opt);
                            }
                        }
                    }
                    ReactiveSnap::Dropper(triggered) => {
                        let now_pow = if !triggered && !allow_bud_qc {
                            component_power_fast(self.fast_view(), tpos, None, &self.dust_graph.pointing_masks) > 0
                                || (is_powered_with_qc_fast(self.fast_view(), tpos, None, &self.dust_graph.pointing_masks) && self.lit_at_start_near(tpos))
                        } else {
                            is_powered_with_qc_fast(self.fast_view(), tpos, None, &self.dust_graph.pointing_masks)
                        };
                        if now_pow && !triggered {
                            self.note_dirty_before(tpos);
                            if let Some(Block::Dropper { triggered: tr, .. }) =
                                self.blocks.get_mut(&tpos)
                            {
                                *tr = true;
                            }
                            if self.fast_grid_valid {
                                if let Some(cell) = self.fast_grid.get_mut(tpos) {
                                    *cell = cell.with_b0(true);
                                }
                            }
                            self.schedule_tick_caused(tpos, TickKind::DropperFire, 4, 0, cause_opt);
                            newly_changed.push(tpos);
                        } else if !now_pow && triggered {
                            self.note_dirty_before(tpos);
                            if let Some(Block::Dropper { triggered: tr, .. }) =
                                self.blocks.get_mut(&tpos)
                            {
                                *tr = false;
                            }
                            if self.fast_grid_valid {
                                if let Some(cell) = self.fast_grid.get_mut(tpos) {
                                    *cell = cell.with_b0(false);
                                }
                            }
                            newly_changed.push(tpos);
                        }
                    }
                    ReactiveSnap::Dispenser(triggered) => {
                        let now_pow = if !triggered && !allow_bud_qc {
                            component_power_fast(self.fast_view(), tpos, None, &self.dust_graph.pointing_masks) > 0
                                || (is_powered_with_qc_fast(self.fast_view(), tpos, None, &self.dust_graph.pointing_masks) && self.lit_at_start_near(tpos))
                        } else {
                            is_powered_with_qc_fast(self.fast_view(), tpos, None, &self.dust_graph.pointing_masks)
                        };
                        if now_pow && !triggered {
                            self.note_dirty_before(tpos);
                            if let Some(Block::Dispenser { triggered: tr, .. }) =
                                self.blocks.get_mut(&tpos)
                            {
                                *tr = true;
                            }
                            if self.fast_grid_valid {
                                if let Some(cell) = self.fast_grid.get_mut(tpos) {
                                    *cell = cell.with_b0(true);
                                }
                            }
                            self.schedule_tick_caused(tpos, TickKind::DispenserFire, 4, 0, cause_opt);
                            newly_changed.push(tpos);
                        } else if !now_pow && triggered {
                            self.note_dirty_before(tpos);
                            if let Some(Block::Dispenser { triggered: tr, .. }) =
                                self.blocks.get_mut(&tpos)
                            {
                                *tr = false;
                            }
                            if self.fast_grid_valid {
                                if let Some(cell) = self.fast_grid.get_mut(tpos) {
                                    *cell = cell.with_b0(false);
                                }
                            }
                            newly_changed.push(tpos);
                        }
                    }
                    ReactiveSnap::Piston(facing, extended) => {
                        let want = if !extended && !allow_bud_qc {
                            component_power_fast(self.fast_view(), tpos, Some(facing), &self.dust_graph.pointing_masks) > 0
                                || (is_powered_with_qc_fast(self.fast_view(), tpos, Some(facing), &self.dust_graph.pointing_masks) && self.lit_at_start_near(tpos))
                        } else {
                            is_powered_with_qc_fast(self.fast_view(), tpos, Some(facing), &self.dust_graph.pointing_masks)
                        };
                        if want && !extended {
                            self.queue_block_event_caused(BlockEvent::PistonExtend(tpos), cause_opt);
                        } else if !want && extended && self.pushing_piston != Some(tpos) {
                            self.queue_block_event_caused(BlockEvent::PistonRetract(tpos), cause_opt);
                        }
                    }
                    ReactiveSnap::Other => {}
                }
            }
            self.scratch.sorted_targets_idx = sorted_targets_idx;
            if newly_changed.is_empty() && !self.dust_graph_dirty && !self.rail_cache_dirty {
                break;
            }
        }

        newly_changed.clear();
        dust_changed.clear();
        self.newly_changed_buf = newly_changed;
        self.dust_changed_buf = dust_changed;

        for i in 0..pending_vibs.len() {
            let (vp, freq) = pending_vibs[i];
            self.emit_vibration(vp, freq);
        }
        pending_vibs.clear();
        self.pending_vibs_buf = pending_vibs;
    }

    /// Execute a vanilla Java 1.21+ Mace Smash attack from `attacker_id` onto `target_id`!
    /// Computes exact fall-distance curve + Density I–V + Breach I–IV armor bypass,
    /// applies 3.5-block smash AoE knockback, and triggers Wind Burst I–III vertical relaunch
    /// with `wind_launch_y` altitude-protected fall-damage reset!
    pub fn mace_smash_attack(
        &mut self,
        attacker_id: u32,
        target_id: u32,
        density_level: u8,
        breach_level: u8,
        wind_burst_level: u8,
    ) -> Result<f64, String> {
        let ai = self
            .entities
            .iter()
            .position(|e| e.alive && e.id == attacker_id)
            .ok_or("attacker entity not found")?;
        let ti = self
            .entities
            .iter()
            .position(|e| e.alive && e.id == target_id)
            .ok_or("target entity not found")?;
        let fall_dist = match self.entities[ai].kind {
            EntityKind::Mob { fall_distance, .. } => fall_distance as f64,
            _ => self
                .entity_meta
                .get(&attacker_id)
                .map(|m| m.fall_distance as f64)
                .unwrap_or(0.0),
        };
        let is_smash = fall_dist > 1.5;
        let is_critical =
            fall_dist > 0.0 && !self.entities[ai].on_ground && self.entities[ai].vel[1] < 0.0;
        let (armor, toughness, protection_points) = self
            .entity_meta
            .get(&target_id)
            .map(|m| (m.armor as f64, m.armor_toughness as f64, m.protection_points))
            .unwrap_or((0.0, 0.0, 0));
        let final_dmg = crate::physics::mace_full_damage(
            fall_dist,
            density_level,
            breach_level,
            is_critical,
            armor,
            toughness,
            protection_points,
        );

        let target_pos = self.entities[ti].pos;
        if let EntityKind::Mob {
            health,
            hurt_cooldown,
            ..
        } = &mut self.entities[ti].kind
        {
            *health -= final_dmg as f32;
            *hurt_cooldown = 10;
        }

        if is_smash {
            // Reset attacker fall distance & downward velocity on smash hit!
            if let EntityKind::Mob { fall_distance, .. } = &mut self.entities[ai].kind {
                *fall_distance = 0.0;
            }
            self.entities[ai].vel[1] = self.entities[ai].vel[1].max(0.0);

            // 3.5-block radius Smash AoE knockback around target!
            for idx in 0..self.entities.len() {
                if idx == ai || idx == ti || !self.entities[idx].alive {
                    continue;
                }
                let dx = self.entities[idx].pos[0] - target_pos[0];
                let dy = self.entities[idx].pos[1] - target_pos[1];
                let dz = self.entities[idx].pos[2] - target_pos[2];
                let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                if dist > 1e-4 && dist <= 3.5 {
                    let mult = if fall_dist > 5.0 { 2.0 } else { 1.0 };
                    let push = (3.5 - dist) * 0.7 * mult * 0.25;
                    self.entities[idx].vel[0] += (dx / dist) * push;
                    self.entities[idx].vel[1] += 0.7;
                    self.entities[idx].vel[2] += (dz / dist) * push;
                    self.entities[idx].on_ground = false;
                }
            }

            // Wind Burst I–III aerial relaunch + altitude-protected fall-damage reset!
            if wind_burst_level > 0 {
                let vy = wind_burst_relaunch_vy(wind_burst_level);
                self.entities[ai].vel[1] = vy;
                self.entities[ai].on_ground = false;
                self.entity_meta_flags |= EM_HAS_STATUS;
                let meta = self.entity_meta.entry(attacker_id).or_default();
                meta.wind_launch_y = Some(self.entities[ai].pos[1]);
            }
        }
        Ok(final_dmg)
    }

    // ============================================================================
    // Wave 11 Parity Mechanics: Big Dripleaf, Sculk Catalyst, Beacon/Conduit,
    // Note Block Tuning, Furnace Minecart Fueling, and Trial Spawner / Vault!
    // ============================================================================

    /// Mutate `big_dripleaf` tilt (`none | unstable | partial | full`), updating collision flags & FastGrid!
    fn set_big_dripleaf_tilt(&mut self, pos: Pos, tilt: &str, changed: &mut Vec<Pos>) {
        self.note_dirty_before(pos);
        let mut updated = false;
        if let Some(Block::Custom { id, props, flags }) = self.blocks.get_mut(&pos) {
            if id == "big_dripleaf" {
                let prev = props.get("tilt").map(String::as_str).unwrap_or("none");
                if prev != tilt {
                    props.insert("tilt".into(), tilt.into());
                    *flags = if tilt == "full" {
                        MC_FLAG_TRANSPARENT | MC_FLAG_WATER_BREAK
                    } else {
                        MC_FLAG_TRANSPARENT | MC_FLAG_COLLIDABLE | MC_FLAG_WATER_BREAK
                    };
                    updated = true;
                }
            }
        }
        if updated {
            self.sync_fast_cell_at(pos);
            changed.push(pos);
        }
    }

    /// Trigger a `sculk_catalyst` XP bloom (sets `bloom=true`, schedules exact 8-GT `PULSE_TICKS` reset, spawns charge cursor!).
    fn trigger_sculk_catalyst(&mut self, cat_pos: Pos, death_pos: Pos, xp: u16, changed: &mut Vec<Pos>) {
        self.note_dirty_before(cat_pos);
        if let Some(Block::Custom { id, props, .. }) = self.blocks.get_mut(&cat_pos) {
            if id == "sculk_catalyst" {
                props.insert("bloom".into(), "true".into());
            }
        }
        self.sync_fast_cell_at(cat_pos);
        self.schedule_tick(cat_pos, TickKind::SculkCatalystReset, 8, 0);
        changed.push(cat_pos);
        self.sculk_cursors.push(SculkChargeCursor {
            pos: death_pos,
            catalyst: cat_pos,
            charge: xp.min(1000),
            decay_delay: 1,
        });
    }

    #[inline]
    fn is_sculk_replaceable(blk: &Block) -> bool {
        match blk {
            Block::Solid { material } => matches!(
                material,
                Material::Stone
                    | Material::Deepslate
                    | Material::Dirt
                    | Material::GrassBlock
                    | Material::SoulSand
                    | Material::SmoothStone
                    | Material::Cobblestone
            ),
            Block::Falling { kind: GravityKind::Sand | GravityKind::RedSand | GravityKind::Gravel } => true,
            Block::Custom { id, .. } => matches!(
                id.as_str(),
                "stone"
                    | "deepslate"
                    | "granite"
                    | "diorite"
                    | "andesite"
                    | "tuff"
                    | "calcite"
                    | "dirt"
                    | "grass_block"
                    | "coarse_dirt"
                    | "mud"
                    | "netherrack"
                    | "soul_sand"
                    | "soul_soil"
                    | "sand"
                    | "red_sand"
                    | "gravel"
                    | "clay"
                    | "end_stone"
                    | "terracotta"
            ) || id.ends_with("_terracotta"),
            _ => false,
        }
    }

    /// Deterministic Mojang `SculkSpreader`: spreads XP charge across `#sculk_replaceable`, obeys the exact
    /// 4.0-block no-growth ring around the catalyst, and grows `sculk_sensor` (10/11) or `sculk_shrieker[can_summon=false]` (1/11)!
    fn step_sculk_cursors(&mut self, changed: &mut Vec<Pos>) {
        let mut cursors = std::mem::take(&mut self.sculk_cursors);
        let mut next_cursors = Vec::with_capacity(cursors.len());
        for mut cur in cursors.drain(..) {
            if cur.charge == 0 {
                continue;
            }
            // Search 3x3x3 around cursor for an exposed `#sculk_replaceable` block (preferring outward from catalyst!)
            let mut best_rep: Option<(i32, Pos)> = None;
            let mut best_walk: Option<(i32, Pos)> = None;
            let cur_dist2 = (cur.pos.x - cur.catalyst.x).pow(2)
                + (cur.pos.y - cur.catalyst.y).pow(2)
                + (cur.pos.z - cur.catalyst.z).pow(2);
            for dy in -1..=1i32 {
                for dx in -1..=1i32 {
                    for dz in -1..=1i32 {
                        let cand = cur.pos.add(dx, dy, dz);
                        let blk = get_block(&self.blocks, cand);
                        let exposed = Dir::ALL.iter().any(|&d| !get_block(&self.blocks, cand.offset(d)).is_collidable());
                        if !exposed {
                            continue;
                        }
                        let d2 = (cand.x - cur.catalyst.x).pow(2)
                            + (cand.y - cur.catalyst.y).pow(2)
                            + (cand.z - cur.catalyst.z).pow(2);
                        if Self::is_sculk_replaceable(blk) {
                            // Prefer nearest un-converted block so conversion forms a contiguous outward patch
                            let score = (dx.abs() + dy.abs() + dz.abs()) * 4 + (d2 - cur_dist2).abs();
                            if best_rep.map(|(bs, _)| score < bs).unwrap_or(true) {
                                best_rep = Some((score, cand));
                            }
                        } else if matches!(blk, Block::Custom { id, .. } if id == "sculk") && d2 > cur_dist2 {
                            if best_walk.map(|(bd, _)| d2 > bd).unwrap_or(true) {
                                best_walk = Some((d2, cand));
                            }
                        }
                    }
                }
            }
            if let Some((_, target)) = best_rep {
                self.set_block_sync(target, Block::custom("sculk", BTreeMap::new()));
                changed.push(target);
                cur.charge = cur.charge.saturating_sub(1);
                cur.pos = target;
                // Check growth strictly OUTSIDE the 4.0-block no-growth ring around the catalyst!
                let dx = (target.x - cur.catalyst.x) as f64;
                let dy = (target.y - cur.catalyst.y) as f64;
                let dz = (target.z - cur.catalyst.z) as f64;
                let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                let above = target.offset(Dir::Up);
                if dist > 4.0 && cur.charge >= 5 && get_block(&self.blocks, above).is_air() {
                    let r = self.next_rand_u64();
                    // Vanilla ~1/11 growth chance (guaranteed on deterministic high-charge bloom once outside ring!)
                    if r % 11 == 0 || (cur.charge >= 15 && dist >= 4.5 && r % 3 == 0) {
                        let r2 = self.next_rand_u64();
                        if cur.charge >= 10 && r2 % 11 == 0 {
                            let mut sp = BTreeMap::new();
                            sp.insert("can_summon".into(), "false".into());
                            sp.insert("shrieking".into(), "false".into());
                            self.set_block_sync(above, Block::custom("sculk_shrieker", sp));
                            self.has_sculk_sensors = true;
                            cur.charge = cur.charge.saturating_sub(10);
                        } else {
                            self.set_block_sync(
                                above,
                                Block::SculkSensor {
                                    calibrated: false,
                                    facing: Dir::North,
                                    power: 0,
                                    frequency: 0,
                                    cooldown: 0,
                                },
                            );
                            self.has_sculk_sensors = true;
                            cur.charge = cur.charge.saturating_sub(5);
                        }
                        changed.push(above);
                    }
                }
            } else if let Some((_, walk_p)) = best_walk {
                cur.pos = walk_p;
                cur.charge = cur.charge.saturating_sub(1);
            } else {
                cur.charge = cur.charge.saturating_sub(1);
            }
            if cur.charge > 0 {
                next_cursors.push(cur);
            }
        }
        self.sculk_cursors = next_cursors;
    }

    /// Tick active status effects + 80-GT Beacon pyramid aura + 40-GT Conduit aura & 42-frame hostile attack!
    fn tick_beacons_and_conduits(&mut self) {
        let refresh_effect = |effects: &mut Vec<ActiveEffect>, kind: &str, amp: u8, dur: u32| {
            if let Some(ex) = effects.iter_mut().find(|e| e.kind == kind) {
                if amp > ex.amplifier || (amp == ex.amplifier && dur > ex.ticks_left) {
                    ex.amplifier = amp;
                    ex.ticks_left = dur;
                }
            } else {
                effects.push(ActiveEffect {
                    kind: kind.to_string(),
                    amplifier: amp,
                    ticks_left: dur,
                });
            }
        };

        if self.has_beacons && self.rules.has_beacon && self.gt % 80 == 0 {
            let checks = analyze_beacons(&self.blocks, self.version);
            for bc in checks {
                if bc.level == 0 || !bc.beam_clear {
                    continue;
                }
                let in_range = match self.environment.player_pos {
                    Some(pp) => {
                        let r = bc.range as f64;
                        (pp[0] - (bc.pos.x as f64 + 0.5)).abs() <= r
                            && (pp[2] - (bc.pos.z as f64 + 0.5)).abs() <= r
                            && pp[1] >= (bc.pos.y as f64) - r
                    }
                    None => true,
                };
                if !in_range {
                    continue;
                }
                let (primary, secondary) = match self.blocks.get(&bc.pos) {
                    Some(Block::Custom { props, .. }) => (
                        props.get("primary").map(String::as_str).unwrap_or("haste").to_string(),
                        props.get("secondary").map(String::as_str).map(String::from),
                    ),
                    _ => ("haste".to_string(), None),
                };
                let dur = bc.effect_duration_gt;
                if bc.level == 4 {
                    match secondary.as_deref() {
                        Some("regeneration") => {
                            refresh_effect(&mut self.active_effects, &primary, 0, dur);
                            refresh_effect(&mut self.active_effects, "regeneration", 0, dur);
                        }
                        Some(sec) if sec == primary => {
                            refresh_effect(&mut self.active_effects, &primary, 1, dur);
                        }
                        Some(sec) => {
                            refresh_effect(&mut self.active_effects, &primary, 0, dur);
                            refresh_effect(&mut self.active_effects, sec, 0, dur);
                        }
                        None => {
                            // Default Level-4 vanilla Haste II!
                            refresh_effect(&mut self.active_effects, &primary, 1, dur);
                        }
                    }
                } else {
                    refresh_effect(&mut self.active_effects, &primary, 0, dur);
                }
            }
        }

        if self.has_conduits && self.rules.has_conduit && self.gt % 40 == 0 {
            let checks = analyze_conduits(&self.blocks, &self.waterlogged, self.version);
            for cd in checks {
                if !cd.active {
                    continue;
                }
                // Conduit Power only reaches players who are in water or rain. Distances count from block to block.
                let in_range = match self.environment.player_pos {
                    Some(pp) => {
                        let cell = Pos::new(pp[0].floor() as i32, pp[1].floor() as i32, pp[2].floor() as i32);
                        block_dist2(cell, cd.pos) < (cd.range as i64).pow(2) && self.is_wet_at(cell)
                    }
                    None => true,
                };
                if in_range {
                    refresh_effect(&mut self.active_effects, "conduit_power", 0, 260);
                }
                let target = if cd.attacks_hostiles { self.conduit_target(cd.pos) } else { None };
                self.conduit_targets.retain(|&(p, _)| p != cd.pos);
                let Some(ti) = target else { continue };
                let id = self.entities[ti].id;
                self.conduit_targets.push((cd.pos, id));
                if let EntityKind::Mob { health, hurt_cooldown, .. } = &mut self.entities[ti].kind {
                    if *hurt_cooldown == 0 {
                        *health -= 4.0;
                        *hurt_cooldown = 10;
                    }
                    if *health <= 0.0 {
                        // Settle the death now, without player-kill credit.
                        self.damage_mob_with_weapon(id, 0.0, false);
                    }
                }
            }
        }

        // Elder Guardian 50-block Mining Fatigue III (`amplifier = 2`, `6000 GT`) curse aura!
        if self.gt == 1 || self.gt % 1200 == 0 {
            let elder_in_range = self.entities.iter().any(|e| {
                if !e.alive || !matches!(e.kind, EntityKind::Mob { mob_type: MobKind::ElderGuardian, .. }) {
                    return false;
                }
                match self.environment.player_pos {
                    Some(pp) => {
                        let dx = pp[0] - e.pos[0];
                        let dy = pp[1] - e.pos[1];
                        let dz = pp[2] - e.pos[2];
                        dx * dx + dy * dy + dz * dz <= 2500.0
                    }
                    None => true,
                }
            });
            if elder_in_range {
                refresh_effect(&mut self.active_effects, "mining_fatigue", 2, 6000);
            }
        }

        // Players tick after beacons and conduits, so a fresh effect has already lost a tick when this one ends.
        for eff in &mut self.active_effects {
            eff.ticks_left = eff.ticks_left.saturating_sub(1);
        }
        self.active_effects.retain(|e| e.ticks_left > 0);
    }

    /// Who a full conduit hits now: the mob it locked on to while that one is within 8 blocks, or else a random hostile
    /// mob in water or rain in the box 8 blocks around it. After losing its mob it pauses for one beat.
    fn conduit_target(&mut self, pos: Pos) -> Option<usize> {
        if let Some(&(_, id)) = self.conduit_targets.iter().find(|&&(p, _)| p == pos) {
            let held = self.entities.iter().position(|e| e.alive && e.id == id);
            return held.filter(|&i| block_dist2(self.entities[i].block_pos(), pos) < 64);
        }
        let in_box = |e: &Entity| {
            let half = e.half_width();
            let overlaps = |at: f64, below: f64, above: f64, c: i32| at + above > c as f64 - 8.0 && at - below < c as f64 + 9.0;
            overlaps(e.pos[0], half, half, pos.x) && overlaps(e.pos[1], 0.0, e.height(), pos.y) && overlaps(e.pos[2], half, half, pos.z)
        };
        let near: Vec<usize> = (0..self.entities.len())
            .filter(|&i| {
                let e = &self.entities[i];
                e.alive
                    && e.mob_kind().is_some_and(|k| k.is_hostile_for_conduit())
                    && in_box(e)
                    && self.is_wet_at(e.block_pos())
            })
            .collect();
        if near.len() < 2 {
            return near.first().copied();
        }
        Some(near[(splitmix64(&mut self.world_rng_state) % near.len() as u64) as usize])
    }

    /// Java 1.21 Trial Spawner state machine (`waiting_for_players -> active -> waiting_for_reward_ejection -> ejecting_reward -> cooldown`)
    /// with multi-player `additional_players` scaling (`total = base + 2*extra`, `simultaneous = 2 + extra`),
    /// automatic `trial_omen` ominous upgrade, armored ominous mobs, and periodic overhead ominous projectile hazards!
    fn tick_trial_spawners(&mut self, changed: &mut Vec<Pos>) {
        let has_trial_omen = self.active_effects.iter().any(|ef| ef.kind == "trial_omen" && ef.ticks_left > 0);
        let spawners: Vec<(Pos, bool, u8, u8, String)> = self
            .blocks
            .iter()
            .filter_map(|(&p, b)| {
                if let Block::Custom { id, props, .. } = b {
                    if id == "trial_spawner" {
                        let om = props.get("ominous").map(String::as_str) == Some("true");
                        let total = props
                            .get("total_mobs")
                            .and_then(|s| s.parse::<u8>().ok())
                            .unwrap_or(6)
                            .clamp(1, 16);
                        let extra = props
                            .get("additional_players")
                            .and_then(|s| s.parse::<u8>().ok())
                            .unwrap_or(0)
                            .min(16);
                        let mob = props.get("mob").cloned().unwrap_or_else(|| "zombie".to_string());
                        return Some((p, om, total, extra, mob));
                    }
                }
                None
            })
            .collect();
        for (sp_pos, mut ominous, base_total_mobs, extra_players, mob_name) in spawners {
            let player_near = match self.environment.player_pos {
                Some(pp) => {
                    let dx = pp[0] - (sp_pos.x as f64 + 0.5);
                    let dy = pp[1] - (sp_pos.y as f64 + 0.5);
                    let dz = pp[2] - (sp_pos.z as f64 + 0.5);
                    dx * dx + dy * dy + dz * dz <= 196.0
                }
                None => false,
            };
            let mut flipped_ominous = false;
            if player_near && has_trial_omen && !ominous {
                ominous = true;
                flipped_ominous = true;
            }
            let total_mobs = (base_total_mobs as usize + 2 * (extra_players as usize)).min(32) as u8;
            let simultaneous_cap = 2 + (extra_players as usize);

            let rt = self.trial_spawner_state.entry(sp_pos).or_insert_with(|| TrialSpawnerRuntime {
                state: 0,
                timer: 0,
                spawned_total: 0,
                active_mob_ids: Vec::new(),
                rewards_left: 0,
                ominous,
            });
            // Ominous upgrade immediately skips cooldown (exact Mojang 1.21 Trial Omen behavior!)
            if ominous && !rt.ominous {
                rt.ominous = true;
                if rt.state == 4 {
                    rt.state = 0;
                    rt.timer = 0;
                }
            }
            let prev_state = rt.state;
            let is_om = rt.ominous;
            let mut spawn_mob = false;
            let mut spawn_hazard = false;
            let mut eject_item: Option<&'static str> = None;
            match rt.state {
                0 => {
                    if player_near {
                        rt.state = 1;
                        rt.timer = 0;
                        rt.spawned_total = 0;
                        rt.active_mob_ids.clear();
                    }
                }
                1 => {
                    rt.active_mob_ids.retain(|id| self.entities.iter().any(|e| e.alive && e.id == *id));
                    if is_om && self.gt > 0 && self.gt % 160 == 0 {
                        spawn_hazard = true;
                    }
                    if rt.spawned_total < total_mobs && rt.active_mob_ids.len() < simultaneous_cap {
                        if rt.timer == 0 {
                            spawn_mob = true;
                            rt.timer = 40;
                        } else {
                            rt.timer -= 1;
                        }
                    } else if rt.spawned_total >= total_mobs && rt.active_mob_ids.is_empty() {
                        rt.state = 2;
                        rt.timer = 40;
                    }
                }
                2 => {
                    if rt.timer > 0 {
                        rt.timer -= 1;
                    }
                    if rt.timer == 0 {
                        rt.state = 3;
                        rt.rewards_left = 2;
                        rt.timer = 20;
                    }
                }
                3 => {
                    if rt.timer > 0 {
                        rt.timer -= 1;
                    }
                    if rt.timer == 0 {
                        if rt.rewards_left > 0 {
                            eject_item = Some(if rt.rewards_left == 2 {
                                if rt.ominous { "ominous_trial_key" } else { "trial_key" }
                            } else {
                                "emerald"
                            });
                            rt.rewards_left -= 1;
                            rt.timer = 20;
                        }
                        if rt.rewards_left == 0 {
                            rt.state = 4;
                            rt.timer = 36_000;
                        }
                    }
                }
                _ => {
                    if rt.timer > 0 {
                        rt.timer -= 1;
                    } else {
                        rt.state = 0;
                    }
                }
            }
            let new_state = rt.state;
            if spawn_mob {
                let mk = MobKind::from_str(&mob_name).unwrap_or(MobKind::Zombie);
                let eid = self.next_entity_id;
                self.next_entity_id += 1;
                self.entities.push(Entity::new_mob(
                    eid,
                    [sp_pos.x as f64 + 0.5, sp_pos.y as f64 + 1.05, sp_pos.z as f64 + 0.5],
                    [0.0, 0.0, 0.0],
                    mk,
                ));
                if is_om {
                    let meta = self.entity_meta.entry(eid).or_default();
                    meta.armor = meta.armor.max(10.0);
                }
                if let Some(rt2) = self.trial_spawner_state.get_mut(&sp_pos) {
                    rt2.active_mob_ids.push(eid);
                    rt2.spawned_total += 1;
                }
            }
            if spawn_hazard {
                let hid = self.next_entity_id;
                self.next_entity_id += 1;
                self.entities.push(Entity {
                    id: hid,
                    pos: [sp_pos.x as f64 + 0.5, sp_pos.y as f64 + 3.0, sp_pos.z as f64 + 0.5],
                    vel: [0.0, -0.35, 0.0],
                    kind: EntityKind::Projectile { kind: ProjectileKind::WindCharge, stuck: false },
                    age: 0,
                    on_ground: false,
                    alive: true,
                });
            }
            if let Some(item_name) = eject_item {
                let iid = self.next_entity_id;
                self.next_entity_id += 1;
                self.entities.push(Entity {
                    id: iid,
                    pos: [sp_pos.x as f64 + 0.5, sp_pos.y as f64 + 1.15, sp_pos.z as f64 + 0.5],
                    vel: [0.0, 0.25, 0.0],
                    kind: EntityKind::Item {
                        name: item_name.into(),
                        count: 1,
                    },
                    age: 0,
                    on_ground: false,
                    alive: true,
                });
                self.entity_presence_mask |= EPM_ITEM;
            }
            if new_state != prev_state || flipped_ominous {
                let state_str = match new_state {
                    0 => "waiting_for_players",
                    1 => "active",
                    2 => "waiting_for_reward_ejection",
                    3 => "ejecting_reward",
                    _ => "cooldown",
                };
                self.note_dirty_before(sp_pos);
                if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&sp_pos) {
                    props.insert("trial_spawner_state".into(), state_str.into());
                    if flipped_ominous {
                        props.insert("ominous".into(), "true".into());
                    }
                }
                self.sync_fast_cell_at(sp_pos);
                changed.push(sp_pos);
            }
        }
    }

    /// Java 1.21 Vault state machine:
    /// - 4.0/4.5-block `player_pos` proximity hysteresis `inactive <-> active` (fires Observers!)
    /// - 20-GT `"unlocking"` -> `"ejecting"` (1 item every 20 GT × 4 items = 80 GT) -> `"inactive"`!
    fn tick_vaults(&mut self, changed: &mut Vec<Pos>) {
        let vaults: Vec<(Pos, String)> = self
            .blocks
            .iter()
            .filter_map(|(&p, b)| match b {
                Block::Custom { id, props, .. } if id == "vault" => Some((
                    p,
                    props.get("vault_state").cloned().unwrap_or_else(|| "inactive".into()),
                )),
                _ => None,
            })
            .collect();
        for (vpos, cur_state_str) in vaults {
            let init_code = match cur_state_str.as_str() {
                "active" => 1,
                "unlocking" => 2,
                "ejecting" => 3,
                _ => 0,
            };
            let rt = self.vault_state.entry(vpos).or_insert_with(|| VaultRuntime {
                state: init_code,
                timer: 0,
                loot_queue: Vec::new(),
            });
            let prev = rt.state;
            let mut eject_item: Option<&'static str> = None;
            match rt.state {
                2 => {
                    if rt.timer > 0 {
                        rt.timer -= 1;
                    }
                    if rt.timer == 0 {
                        rt.state = 3;
                        rt.timer = 1;
                    }
                }
                3 => {
                    if rt.timer > 0 {
                        rt.timer -= 1;
                    }
                    if rt.timer == 0 {
                        if !rt.loot_queue.is_empty() {
                            eject_item = Some(rt.loot_queue.remove(0));
                            rt.timer = 20;
                        } else {
                            rt.state = 0;
                        }
                    }
                }
                _ => {
                    let already_rewarded = self
                        .vault_rewarded
                        .get(&vpos)
                        .map(|v| !v.is_empty())
                        .unwrap_or(false);
                    if let Some(pp) = self.environment.player_pos {
                        let dx = pp[0] - (vpos.x as f64 + 0.5);
                        let dy = pp[1] - (vpos.y as f64 + 0.5);
                        let dz = pp[2] - (vpos.z as f64 + 0.5);
                        let d2 = dx * dx + dy * dy + dz * dz;
                        if rt.state == 0 && !already_rewarded && d2 <= 16.0 {
                            rt.state = 1;
                        } else if rt.state == 1 && (already_rewarded || d2 > 20.25) {
                            rt.state = 0;
                        }
                    } else if rt.state == 1 {
                        rt.state = 0;
                    }
                }
            }
            let next_st = rt.state;
            if let Some(it) = eject_item {
                let iid = self.next_entity_id;
                self.next_entity_id += 1;
                self.entities.push(Entity {
                    id: iid,
                    pos: [vpos.x as f64 + 0.5, vpos.y as f64 + 1.15, vpos.z as f64 + 0.5],
                    vel: [0.0, 0.22, 0.0],
                    kind: EntityKind::Item { name: it.into(), count: 1 },
                    age: 0,
                    on_ground: false,
                    alive: true,
                });
                self.entity_presence_mask |= EPM_ITEM;
            }
            if next_st != prev {
                let s = match next_st {
                    1 => "active",
                    2 => "unlocking",
                    3 => "ejecting",
                    _ => "inactive",
                };
                self.note_dirty_before(vpos);
                if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&vpos) {
                    props.insert("vault_state".into(), s.into());
                }
                self.sync_fast_cell_at(vpos);
                changed.push(vpos);
            }
        }
    }

    /// Java 1.21.4 Pale Garden runtime:
    /// - `creaking_heart`: validates axis-aligned `pale_oak_log`/`pale_oak_wood` sandwich (`uprooted`/`dormant`/`awake`),
    ///   spawns/despawns linked `MobKind::Creaking` at Overworld night/thunder, and live-updates `creaking_distance` for Comparators!
    /// - `closed_eyeblossom` <-> `open_eyeblossom`: Overworld day/night toggling + 3-block chain reaction (fires Observers!).
    fn tick_pale_garden(&mut self, changed: &mut Vec<Pos>, inv_changed: &mut Vec<Pos>) {
        let tod = self.world_time % 24000;
        let is_night = self.environment.dimension == Dimension::Overworld
            && ((tod >= 12000 && tod <= 23541) || self.environment.weather == Weather::Thunder);

        let hearts: Vec<(Pos, String, String, u8)> = self
            .blocks
            .iter()
            .filter_map(|(&p, b)| match b {
                Block::Custom { id, props, .. } if id == "creaking_heart" => Some((
                    p,
                    props.get("axis").cloned().unwrap_or_else(|| "y".into()),
                    props.get("creaking_heart_state").cloned().unwrap_or_else(|| "uprooted".into()),
                    props.get("creaking_distance").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0),
                )),
                _ => None,
            })
            .collect();

        for (hpos, axis, cur_state, cur_dist) in hearts {
            let (d1, d2) = match axis.as_str() {
                "x" => (Dir::East, Dir::West),
                "z" => (Dir::North, Dir::South),
                _ => (Dir::Up, Dir::Down),
            };
            let is_pale_log = |p: Pos| match get_block(&self.blocks, p) {
                Block::Custom { id, props, .. } if id == "pale_oak_log" || id == "pale_oak_wood" => {
                    props.get("axis").map(|a| a == &axis).unwrap_or(true)
                }
                _ => false,
            };
            let sandwiched = is_pale_log(hpos.offset(d1)) && is_pale_log(hpos.offset(d2));
            let want_state = if !sandwiched {
                "uprooted"
            } else if is_night {
                "awake"
            } else {
                "dormant"
            };

            if cur_state != want_state {
                self.note_dirty_before(hpos);
                if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&hpos) {
                    props.insert("creaking_heart_state".into(), want_state.into());
                }
                self.sync_fast_cell_at(hpos);
                self.light_cache_dirty = true;
                changed.push(hpos);
            }

            if want_state == "awake" {
                let mut linked_pos: Option<[f64; 3]> = None;
                for e in &self.entities {
                    if e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Creaking, .. }) {
                        if self.entity_meta.get(&e.id).and_then(|m| m.creaking_heart_pos) == Some(hpos) {
                            linked_pos = Some(e.pos);
                            break;
                        }
                    }
                }
                if linked_pos.is_none() && (self.gt == 1 || self.gt % 20 == 0) {
                    let candidates = [
                        hpos.add(1, 0, 0),
                        hpos.add(-1, 0, 0),
                        hpos.add(0, 0, 1),
                        hpos.add(0, 0, -1),
                        hpos.add(0, 1, 0),
                        hpos.add(1, -1, 0),
                        hpos.add(-1, -1, 0),
                        hpos.add(0, -1, 1),
                        hpos.add(0, -1, -1),
                    ];
                    if let Some(&sp) = candidates.iter().find(|&&cp| {
                        get_block(&self.blocks, cp).is_air()
                            && get_block(&self.blocks, cp.offset(Dir::Up)).is_air()
                            && !get_block(&self.blocks, cp.offset(Dir::Down)).is_air()
                    }).or_else(|| candidates.iter().find(|&&cp| get_block(&self.blocks, cp).is_air())) {
                        let cid = self.next_entity_id;
                        self.next_entity_id += 1;
                        let pos_f = [sp.x as f64 + 0.5, sp.y as f64 + 0.05, sp.z as f64 + 0.5];
                        self.entities.push(Entity::new_mob(cid, pos_f, [0.0, 0.0, 0.0], MobKind::Creaking));
                        let meta = self.entity_meta.entry(cid).or_default();
                        meta.creaking_heart_pos = Some(hpos);
                        linked_pos = Some(pos_f);
                    }
                }
                if let Some(cp) = linked_pos {
                    let hc = hpos.center();
                    let dist = ((cp[0] - hc[0]).powi(2) + (cp[1] - hc[1]).powi(2) + (cp[2] - hc[2]).powi(2))
                        .sqrt()
                        .floor()
                        .clamp(0.0, 32.0) as u8;
                    if dist != cur_dist {
                        self.note_dirty_before(hpos);
                        if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&hpos) {
                            props.insert("creaking_distance".into(), dist.to_string());
                        }
                        self.sync_fast_cell_at(hpos);
                        inv_changed.push(hpos);
                    }
                }
            } else {
                // Dormant or uprooted heart despawns its linked Creaking
                for e in &mut self.entities {
                    if e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Creaking, .. }) {
                        if self.entity_meta.get(&e.id).and_then(|m| m.creaking_heart_pos) == Some(hpos) {
                            e.alive = false;
                        }
                    }
                }
            }
        }

        // Eyeblossom Overworld day/night toggling + 3-block chain reaction
        if self.environment.dimension == Dimension::Overworld {
            let want_id = if is_night { "open_eyeblossom" } else { "closed_eyeblossom" };
            let old_id = if is_night { "closed_eyeblossom" } else { "open_eyeblossom" };
            let to_flip: Vec<Pos> = self
                .blocks
                .iter()
                .filter_map(|(&p, b)| matches!(b, Block::Custom { id, .. } if id == old_id).then_some(p))
                .collect();
            for ep in to_flip {
                self.set_block_sync(ep, Block::custom(want_id, BTreeMap::new()));
                self.light_cache_dirty = true;
                changed.push(ep);
            }
        }
    }

    /// Tune a Note Block at `pos` (`note = (note + 1) % 25`), updating L1 `FastCell`, Observers & Sculk!
    pub fn tune_note_block(&mut self, pos: Pos) -> Option<u8> {
        self.note_dirty_before(pos);
        let new_note = match self.blocks.get_mut(&pos) {
            Some(Block::NoteBlock { note, .. }) => {
                *note = (*note + 1) % 25;
                *note
            }
            Some(Block::Custom { id, props, .. }) if id == "note_block" => {
                let cur = props.get("note").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
                let nxt = (cur + 1) % 25;
                props.insert("note".into(), nxt.to_string());
                nxt
            }
            _ => return None,
        };
        self.sync_fast_cell_at(pos);
        self.propagate_instant(&[pos], true);
        self.emit_vibration(pos, VIB_BLOCK_CHANGE);
        Some(new_note)
    }

    /// Fuel a Java-only Furnace Minecart with `"coal"` or `"charcoal"` (`+3600 GT`, capped at `32000 GT`)!
    pub fn fuel_furnace_minecart(&mut self, entity_id: u32, fuel_item: &str) -> bool {
        if !self.rules.has_furnace_minecart || !matches!(fuel_item, "coal" | "charcoal") {
            return false;
        }
        let is_furn_cart = self.entities.iter().any(|e| {
            e.alive
                && e.id == entity_id
                && matches!(e.kind, EntityKind::Minecart { variant: MinecartKind::Furnace, .. })
        });
        if !is_furn_cart {
            return false;
        }
        let meta = self.entity_meta.entry(entity_id).or_default();
        meta.furnace_fuel = (meta.furnace_fuel + 3600).min(32_000);
        true
    }

    /// Interact with a Java 1.21 Vault using `"trial_key"` (normal) or `"ominous_trial_key"` (ominous).
    /// Enforces permanent per-player reward tracking (no time cooldown!), enters authentic 20-GT `"unlocking"` ->
    /// 80-GT `"ejecting"` (1 item / 20 GT) -> `"inactive"` state machine firing Observers at every transition!
    pub fn interact_vault(&mut self, pos: Pos, player: &str, key_item: &str) -> Result<Vec<String>, String> {
        if !self.rules.has_trial_spawner {
            return Err("vaults require Minecraft 1.21+".into());
        }
        let ominous = match self.blocks.get(&pos) {
            Some(Block::Custom { id, props, .. }) if id == "vault" => {
                props.get("ominous").map(String::as_str) == Some("true")
            }
            _ => return Err("no vault at position".into()),
        };
        let expected_key = if ominous { "ominous_trial_key" } else { "trial_key" };
        if key_item != expected_key {
            return Err(format!("vault requires '{}'", expected_key));
        }
        let rewarded = self.vault_rewarded.entry(pos).or_default();
        if rewarded.iter().any(|p| p == player) {
            return Err(format!("player '{}' already rewarded by this vault", player));
        }
        rewarded.push(player.to_string());
        self.has_vaults = true;
        self.note_dirty_before(pos);
        if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&pos) {
            props.insert("vault_state".into(), "unlocking".into());
        }
        self.sync_fast_cell_at(pos);
        let loot: Vec<&'static str> = if ominous {
            vec!["heavy_core", "diamond", "wind_charge", "emerald"]
        } else {
            vec!["emerald", "diamond", "wind_charge", "arrow"]
        };
        let out: Vec<String> = loot.iter().map(|s| (*s).to_string()).collect();
        self.vault_state.insert(
            pos,
            VaultRuntime {
                state: 2,
                timer: 20,
                loot_queue: loot,
            },
        );
        self.propagate_instant(&[pos], true);
        self.emit_vibration(pos, VIB_ACTIVATE);
        Ok(out)
    }

    /// Feed a Golden Apple to a weakened `ZombieVillager` to begin vanilla curing (a random 3600..=6000 GT, or `fast_ticks`).
    pub fn cure_villager(&mut self, entity_id: u32, fast_ticks: Option<u16>) -> Result<u16, String> {
        let ok = self.entities.iter().any(|e| {
            e.alive && e.id == entity_id && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::ZombieVillager, .. })
        });
        if !ok {
            return Err(format!("No alive ZombieVillager entity with id {}", entity_id));
        }
        let has_weakness = self
            .entity_meta
            .get(&entity_id)
            .map(|m| m.weakness_ticks > 0)
            .unwrap_or(false);
        if !has_weakness {
            return Err("ZombieVillager requires Weakness status before curing!".into());
        }
        let ticks = fast_ticks
            .unwrap_or_else(|| 3600 + (splitmix64(&mut self.world_rng_state) % 2401) as u16)
            .max(1);
        let meta = self.entity_meta.entry(entity_id).or_default();
        meta.cure_ticks = ticks;
        self.entity_meta_flags |= EM_HAS_STATUS;
        Ok(ticks)
    }

    /// Drink an Ominous Bottle (amplifier `0..=4` -> Bad Omen I..V):
    /// automatically converts to `"trial_omen"` within 14 blk of a Trial Spawner (upgrading it to ominous & clearing cooldown!)
    /// or `"raid_omen"` within 32 blk of a village (Villager/Bed/Bell)!
    pub fn apply_ominous_bottle(&mut self, amplifier: u8) -> &'static str {
        let amp = amplifier.min(4);
        let ppos = self.environment.player_pos.unwrap_or([0.0, 0.0, 0.0]);
        let near_trial = self.rules.has_trial_spawner
            && self.blocks.iter().any(|(&p, b)| {
                matches!(b, Block::Custom { id, .. } if id == "trial_spawner") && {
                    let c = p.center();
                    (c[0] - ppos[0]).powi(2) + (c[1] - ppos[1]).powi(2) + (c[2] - ppos[2]).powi(2) <= 196.0
                }
            });
        let near_village = self.entities.iter().any(|e| {
            e.alive
                && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Villager, .. })
                && ((e.pos[0] - ppos[0]).powi(2) + (e.pos[1] - ppos[1]).powi(2) + (e.pos[2] - ppos[2]).powi(2) <= 1024.0)
        }) || self.blocks.iter().any(|(&p, b)| {
            matches!(b, Block::Custom { id, .. } if id == "bell" || id == "bed" || id.ends_with("_bed")) && {
                let c = p.center();
                (c[0] - ppos[0]).powi(2) + (c[1] - ppos[1]).powi(2) + (c[2] - ppos[2]).powi(2) <= 1024.0
            }
        });
        let (kind, duration): (&'static str, u32) = if near_trial {
            ("trial_omen", 18_000 * (amp as u32 + 1))
        } else if near_village {
            ("raid_omen", 600)
        } else {
            ("bad_omen", 120_000)
        };
        if let Some(ef) = self.active_effects.iter_mut().find(|e| e.kind == kind) {
            ef.amplifier = ef.amplifier.max(amp);
            ef.ticks_left = ef.ticks_left.max(duration);
        } else {
            self.active_effects.push(ActiveEffect {
                kind: kind.into(),
                amplifier: amp,
                ticks_left: duration,
            });
        }
        kind
    }

    /// Validate and ignite a Nether Portal Obsidian frame (`4x5..=23x23` in Java 1.7+/Bedrock; `4x5` only in Beta 1.7 / Java 1.5).
    pub(crate) fn try_ignite_nether_portal(&mut self, dst: Pos, changed: &mut Vec<Pos>) -> bool {
        if !get_block(&self.blocks, dst).is_air() {
            return false;
        }
        let variable_size = !matches!(self.version, MinecraftVersion::JavaBeta1_7 | MinecraftVersion::Java1_5);
        for axis_x in [true, false] {
            let step = |p: Pos, da: i32, dy: i32| -> Pos {
                if axis_x { p.add(da, dy, 0) } else { p.add(0, dy, da) }
            };
            let is_obs = |p: Pos| {
                matches!(get_block(&self.blocks, p), Block::Obsidian)
                    || matches!(get_block(&self.blocks, p), Block::Custom { id, .. } if id == "obsidian")
            };
            let mut min_a = 0i32;
            while min_a > -21 && get_block(&self.blocks, step(dst, min_a - 1, 0)).is_air() {
                min_a -= 1;
            }
            let mut max_a = 0i32;
            while max_a < 21 && get_block(&self.blocks, step(dst, max_a + 1, 0)).is_air() {
                max_a += 1;
            }
            let mut min_y = 0i32;
            while min_y > -21 && get_block(&self.blocks, step(dst, 0, min_y - 1)).is_air() {
                min_y -= 1;
            }
            let mut max_y = 0i32;
            while max_y < 21 && get_block(&self.blocks, step(dst, 0, max_y + 1)).is_air() {
                max_y += 1;
            }
            let w = max_a - min_a + 1;
            let h = max_y - min_y + 1;
            if variable_size {
                if w < 2 || h < 3 || w > 21 || h > 21 {
                    continue;
                }
            } else if w != 2 || h != 3 {
                continue;
            }
            let mut ok = true;
            for a in min_a..=max_a {
                if !is_obs(step(dst, a, min_y - 1)) || !is_obs(step(dst, a, max_y + 1)) {
                    ok = false;
                    break;
                }
                for y in min_y..=max_y {
                    if !get_block(&self.blocks, step(dst, a, y)).is_air() {
                        ok = false;
                        break;
                    }
                }
            }
            if ok {
                for y in min_y..=max_y {
                    if !is_obs(step(dst, min_a - 1, y)) || !is_obs(step(dst, max_a + 1, y)) {
                        ok = false;
                        break;
                    }
                }
            }
            if ok {
                for a in min_a..=max_a {
                    for y in min_y..=max_y {
                        let pp = step(dst, a, y);
                        let mut np = BTreeMap::new();
                        np.insert("axis".into(), if axis_x { "x" } else { "z" }.into());
                        self.set_block_sync(pp, Block::custom("nether_portal", np));
                        changed.push(pp);
                    }
                }
                self.has_nether_portal = true;
                self.has_random_tickables = true;
                self.rt_cache_dirty = true;
                self.light_cache_dirty = true;
                return true;
            }
        }
        false
    }

    /// Exact Mojang `NetherPortalBlock.updateShape` collapse cascade: breaking any frame obsidian or flooding 1 tile collapses the entire portal plane!
    pub(crate) fn cascade_break_nether_portal(&mut self, broken_pos: Pos, changed: &mut Vec<Pos>) {
        let mut q: VecDeque<Pos> = VecDeque::new();
        for d in Dir::ALL {
            let np = broken_pos.offset(d);
            if matches!(self.blocks.get(&np), Some(Block::Custom { id, .. }) if id == "nether_portal") {
                q.push_back(np);
            }
        }
        while let Some(p) = q.pop_front() {
            let axis_x = match self.blocks.get(&p) {
                Some(Block::Custom { id, props, .. }) if id == "nether_portal" => {
                    props.get("axis").map(String::as_str).unwrap_or("x") != "z"
                }
                _ => continue,
            };
            let plane_dirs = if axis_x {
                [Dir::Up, Dir::Down, Dir::East, Dir::West]
            } else {
                [Dir::Up, Dir::Down, Dir::North, Dir::South]
            };
            let intact = plane_dirs.iter().all(|&d| {
                let nb = get_block(&self.blocks, p.offset(d));
                matches!(nb, Block::Obsidian)
                    || matches!(nb, Block::Custom { id, .. } if id == "obsidian" || id == "nether_portal")
            });
            if !intact {
                self.remove_block_sync(p);
                self.light_cache_dirty = true;
                changed.push(p);
                for d in plane_dirs {
                    let np = p.offset(d);
                    if matches!(self.blocks.get(&np), Some(Block::Custom { id, .. }) if id == "nether_portal") {
                        q.push_back(np);
                    }
                }
            }
        }
    }

    /// Ignite `pos` with Flint & Steel (`is_fire_charge=false`) or Fire Charge (`is_fire_charge=true`).
    pub fn ignite_block(&mut self, pos: Pos, _is_fire_charge: bool) -> Result<(&'static str, usize), String> {
        let mut changed = Vec::new();
        let result_kind = match get_block(&self.blocks, pos).clone() {
            Block::Tnt => {
                self.remove_block_sync(pos);
                let id = self.next_entity_id;
                self.next_entity_id += 1;
                self.entities.push(Entity {
                    id,
                    pos: [pos.x as f64 + 0.5, pos.y as f64, pos.z as f64 + 0.5],
                    vel: primed_tnt_velocity(self.world_rng_state, id),
                    kind: EntityKind::PrimedTnt { fuse: 80 },
                    age: 0,
                    on_ground: false,
                    alive: true,
                });
                if self.record_events {
                    self.events.push(SimEvent::TntIgnited { gt: self.gt, pos });
                }
                changed.push(pos);
                "tnt"
            }
            Block::Custom { id: ref cid, .. } if cid == "tnt" || cid == "underwater_tnt" => {
                let is_uw = cid == "underwater_tnt";
                self.remove_block_sync(pos);
                let id = self.next_entity_id;
                self.next_entity_id += 1;
                self.entities.push(Entity {
                    id,
                    pos: [pos.x as f64 + 0.5, pos.y as f64, pos.z as f64 + 0.5],
                    vel: primed_tnt_velocity(self.world_rng_state, id),
                    kind: EntityKind::PrimedTnt { fuse: 80 },
                    age: 0,
                    on_ground: false,
                    alive: true,
                });
                if is_uw && self.rules.has_underwater_tnt {
                    self.entity_meta.entry(id).or_default().underwater_tnt = true;
                    self.entity_meta_flags |= EM_HAS_STATUS;
                }
                if self.record_events {
                    self.events.push(SimEvent::TntIgnited { gt: self.gt, pos });
                }
                changed.push(pos);
                if is_uw { "underwater_tnt" } else { "tnt" }
            }
            Block::Custom { id: ref cid, ref props, .. }
                if matches!(cid.as_str(), "campfire" | "soul_campfire" | "candle" | "candle_cake")
                    || cid.ends_with("_candle")
                    || cid.ends_with("_candle_cake") =>
            {
                let is_wl = props.get("waterlogged").map(String::as_str) == Some("true")
                    || self.waterlogged.contains(&pos);
                if !is_wl && props.get("lit").map(String::as_str) != Some("true") {
                    self.note_dirty_before(pos);
                    if let Some(Block::Custom { props: cp, .. }) = self.blocks.get_mut(&pos) {
                        cp.insert("lit".into(), "true".into());
                    }
                    self.sync_fast_cell_at(pos);
                    self.light_cache_dirty = true;
                    changed.push(pos);
                    "lit_block"
                } else {
                    "none"
                }
            }
            Block::Air => {
                if self.try_ignite_nether_portal(pos, &mut changed) {
                    "nether_portal"
                } else {
                    let below_fire = get_block(&self.blocks, pos.offset(Dir::Down));
                    let on_soul = self.rules.has_respawn_anchor
                        && (below_fire.is_soul_soil()
                            || matches!(below_fire, Block::Solid { material: Material::SoulSand })
                            || matches!(below_fire, Block::Custom { id, .. } if id == "soul_sand"));
                    if on_soul {
                        self.set_block_sync(pos, Block::custom("soul_fire", BTreeMap::new()));
                        self.light_cache_dirty = true;
                        changed.push(pos);
                        "soul_fire"
                    } else {
                        let mut fp = BTreeMap::new();
                        fp.insert("age".into(), "0".into());
                        self.set_block_sync(pos, Block::custom("fire", fp));
                        self.schedule_tick(pos, TickKind::FireTick, 30, 0);
                        self.light_cache_dirty = true;
                        changed.push(pos);
                        "fire"
                    }
                }
            }
            _ => "none",
        };
        let n_ch = changed.len();
        if n_ch > 0 {
            self.propagate_instant(&changed, true);
            self.emit_vibration(pos, VIB_BLOCK_PLACE);
        }
        Ok((result_kind, n_ch))
    }

    /// Repair a damaged Iron Golem by +25.0 HP using an Iron Ingot (Java 1.15+ & Bedrock).
    pub fn repair_iron_golem(&mut self, entity_id: u32) -> Result<(f32, &'static str), String> {
        let Some(ent) = self.entities.iter_mut().find(|e| e.alive && e.id == entity_id) else {
            return Err(format!("No alive entity with id {}", entity_id));
        };
        if let EntityKind::Mob {
            mob_type: MobKind::IronGolem,
            ref mut health,
            max_health,
            ..
        } = ent.kind
        {
            if *health >= max_health {
                return Err("Iron Golem is already at full health".into());
            }
            *health = (*health + 25.0).min(max_health);
            Ok((*health, MobKind::iron_golem_crackiness(*health, max_health)))
        } else {
            Err(format!("Entity {} is not an Iron Golem", entity_id))
        }
    }

    /// Equip a helmet / boots / carved_pumpkin / head / skull / armor piece onto a Mob or ArmorStand.
    /// Returns `(helmet, helmet_durability, armor, boots, leather_armor_pieces)`.
    pub fn equip_mob(&mut self, entity_id: u32, item: &str) -> Result<(Option<String>, u16, f32, Option<String>, u8), String> {
        let (h, hd, a, b, l, _, _) = self.equip_mob_ex(entity_id, item, None)?;
        Ok((h, hd, a, b, l))
    }

    /// Wave 17 Extended `equip_mob`: supports `frost_walker_level` (`0|1|2`, or `"frost_walker_1_boots"`/`"frost_walker_2_boots"`),
    /// tracks `gold_armor_pieces`, and returns `(helmet, helmet_durability, armor, boots, leather_armor_pieces, gold_armor_pieces, frost_walker_level)`.
    pub fn equip_mob_ex(
        &mut self,
        entity_id: u32,
        item: &str,
        frost_walker_level: Option<u8>,
    ) -> Result<(Option<String>, u16, f32, Option<String>, u8, u8, u8), String> {
        self.equip_mob_w20(entity_id, item, frost_walker_level, None)
    }

    /// Wave 20 Extended `equip_mob`: also supports `"shield"` (`offhand_item`) and `shield_raised` (`shield_raised_ticks = 10 | 0`).
    pub fn equip_mob_w20(
        &mut self,
        entity_id: u32,
        item: &str,
        frost_walker_level: Option<u8>,
        shield_raised: Option<bool>,
    ) -> Result<(Option<String>, u16, f32, Option<String>, u8, u8, u8), String> {
        let exists = self.entities.iter().any(|e| {
            e.alive
                && e.id == entity_id
                && matches!(e.kind, EntityKind::Mob { .. } | EntityKind::ArmorStand)
        });
        if !exists {
            return Err(format!("No alive Mob or ArmorStand with id {}", entity_id));
        }
        let s = item.strip_prefix("minecraft:").unwrap_or(item);
        let (arm_pts, tough_pts): (f32, f32) = if s.starts_with("netherite_") {
            let a = if s.ends_with("_chestplate") { 8.0 } else if s.ends_with("_leggings") { 6.0 } else { 3.0 };
            (a, 3.0)
        } else if s.starts_with("diamond_") {
            let a = if s.ends_with("_chestplate") { 8.0 } else if s.ends_with("_leggings") { 6.0 } else { 3.0 };
            (a, 2.0)
        } else if s.starts_with("iron_") {
            let a = if s.ends_with("_chestplate") { 6.0 } else if s.ends_with("_leggings") { 5.0 } else { 2.0 };
            (a, 0.0)
        } else if s == "turtle_helmet" {
            (2.0, 0.0)
        } else if s.starts_with("golden_") || s.starts_with("chainmail_") {
            let a = if s.ends_with("_chestplate") { 5.0 } else if s.ends_with("_leggings") { 4.0 } else { 1.0 };
            (a, 0.0)
        } else if s.starts_with("leather_") {
            let a = if s.ends_with("_chestplate") { 3.0 } else if s.ends_with("_leggings") { 2.0 } else { 1.0 };
            (a, 0.0)
        } else {
            (0.0, 0.0)
        };
        let meta = self.entity_meta.entry(entity_id).or_default();
        meta.armor = (meta.armor + arm_pts).min(20.0);
        meta.armor_toughness = (meta.armor_toughness + tough_pts).min(12.0);
        if s == "carved_pumpkin" || s.ends_with("_helmet") || s.ends_with("_head") || s.ends_with("_skull") {
            meta.helmet = Some(s.to_string());
            meta.helmet_durability = helmet_default_durability(s);
        }
        if s.ends_with("_boots") {
            meta.boots = Some(s.to_string());
            self.entity_meta_flags |= EM_HAS_STATUS;
        }
        let inferred_fw = if let Some(lvl) = frost_walker_level {
            Some(lvl.min(2))
        } else if s.contains("frost_walker_2") {
            Some(2)
        } else if s.contains("frost_walker_1") || s.contains("frost_walker") {
            Some(1)
        } else {
            None
        };
        if let Some(fw) = inferred_fw {
            meta.frost_walker_level = fw;
            if fw > 0 {
                self.entity_meta_flags |= EM_HAS_STATUS;
            }
        }
        if s.starts_with("leather_") {
            meta.leather_armor_pieces = meta.leather_armor_pieces.saturating_add(1).min(4);
            self.entity_meta_flags |= EM_HAS_STATUS;
        }
        if s.starts_with("golden_") {
            meta.gold_armor_pieces = meta.gold_armor_pieces.saturating_add(1).min(4);
            self.entity_meta_flags |= EM_HAS_STATUS;
        }
        if s == "shield" || s == "totem_of_undying" {
            meta.offhand_item = Some(s.to_string());
            self.entity_meta_flags |= EM_HAS_STATUS;
        }
        if let Some(raised) = shield_raised {
            meta.shield_raised_ticks = if raised { 10 } else { 0 };
            self.entity_meta_flags |= EM_HAS_STATUS;
        }
        let m_out = (
            meta.helmet.clone(),
            meta.helmet_durability,
            meta.armor,
            meta.boots.clone(),
            meta.leather_armor_pieces,
            meta.gold_armor_pieces,
            meta.frost_walker_level,
        );
        Ok(m_out)
    }

    /// Wave 17 Gap #1: Apply a Spawn Egg to a `spawner` block at `pos`, updating `props["mob"]`,
    /// resetting `spawner_delay[pos]` to `delay.unwrap_or(20)`, and syncing `cached_spawners`.
    pub fn set_spawner_mob(&mut self, pos: Pos, mob: &str, delay: Option<u16>) -> Result<(String, u16), String> {
        let is_spawner = matches!(self.blocks.get(&pos), Some(Block::Custom { id, .. }) if id == "spawner");
        if !is_spawner {
            return Err(format!("No spawner block at {}", pos));
        }
        let clean = mob
            .strip_prefix("minecraft:")
            .unwrap_or(mob)
            .strip_suffix("_spawn_egg")
            .unwrap_or(mob.strip_prefix("minecraft:").unwrap_or(mob))
            .to_ascii_lowercase();
        let Some(mk) = MobKind::from_str(&clean) else {
            return Err(format!("Unknown mob kind '{}'", mob));
        };
        let canonical = mk.as_str().to_string();
        let dly = delay.unwrap_or(20);
        self.note_dirty_before(pos);
        if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&pos) {
            props.insert("mob".into(), canonical.clone());
            props.insert("delay".into(), dly.to_string());
        }
        self.spawner_delay.insert(pos, dly);
        self.has_random_tickables = true;
        if let Some(entry) = self.cached_spawners.iter_mut().find(|(p, _)| *p == pos) {
            entry.1 = canonical.clone();
        } else {
            self.cached_spawners.push((pos, canonical.clone()));
        }
        self.sync_fast_cell_at(pos);
        self.propagate_instant(&[pos], true);
        self.emit_vibration(pos, VIB_BLOCK_CHANGE);
        Ok((canonical, dly))
    }

    /// Wave 17 Gap #6: Axe right-click on any copper block (incl. native `Block::CopperBulb` & `ContainerKind::CopperChest`):
    /// strips `waxed_` first; if unwaxed and `stage > 0`, decrements oxidation 1 stage, fires Observers & `VIB_BLOCK_CHANGE`!
    pub fn scrape_copper(&mut self, pos: Pos) -> Result<(&'static str, String, String, u8, bool), String> {
        let Some(cur_blk) = self.blocks.get(&pos).cloned() else {
            return Err(format!("No block at {}", pos));
        };
        let old_name = match &cur_blk {
            Block::CopperBulb { .. } => "copper_bulb".to_string(),
            Block::Container { kind: ContainerKind::CopperChest, .. } => "copper_chest".to_string(),
            Block::Custom { id, .. } => id.clone(),
            _ => return Err(format!("Block at {} is not a copper block", pos)),
        };
        let is_copper = matches!(
            cur_blk,
            Block::CopperBulb { .. }
                | Block::Container { kind: ContainerKind::CopperChest, .. }
        ) || matches!(&cur_blk, Block::Custom { id, .. } if id.contains("copper") || id == "lightning_rod" || id.ends_with("_lightning_rod"));
        if !is_copper {
            return Err(format!("Block '{}' at {} is not a copper block", old_name, pos));
        }
        let stage_of = |name: &str| -> u8 {
            let u = name.strip_prefix("waxed_").unwrap_or(name);
            if u.starts_with("oxidized_") {
                3
            } else if u.starts_with("weathered_") {
                2
            } else if u.starts_with("exposed_") {
                1
            } else {
                0
            }
        };
        if let Block::Custom { ref id, ref props, .. } = cur_blk {
            if let Some(unwaxed_id) = id.strip_prefix("waxed_") {
                let new_blk = if unwaxed_id == "copper_bulb" {
                    Block::CopperBulb {
                        lit: props.get("lit").map(String::as_str) == Some("true"),
                        powered: props.get("powered").map(String::as_str) == Some("true"),
                    }
                } else {
                    Block::custom(unwaxed_id.to_string(), props.clone())
                };
                let new_name = unwaxed_id.to_string();
                let st = stage_of(&new_name);
                self.set_block_sync(pos, new_blk);
                self.has_random_tickables = true;
                self.light_cache_dirty = true;
                self.propagate_instant(&[pos], true);
                self.emit_vibration(pos, VIB_BLOCK_CHANGE);
                return Ok(("unwaxed", old_name, new_name, st, false));
            }
            if let Some(mut scraped) = Self::deoxidize_copper_block(&cur_blk, false) {
                let new_name = match &scraped {
                    Block::Custom { id: nid, .. } => nid.clone(),
                    _ => old_name.clone(),
                };
                if new_name == "copper_bulb" {
                    scraped = Block::CopperBulb {
                        lit: props.get("lit").map(String::as_str) == Some("true"),
                        powered: props.get("powered").map(String::as_str) == Some("true"),
                    };
                }
                let st = stage_of(&new_name);
                self.set_block_sync(pos, scraped);
                self.has_random_tickables = true;
                self.light_cache_dirty = true;
                self.propagate_instant(&[pos], true);
                self.emit_vibration(pos, VIB_BLOCK_CHANGE);
                return Ok(("scraped", old_name, new_name, st, false));
            }
        }
        Ok(("noop", old_name.clone(), old_name, 0, false))
    }

    /// Wave 17 Gap #9: Brush an adult `Armadillo` to immediately drop `1x armadillo_scute`,
    /// deducting `16` brush durability on Java vs `13` on Bedrock (`rules.brush_armadillo_durability`).
    pub fn brush_armadillo(
        &mut self,
        entity_id: u32,
        brush_durability: u16,
    ) -> Result<(bool, u8, u16, Option<u32>, bool), String> {
        let Some(ent) = self.entities.iter().find(|e| e.alive && e.id == entity_id) else {
            return Err(format!("No alive entity with id {}", entity_id));
        };
        let (epos, baby) = match ent.kind {
            EntityKind::Mob { mob_type: MobKind::Armadillo, baby, .. } => (ent.pos, baby),
            _ => return Err(format!("Entity {} is not an Armadillo", entity_id)),
        };
        if baby {
            return Err("Baby Armadillo cannot be brushed for scutes".into());
        }
        let rolled = self.entity_meta.get(&entity_id).map(|m| m.armadillo_rolled).unwrap_or(false);
        let cost = self.rules.brush_armadillo_durability;
        let remaining = brush_durability.saturating_sub(cost as u16);
        let iid = self.next_entity_id;
        self.next_entity_id += 1;
        self.entities.push(Entity {
            id: iid,
            pos: [epos[0], epos[1] + 0.35, epos[2]],
            vel: [0.0, 0.12, 0.0],
            kind: EntityKind::Item {
                name: "armadillo_scute".into(),
                count: 1,
            },
            age: 0,
            on_ground: false,
            alive: true,
        });
        self.entity_presence_mask |= EPM_ITEM;
        let bp = Pos::new(epos[0].floor() as i32, epos[1].floor() as i32, epos[2].floor() as i32);
        self.emit_vibration(bp, VIB_SHEAR);
        Ok((true, cost, remaining, Some(iid), rolled))
    }

    /// Wave 17 Gap #10: Reflect an alive `ProjectileKind::LargeFireball` along normalized `dir`
    /// (default: aim toward `fireball_source_id` Ghast or exact `-vel` at `0.6 blk/GT`) and set `fireball_reflected = true`.
    pub fn reflect_fireball(&mut self, entity_id: u32, dir: Option<[f64; 3]>) -> Result<([f64; 3], bool), String> {
        let Some(fi) = self.entities.iter().position(|e| {
            e.alive
                && e.id == entity_id
                && matches!(e.kind, EntityKind::Projectile { kind: ProjectileKind::LargeFireball, .. })
        }) else {
            return Err(format!("No alive LargeFireball entity with id {}", entity_id));
        };
        let fpos = self.entities[fi].pos;
        let cur_vel = self.entities[fi].vel;
        let src_id = self.entity_meta.get(&entity_id).and_then(|m| m.fireball_source_id);
        let raw_dir = if let Some(d) = dir {
            d
        } else if let Some(sid) = src_id {
            if let Some(src_ent) = self.entities.iter().find(|e| e.alive && e.id == sid) {
                [
                    src_ent.pos[0] - fpos[0],
                    (src_ent.pos[1] + 2.0) - fpos[1],
                    src_ent.pos[2] - fpos[2],
                ]
            } else {
                [-cur_vel[0], -cur_vel[1], -cur_vel[2]]
            }
        } else {
            [-cur_vel[0], -cur_vel[1], -cur_vel[2]]
        };
        let len = (raw_dir[0] * raw_dir[0] + raw_dir[1] * raw_dir[1] + raw_dir[2] * raw_dir[2]).sqrt();
        let new_vel = if len > 1e-6 {
            [raw_dir[0] / len * 0.6, raw_dir[1] / len * 0.6, raw_dir[2] / len * 0.6]
        } else {
            [0.6, 0.0, 0.0]
        };
        self.entities[fi].vel = new_vel;
        self.entity_meta.entry(entity_id).or_default().fireball_reflected = true;
        self.entity_meta_flags |= EM_HAS_STATUS;
        Ok((new_vel, true))
    }

    /// Wave 17 Gap #8: Trigger Mojang `PiglinAi.angerNearbyPiglins` for `"open_container"` or `"mine_gold"` at `pos`!
    /// Sets `piglin_angry_ticks = 600` on ALL adult `Piglin`s within 16 blocks regardless of `gold_armor_pieces`.
    pub fn trigger_piglin_provocation(&mut self, pos: Pos, action: &str) -> Result<Vec<u32>, String> {
        let blk = get_block(&self.blocks, pos);
        let valid = match action {
            "open_container" => matches!(
                blk,
                Block::Container {
                    kind: ContainerKind::Chest
                        | ContainerKind::CopperChest
                        | ContainerKind::Barrel
                        | ContainerKind::ShulkerBox,
                    ..
                }
            ) || matches!(
                blk,
                Block::Custom { id, .. }
                    if matches!(
                        id.as_str(),
                        "chest" | "trapped_chest" | "barrel" | "shulker_box" | "ender_chest" | "copper_chest"
                    ) || id.ends_with("_shulker_box")
                        || id.ends_with("_copper_chest")
            ),
            "mine_gold" => matches!(
                blk,
                Block::Custom { id, .. }
                    if matches!(
                        id.as_str(),
                        "gold_ore"
                            | "deepslate_gold_ore"
                            | "nether_gold_ore"
                            | "gilded_blackstone"
                            | "gold_block"
                            | "raw_gold_block"
                    )
            ),
            _ => return Err(format!("Unknown piglin trigger action '{}' (expected 'open_container' or 'mine_gold')", action)),
        };
        if !valid {
            return Err(format!("Block at {} is not valid for piglin trigger '{}'", pos, action));
        }
        let pc = pos.center();
        let mut angered = Vec::new();
        for e in &self.entities {
            if !e.alive {
                continue;
            }
            if let EntityKind::Mob { mob_type: MobKind::Piglin, baby: false, .. } = e.kind {
                let dx = e.pos[0] - pc[0];
                let dy = e.pos[1] - pc[1];
                let dz = e.pos[2] - pc[2];
                if dx * dx + dy * dy + dz * dz <= 256.0 {
                    angered.push(e.id);
                }
            }
        }
        for &pid in &angered {
            self.entity_meta.entry(pid).or_default().piglin_angry_ticks = 600;
            self.entity_meta_flags |= EM_HAS_STATUS;
        }
        Ok(angered)
    }

    /// Wave 16 Gap 2: Compute vanilla Campfire smoke plume height (`0` unlit, `10` normal, `24` hay_block `signal_fire`).
    pub fn campfire_smoke_height(&self, pos: Pos) -> u8 {
        match self.blocks.get(&pos) {
            Some(Block::Custom { id, props, .. })
                if matches!(id.as_str(), "campfire" | "soul_campfire")
                    && props.get("lit").map(String::as_str) != Some("false") =>
            {
                let below = get_block(&self.blocks, pos.offset(Dir::Down));
                let has_hay = props.get("signal_fire").map(String::as_str) == Some("true")
                    || matches!(below, Block::Solid { material: Material::HayBlock })
                    || matches!(below, Block::Custom { id: ref bid, .. } if bid == "hay_block");
                if has_hay { 24 } else { 10 }
            }
            _ => 0,
        }
    }

    /// Wave 16 Gap 2: Place a raw food item onto a lit `campfire` / `soul_campfire` (up to 4 slots, 600 GT cook).
    pub fn campfire_add_item(&mut self, pos: Pos, item: &str) -> Result<(usize, usize, u8), String> {
        let is_lit_camp = match self.blocks.get(&pos) {
            Some(Block::Custom { id, props, .. })
                if matches!(id.as_str(), "campfire" | "soul_campfire") =>
            {
                if props.get("lit").map(String::as_str) == Some("false") {
                    return Err("campfire is extinguished".into());
                }
                true
            }
            _ => false,
        };
        if !is_lit_camp {
            return Err(format!("No campfire at {}", pos));
        }
        let clean = item.strip_prefix("minecraft:").unwrap_or(item).to_ascii_lowercase();
        if campfire_cook_recipe(&clean).is_none() {
            return Err(format!("'{}' cannot be cooked on a campfire", clean));
        }
        let slots = self.campfire_state.entry(pos).or_insert([None, None, None, None]);
        let Some(slot_idx) = slots.iter().position(|s| s.is_none()) else {
            return Err("campfire has all 4 cooking slots full".into());
        };
        slots[slot_idx] = Some((clean, 0));
        let occupied = slots.iter().filter(|s| s.is_some()).count();
        self.has_campfires = true;
        let smoke = self.campfire_smoke_height(pos);
        self.emit_vibration(pos, VIB_BLOCK_CHANGE);
        Ok((slot_idx, occupied, smoke))
    }

    /// Wave 16 Gap 2: Extinguish a lit `campfire` / `soul_campfire` (shovel / water splash), preserving items for `-2/GT` cooldown!
    pub fn extinguish_campfire(&mut self, pos: Pos) -> Result<(bool, usize, u8), String> {
        let was_lit = match self.blocks.get(&pos) {
            Some(Block::Custom { id, props, .. })
                if matches!(id.as_str(), "campfire" | "soul_campfire") =>
            {
                props.get("lit").map(String::as_str) != Some("false")
            }
            _ => return Err(format!("No campfire at {}", pos)),
        };
        if was_lit {
            self.note_dirty_before(pos);
            if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&pos) {
                props.insert("lit".into(), "false".into());
            }
            self.sync_fast_cell_at(pos);
            self.light_cache_dirty = true;
            self.propagate_instant(&[pos], true);
            self.emit_vibration(pos, VIB_BLOCK_CHANGE);
        }
        let occupied = self
            .campfire_state
            .get(&pos)
            .map(|s| s.iter().filter(|x| x.is_some()).count())
            .unwrap_or(0);
        Ok((was_lit, occupied, 0))
    }

    /// Wave 16 Gap 4: Insert an Eye of Ender into an `end_portal_frame` at `pos` (`eye="true"`, Comparator `0->15`).
    /// When all 12 inward-facing frames of a 3x3 ring hold eyes, fills all 9 interior `end_portal` blocks!
    pub fn insert_ender_eye(&mut self, pos: Pos) -> Result<(bool, usize, u8), String> {
        let already_eye = match self.blocks.get(&pos) {
            Some(Block::Custom { id, props, .. }) if id == "end_portal_frame" => {
                props.get("eye").map(String::as_str) == Some("true")
            }
            _ => return Err(format!("No end_portal_frame at {}", pos)),
        };
        if already_eye {
            return Err("end_portal_frame already has an eye of ender".into());
        }
        self.note_dirty_before(pos);
        if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&pos) {
            props.insert("eye".into(), "true".into());
        }
        self.sync_fast_cell_at(pos);
        let mut changed = vec![pos];
        let mut portal_activated = false;
        let mut portal_blocks_created = 0usize;

        let is_valid_frame = |blocks: &BTreeMap<Pos, Block>, fp: Pos, want_facing: &str| -> bool {
            matches!(
                blocks.get(&fp),
                Some(Block::Custom { id, props, .. })
                    if id == "end_portal_frame"
                        && props.get("eye").map(String::as_str) == Some("true")
                        && props.get("facing").map(String::as_str) == Some(want_facing)
            )
        };

        'ring: for dx in -2..=2i32 {
            for dz in -2..=2i32 {
                if dx.abs() < 2 && dz.abs() < 2 {
                    continue;
                }
                if dx.abs() == 2 && dz.abs() == 2 {
                    continue;
                }
                let c = pos.add(dx, 0, dz);
                let mut ok = true;
                for k in -1..=1i32 {
                    if !is_valid_frame(&self.blocks, c.add(k, 0, -2), "south")
                        || !is_valid_frame(&self.blocks, c.add(k, 0, 2), "north")
                        || !is_valid_frame(&self.blocks, c.add(-2, 0, k), "east")
                        || !is_valid_frame(&self.blocks, c.add(2, 0, k), "west")
                    {
                        ok = false;
                        break;
                    }
                }
                if ok {
                    for ix in -1..=1i32 {
                        for iz in -1..=1i32 {
                            let ep = c.add(ix, 0, iz);
                            self.set_block_sync(ep, Block::custom("end_portal", BTreeMap::new()));
                            changed.push(ep);
                            portal_blocks_created += 1;
                        }
                    }
                    self.has_end_portal = true;
                    self.light_cache_dirty = true;
                    portal_activated = true;
                    break 'ring;
                }
            }
        }
        self.propagate_instant(&changed, true);
        self.emit_vibration(pos, VIB_BLOCK_CHANGE);
        Ok((portal_activated, portal_blocks_created, 15))
    }

    /// Wave 16 Gap 4: End Exit Portal 4-crystal Dragon respawn ritual (200-GT beam lock -> consume 4 crystals + `dragon_respawns += 1`).
    fn tick_exit_portal_respawn(&mut self, _changed: &mut Vec<Pos>) {
        let mut crystal_indices: Vec<(usize, Pos)> = Vec::new();
        for (idx, e) in self.entities.iter().enumerate() {
            if e.alive && matches!(e.kind, EntityKind::EndCrystal { .. }) {
                crystal_indices.push((idx, e.block_pos()));
            }
        }
        if crystal_indices.len() < 4 {
            self.dragon_respawn_timer = 0;
            return;
        }
        let is_bedrock = |b: &Block| {
            matches!(b, Block::Solid { material: Material::Bedrock })
                || matches!(b, Block::Custom { id, .. } if id == "bedrock")
        };
        let mut ritual_set: Option<(Pos, [usize; 4])> = None;
        for &(i0, p0) in &crystal_indices {
            // Assume p0 is the East crystal `(c.x + rad, c.y, c.z)` (rad=3 standard exit portal, rad=2 compact lab)
            for rad in [3i32, 2i32] {
                let c = p0.add(-rad, 0, 0);
                let pw = c.add(-rad, 0, 0);
                let pn = c.add(0, 0, -rad);
                let ps = c.add(0, 0, rad);
                let find_c = |tp: Pos| crystal_indices.iter().find(|&&(_, p)| p == tp).map(|&(idx, _)| idx);
                if let (Some(iw), Some(in_), Some(is_)) = (find_c(pw), find_c(pn), find_c(ps)) {
                    let on_bedrock = [p0, pw, pn, ps]
                        .iter()
                        .all(|&cp| is_bedrock(get_block(&self.blocks, cp.offset(Dir::Down))));
                    if on_bedrock {
                        ritual_set = Some((c, [i0, iw, in_, is_]));
                        break;
                    }
                }
            }
            if ritual_set.is_some() {
                break;
            }
        }
        let Some((center, idxs)) = ritual_set else {
            self.dragon_respawn_timer = 0;
            return;
        };
        if self.dragon_respawn_timer == 0 {
            self.dragon_respawn_timer = 200;
            let sky_target = center.add(0, 4, 0);
            for &ci in &idxs {
                if let EntityKind::EndCrystal { ref mut beam_target, .. } = self.entities[ci].kind {
                    *beam_target = Some(sky_target);
                }
            }
        }
        self.dragon_respawn_timer = self.dragon_respawn_timer.saturating_sub(1);
        if self.dragon_respawn_timer == 0 {
            for &ci in &idxs {
                self.entities[ci].alive = false;
            }
            self.dragon_respawns += 1;
            self.entity_presence_mask = compute_entity_presence_mask(&self.entities);
            self.emit_vibration(center, VIB_EXPLOSION);
        }
    }

    /// Wave 16 Gap 5: Compute or execute a Villager trade with version-aware curing gossip discount
    /// (`rules.villager_cure_discount_stacks`: 1.14–1.19 stacks up to 5 cures; 1.20.2+/1.21+/Bedrock caps at 1 cure!).
    pub fn villager_trade(
        &mut self,
        entity_id: u32,
        base_price: u8,
        price_multiplier: f32,
        execute: bool,
    ) -> Result<VillagerTradeResult, String> {
        let ok = self.entities.iter().any(|e| {
            e.alive
                && e.id == entity_id
                && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Villager, .. })
        });
        if !ok {
            return Err(format!("No alive Villager entity with id {}", entity_id));
        }
        let meta = self.entity_meta.entry(entity_id).or_default();
        let cured_count = meta.cured_count;
        let eff_cures = if self.rules.villager_cure_discount_stacks {
            cured_count.min(5)
        } else {
            cured_count.min(1)
        };
        let major_positive = (eff_cures as i32) * 20;
        let minor_positive = (eff_cures as i32) * 25;
        let mult = price_multiplier.max(0.0);
        let discount = ((major_positive * 5 + minor_positive) as f32 * mult).floor() as i32;
        let demand_adj = ((meta.trade_demand.max(0) as f32) * mult).floor() as i32;
        let effective_price = ((base_price as i32) - discount + demand_adj).clamp(1, 64) as u8;
        let max_uses = meta.max_trade_uses.max(1);
        let mut locked_out = meta.trade_uses >= max_uses;
        if execute {
            if locked_out {
                return Err("villager trade is locked out until workstation restock".into());
            }
            meta.trade_uses = meta.trade_uses.saturating_add(1);
            meta.total_trades = meta.total_trades.saturating_add(1);
            locked_out = meta.trade_uses >= max_uses;
        }
        Ok(VillagerTradeResult {
            profession: meta.villager_profession.clone(),
            workstation_pos: meta.workstation_pos,
            effective_price,
            cured_count,
            major_positive,
            trade_uses: meta.trade_uses as u16,
            max_trade_uses: max_uses as u16,
            restocks_today: meta.restocks_today,
            locked_out,
        })
    }

    /// Toggle `is_immune_to_zombification` on a Piglin or Hoglin (resets `zombify_ticks = 0` when `true`).
    pub fn set_mob_zombification_immunity(&mut self, entity_id: u32, immune: bool) -> Result<bool, String> {
        let exists = self.entities.iter().any(|e| e.alive && e.id == entity_id && matches!(e.kind, EntityKind::Mob { .. }));
        if !exists {
            return Err(format!("No alive Mob with id {}", entity_id));
        }
        let meta = self.entity_meta.entry(entity_id).or_default();
        meta.is_immune_to_zombification = immune;
        if immune {
            meta.zombify_ticks = 0;
        }
        Ok(immune)
    }

    /// Spawn a live ballistic `ProjectileKind::SplashPotion` with `meta.potion_effect = Some(potion)`.
    pub fn spawn_splash_potion(&mut self, pos: [f64; 3], vel: [f64; 3], potion: &str) -> u32 {
        let id = self.next_entity_id;
        self.next_entity_id += 1;
        let clean = potion.strip_prefix("minecraft:").unwrap_or(potion).to_string();
        self.entities.push(Entity {
            id,
            pos,
            vel,
            kind: EntityKind::Projectile {
                kind: ProjectileKind::SplashPotion,
                stuck: false,
            },
            age: 0,
            on_ground: false,
            alive: true,
        });
        self.entity_meta.entry(id).or_default().potion_effect = Some(clean);
        id
    }

    /// Wave 20 Gap #10a: True when a living coral block/fan at `pos` is hydrated by water.
    pub fn is_coral_hydrated(&self, pos: Pos) -> bool {
        let Some(Block::Custom { id, props, .. }) = self.blocks.get(&pos) else {
            return true;
        };
        if !is_living_coral_id(id) {
            return true;
        }
        if !id.ends_with("_coral_block") {
            // Coral plants / fans / wall fans survive only when waterlogged themselves.
            return props.get("waterlogged").map(String::as_str) == Some("true")
                || self.waterlogged.contains(&pos);
        }
        for d in Dir::ALL {
            let np = pos.offset(d);
            let nb = get_block(&self.blocks, np);
            if nb.is_water() || nb.is_waterlogged() || self.waterlogged.contains(&np) {
                return true;
            }
        }
        false
    }

    fn schedule_coral_dry_around(&mut self, pos: Pos) {
        let cands = [
            pos,
            pos.offset(Dir::North),
            pos.offset(Dir::South),
            pos.offset(Dir::East),
            pos.offset(Dir::West),
            pos.offset(Dir::Up),
            pos.offset(Dir::Down),
        ];
        for cp in cands {
            if matches!(self.blocks.get(&cp), Some(Block::Custom { id, .. }) if is_living_coral_id(id))
                && !self.is_coral_hydrated(cp)
            {
                let dly = 60 + (splitmix64(&mut self.world_rng_state) % 40);
                self.schedule_tick(cp, TickKind::CoralDry, dly, 0);
            }
        }
    }

    /// Wave 20 Gap #1, #2, #5: Feed a mob (`amethyst_shard` -> dancing Allay duplication + 6000-GT CD;
    /// `cookie` -> Parrot Java instant kill vs Bedrock Fatal Poison V; seeds -> tame Parrot; carrot -> feed Rabbit).
    pub fn feed_mob(
        &mut self,
        entity_id: u32,
        item: &str,
    ) -> Result<(&'static str, Option<u32>, bool, u16, bool), String> {
        let Some(idx) = self.entities.iter().position(|e| e.alive && e.id == entity_id) else {
            return Err(format!("No alive entity with id {}", entity_id));
        };
        let (mob_type, epos) = match self.entities[idx].kind {
            EntityKind::Mob { mob_type, .. } => (mob_type, self.entities[idx].pos),
            _ => return Err(format!("Entity {} is not a Mob", entity_id)),
        };
        let clean = item.strip_prefix("minecraft:").unwrap_or(item).to_ascii_lowercase();
        let bp = Pos::new(epos[0].floor() as i32, epos[1].floor() as i32, epos[2].floor() as i32);
        match (mob_type, clean.as_str()) {
            (MobKind::Allay, "amethyst_shard") => {
                let (dancing, cd) = self
                    .entity_meta
                    .get(&entity_id)
                    .map(|m| (m.allay_dancing, m.allay_duplication_cooldown))
                    .unwrap_or((false, 0));
                if dancing && cd == 0 {
                    let new_id = self.next_entity_id;
                    self.next_entity_id += 1;
                    self.entities.push(Entity {
                        id: new_id,
                        pos: [epos[0] + 0.25, epos[1], epos[2]],
                        vel: [0.0, 0.05, 0.0],
                        kind: EntityKind::Mob {
                            mob_type: MobKind::Allay,
                            health: MobKind::Allay.max_health(),
                            max_health: MobKind::Allay.max_health(),
                            sheared: false,
                            baby: false,
                            ai_timer: 10,
                            fall_distance: 0.0,
                            hurt_cooldown: 0,
                            on_fire: 0,
                        },
                        age: 0,
                        on_ground: false,
                        alive: true,
                    });
                    let orig_meta = self.entity_meta.entry(entity_id).or_default();
                    orig_meta.allay_duplication_cooldown = 6000;
                    let clone_meta = self.entity_meta.entry(new_id).or_default();
                    clone_meta.allay_dancing = true;
                    clone_meta.allay_duplication_cooldown = 6000;
                    self.entity_meta_flags |= EM_HAS_STATUS;
                    self.entity_presence_mask |= EPM_MOB;
                    self.emit_vibration(bp, VIB_SHEAR);
                    Ok(("duplicated", Some(new_id), false, 0, true))
                } else {
                    Ok(("noop", None, false, 0, true))
                }
            }
            (MobKind::Parrot, "cookie") => {
                if self.rules.version.is_bedrock() {
                    let tamed = {
                        let meta = self.entity_meta.entry(entity_id).or_default();
                        meta.fatal_poison_ticks = 20000;
                        meta.parrot_tamed
                    };
                    self.entity_meta_flags |= EM_HAS_STATUS;
                    self.emit_vibration(bp, VIB_ENTITY_DAMAGE);
                    Ok(("fatal_poison", None, tamed, 20000, true))
                } else {
                    if let EntityKind::Mob { health, .. } = &mut self.entities[idx].kind {
                        *health = 0.0;
                    }
                    self.entities[idx].alive = false;
                    for (iname, cnt) in MobKind::Parrot.death_loot_sized(false, false, 1) {
                        let iid = self.next_entity_id;
                        self.next_entity_id += 1;
                        self.entities.push(Entity {
                            id: iid,
                            pos: [epos[0], epos[1] + 0.25, epos[2]],
                            vel: [0.0, 0.1, 0.0],
                            kind: EntityKind::Item { name: iname.into(), count: cnt },
                            age: 0,
                            on_ground: false,
                            alive: true,
                        });
                        self.entity_presence_mask |= EPM_ITEM;
                    }
                    self.emit_vibration(bp, VIB_ENTITY_DAMAGE);
                    Ok(("killed_by_cookie", None, false, 0, false))
                }
            }
            (MobKind::Parrot, s)
                if matches!(
                    s,
                    "wheat_seeds"
                        | "melon_seeds"
                        | "pumpkin_seeds"
                        | "beetroot_seeds"
                        | "torchflower_seeds"
                        | "pitcher_pod"
                        | "seeds"
                ) =>
            {
                if self.entity_meta.get(&entity_id).is_some_and(|m| m.parrot_tamed) {
                    return Ok(("noop", None, true, 0, true));
                }
                // One seed in ten tames it.
                let won = splitmix64(&mut self.world_rng_state) % 10 == 0;
                let meta = self.entity_meta.entry(entity_id).or_default();
                let action = if won { "tamed" } else { "fed" };
                meta.parrot_tamed = won;
                let fp_ticks = meta.fatal_poison_ticks;
                self.entity_meta_flags |= EM_HAS_STATUS | EM_HAS_LIVING;
                self.emit_vibration(bp, VIB_SHEAR);
                Ok((action, None, won, fp_ticks, true))
            }
            (MobKind::Rabbit, "carrot" | "golden_carrot" | "dandelion") => {
                let action = self.feed_animal(idx, mob_type, &clean).unwrap_or("noop");
                if action == "noop" {
                    return Ok((action, None, false, 0, true));
                }
                let meta = self.entity_meta.entry(entity_id).or_default();
                meta.rabbit_more_carrot_ticks = 0;
                self.entity_meta_flags |= EM_HAS_STATUS;
                self.emit_vibration(bp, VIB_SHEAR);
                Ok((action, None, false, 0, true))
            }
            (mount, food) if mount.is_mount() || mount == MobKind::Tadpole => {
                let action = self.feed_mount_or_tadpole(idx, mob_type, food).unwrap_or("noop");
                if action != "noop" {
                    self.emit_vibration(bp, VIB_SHEAR);
                }
                let tamed = self.entity_meta.get(&entity_id).is_some_and(|m| m.tamed);
                Ok((action, None, tamed, 0, true))
            }
            (animal, food) => {
                let action = self.feed_animal(idx, animal, food).unwrap_or("noop");
                if action != "noop" {
                    self.emit_vibration(bp, VIB_SHEAR);
                }
                let tamed = self.entity_meta.get(&entity_id).is_some_and(|m| m.tamed);
                Ok((action, None, tamed, 0, true))
            }
        }
    }

    /// Wave 20 Gap #4: Scoop an aquatic mob into a bucket (preserving `axolotl_variant` / `puffer_state`)
    /// or release one at `pos` (placing water if air in Overworld/End).
    pub fn bucket_mob(
        &mut self,
        action: &str,
        entity_id: Option<u32>,
        pos: Option<[f64; 3]>,
        mob_type: Option<&str>,
        variant: Option<u8>,
    ) -> Result<(u32, String, String, u8), String> {
        match action {
            "scoop" => {
                let eid = entity_id.ok_or("bucket_mob scoop requires 'entity_id'")?;
                let Some(idx) = self.entities.iter().position(|e| e.alive && e.id == eid) else {
                    return Err(format!("No alive entity with id {}", eid));
                };
                let mk = match self.entities[idx].kind {
                    EntityKind::Mob { mob_type, .. }
                        if matches!(mob_type, MobKind::Axolotl | MobKind::Pufferfish)
                            || mob_type.is_aquatic_mob() =>
                    {
                        mob_type
                    }
                    _ => return Err(format!("Entity {} cannot be bucketed", eid)),
                };
                let var = self
                    .entity_meta
                    .get(&eid)
                    .map(|m| if mk == MobKind::Axolotl { m.axolotl_variant } else { m.puffer_state })
                    .unwrap_or(0);
                self.entities.remove(idx);
                self.entity_presence_mask = compute_entity_presence_mask(&self.entities);
                let mname = mk.as_str().to_string();
                let bitem = format!("{}_bucket", mname);
                Ok((eid, mname, bitem, var))
            }
            "release" => {
                let rpos = pos.unwrap_or([0.5, 1.0, 0.5]);
                let mstr = mob_type.unwrap_or("axolotl");
                let mk = MobKind::from_str(mstr).ok_or_else(|| format!("unknown mob '{}'", mstr))?;
                let bp = Pos::new(rpos[0].floor() as i32, rpos[1].floor() as i32, rpos[2].floor() as i32);
                if self.environment.dimension != Dimension::Nether && get_block(&self.blocks, bp).is_air() {
                    self.set_block_sync(bp, Block::Fluid { kind: FluidKind::Water, level: 0 });
                    self.has_fluids = true;
                }
                let nid = self.next_entity_id;
                self.next_entity_id += 1;
                let hp = mk.max_health();
                self.entities.push(Entity {
                    id: nid,
                    pos: rpos,
                    vel: [0.0, 0.0, 0.0],
                    kind: EntityKind::Mob {
                        mob_type: mk,
                        health: hp,
                        max_health: hp,
                        sheared: false,
                        baby: false,
                        ai_timer: 10,
                        fall_distance: 0.0,
                        hurt_cooldown: 0,
                        on_fire: 0,
                    },
                    age: 0,
                    on_ground: false,
                    alive: true,
                });
                let var = variant.unwrap_or(0);
                if mk == MobKind::Axolotl {
                    let meta = self.entity_meta.entry(nid).or_default();
                    meta.axolotl_variant = var.min(4);
                    self.entity_meta_flags |= EM_HAS_STATUS;
                } else if mk == MobKind::Pufferfish && var > 0 {
                    let meta = self.entity_meta.entry(nid).or_default();
                    meta.puffer_state = var.min(2);
                    self.entity_meta_flags |= EM_HAS_STATUS;
                }
                self.entity_presence_mask = compute_entity_presence_mask(&self.entities);
                self.emit_vibration(bp, VIB_ENTITY_PLACE);
                Ok((nid, mk.as_str().into(), "bucket".into(), var))
            }
            other => Err(format!("Unknown bucket_mob action '{}' (expected 'scoop' or 'release')", other)),
        }
    }

    /// Wave 20 Gap #9: Launch a ballistic Trident with Impaling I-V (Java aquatic vs Bedrock wet!),
    /// Loyalty I-III return flight, and optional Channeling!
    pub fn launch_trident(
        &mut self,
        pos: [f64; 3],
        vel: [f64; 3],
        impaling: u8,
        loyalty: u8,
        channeling: bool,
        owner_pos: Option<[f64; 3]>,
    ) -> u32 {
        let id = self.next_entity_id;
        self.next_entity_id += 1;
        self.entities.push(Entity {
            id,
            pos,
            vel,
            kind: EntityKind::Projectile {
                kind: ProjectileKind::Trident,
                stuck: false,
            },
            age: 0,
            on_ground: false,
            alive: true,
        });
        let meta = self.entity_meta.entry(id).or_default();
        meta.trident_impaling = impaling.min(5);
        meta.trident_loyalty = loyalty.min(3);
        meta.trident_channeling = channeling;
        meta.trident_owner_pos = owner_pos.or(Some(pos));
        meta.trident_returning = false;
        meta.trident_returned = false;
        self.entity_meta_flags |= EM_HAS_STATUS;
        let bp = Pos::new(pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32);
        self.emit_vibration(bp, VIB_PROJECTILE_SHOOT);
        id
    }

    /// Wave 20 Gap #8: Shoot a Crossbow Arrow with Piercing I-IV (passes through `N + 1` mobs + bypasses Shields!),
    /// optional Java-only Spectral Arrow Glowing (200 GT), tipped potion effect, and flame!
    pub fn shoot_crossbow(
        &mut self,
        pos: [f64; 3],
        vel: [f64; 3],
        piercing: u8,
        spectral: bool,
        arrow_effect: Option<&str>,
        on_fire: bool,
    ) -> u32 {
        let id = self.next_entity_id;
        self.next_entity_id += 1;
        self.entities.push(Entity {
            id,
            pos,
            vel,
            kind: EntityKind::Arrow { stuck: false },
            age: 0,
            on_ground: false,
            alive: true,
        });
        let meta = self.entity_meta.entry(id).or_default();
        meta.arrow_piercing = piercing.min(4);
        meta.arrow_is_spectral = spectral;
        meta.arrow_on_fire = on_fire;
        if let Some(eff) = arrow_effect {
            meta.potion_effect = Some(eff.strip_prefix("minecraft:").unwrap_or(eff).to_string());
        }
        self.entity_meta_flags |= EM_HAS_STATUS;
        let bp = Pos::new(pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32);
        self.emit_vibration(bp, VIB_PROJECTILE_SHOOT);
        id
    }

    /// Wave 20 Gap #6/#7/#10b: Live-update `WorldEnvironment` fields (`biome`, `moon_phase`, `weather`,
    /// `time_of_day`, `difficulty`, `witch_hut`, `pillager_outpost`, `player_pos`, `player_mending_damage`).
    #[allow(clippy::too_many_arguments)]
    pub fn set_environment_fields(
        &mut self,
        biome: Option<&str>,
        moon_phase: Option<u8>,
        weather: Option<&str>,
        time_of_day: Option<u64>,
        difficulty: Option<&str>,
        witch_hut: Option<bool>,
        pillager_outpost: Option<bool>,
        player_pos: Option<[f64; 3]>,
        player_mending_damage: Option<u16>,
    ) -> Result<(), String> {
        if let Some(b) = biome {
            let parsed = Biome::from_str(b).ok_or_else(|| format!("Unknown biome '{}'", b))?;
            self.environment.biome = parsed;
            self.environment.snowy = parsed == Biome::SnowyPlains;
        }
        if let Some(mp) = moon_phase {
            self.environment.moon_phase = mp % 8;
        }
        if let Some(w) = weather {
            self.environment.weather = Weather::from_str(w).ok_or_else(|| format!("Unknown weather '{}'", w))?;
        }
        if let Some(tod) = time_of_day {
            self.environment.time_of_day = (tod % 24_000) as u32;
            self.world_time = tod;
        }
        if let Some(d) = difficulty {
            let low = d.to_ascii_lowercase();
            let norm: std::borrow::Cow<'static, str> = match low.as_str() {
                "peaceful" => std::borrow::Cow::Borrowed("peaceful"),
                "easy" => std::borrow::Cow::Borrowed("easy"),
                "normal" => std::borrow::Cow::Borrowed("normal"),
                "hard" => std::borrow::Cow::Borrowed("hard"),
                _ => return Err(format!("Unknown difficulty '{}'", d)),
            };
            self.environment.difficulty = norm;
        }
        if let Some(wh) = witch_hut {
            self.environment.witch_hut = wh;
        }
        if let Some(po) = pillager_outpost {
            self.environment.pillager_outpost = po;
        }
        if let Some(pp) = player_pos {
            self.environment.player_pos = Some(pp);
        }
        if let Some(md) = player_mending_damage {
            self.player_mending_damage = md;
        }
        self.light_cache_dirty = true;
        if self.has_daylight_detectors {
            let ch = self.sync_daylight_detectors();
            if !ch.is_empty() {
                self.propagate_instant(&ch, true);
            }
        }
        Ok(())
    }

    /// In water, or under open sky while it rains.
    fn is_wet_at(&self, pos: Pos) -> bool {
        get_block(&self.blocks, pos).is_water()
            || self.waterlogged.contains(&pos)
            || (self.environment.precipitation() == crate::world_logic::Precipitation::Rain
                && can_see_sky(&self.blocks, pos))
    }

    /// Apply direct melee/player damage to a mob entity:
    /// - `Creaking`: invulnerable (0 HP damage), spawns `resin_clump` near linked `creaking_heart` (100-GT cooldown)!
    /// - `Wither` during 220-GT initial charge-up: invulnerable (0 HP damage)!
    /// - `Guardian` / `ElderGuardian`: returns spikes thorns recoil (`2.0` Normal / `2.5` Hard)!
    /// - Fatal hits split Slime/MagmaCube (`2..=4` children) & drop `death_loot_sized` + `xp_value_sized`!
    pub fn damage_mob(&mut self, entity_id: u32, amount: f32) -> (f32, bool) {
        let (dealt, died, _) = self.damage_mob_ex(entity_id, amount);
        (dealt, died)
    }

    pub fn damage_mob_ex(&mut self, entity_id: u32, amount: f32) -> (f32, bool, f32) {
        let (dealt, died, thorns, _, _) = self.damage_mob_with_weapon(entity_id, amount, false);
        (dealt, died, thorns)
    }

    /// Wave 20 Gap #8: Weapon-aware `damage_mob`: raised Shield (`shield_raised_ticks >= 5 && shield_disabled_ticks == 0`)
    /// blocks incoming melee damage; `is_axe == true` disables the Shield for 100 GT (5 seconds)!
    pub fn damage_mob_with_weapon(
        &mut self,
        entity_id: u32,
        amount: f32,
        is_axe: bool,
    ) -> (f32, bool, f32, bool, u16) {
        self.damage_mob_from(entity_id, amount, is_axe, None)
    }

    /// [`Self::damage_mob_with_weapon`] with the mob that dealt the blow: a Warden turns on its attacker at once.
    pub fn damage_mob_from(
        &mut self,
        entity_id: u32,
        amount: f32,
        is_axe: bool,
        attacker: Option<u32>,
    ) -> (f32, bool, f32, bool, u16) {
        let idx = match self.entities.iter().position(|e| e.alive && e.id == entity_id) {
            Some(i) => i,
            None => return (0.0, false, 0.0, false, 0),
        };
        let (mob_type, max_health, sheared, baby, cooked, epos) = match self.entities[idx].kind {
            EntityKind::Mob { mob_type, max_health, sheared, baby, on_fire, .. } => (mob_type, max_health, sheared, baby, on_fire > 0, self.entities[idx].pos),
            _ => return (0.0, false, 0.0, false, 0),
        };
        let shield_up = self.entity_meta.get(&entity_id).map_or(false, |m| {
            m.offhand_item.as_deref() == Some("shield")
                && m.shield_raised_ticks >= 5
                && m.shield_disabled_ticks == 0
        });
        if shield_up && amount > 0.0 {
            if is_axe {
                let meta = self.entity_meta.entry(entity_id).or_default();
                meta.shield_disabled_ticks = 100;
                meta.shield_raised_ticks = 0;
                self.entity_meta_flags |= EM_HAS_STATUS;
                return (0.0, false, 0.0, true, 100);
            }
            return (0.0, false, 0.0, true, 0);
        }
        if mob_type == MobKind::Creaking {
            let (heart_opt, cd) = self
                .entity_meta
                .get(&entity_id)
                .map(|m| (m.creaking_heart_pos, m.resin_cooldown))
                .unwrap_or((None, 0));
            if let Some(hpos) = heart_opt {
                if cd == 0 {
                    let mut dirty_opt = if self.track_dirty { Some(&mut self.dirty_orig) } else { None };
                    let mut res_ch = Vec::new();
                    let placed = spawn_creaking_resin_near_heart(
                        hpos,
                        &mut self.blocks,
                        &mut self.world_rng_state,
                        &mut res_ch,
                        &mut dirty_opt,
                    );
                    if placed > 0 {
                        self.entity_meta.entry(entity_id).or_default().resin_cooldown = 100;
                        self.entity_meta_flags |= EM_HAS_STATUS;
                        for &rp in &res_ch {
                            self.sync_fast_cell_at(rp);
                        }
                        self.light_cache_dirty = true;
                        self.propagate_instant(&res_ch, true);
                    }
                }
            }
            return (0.0, false, 0.0, false, 0);
        }
        if mob_type == MobKind::Wither
            && self.entity_meta.get(&entity_id).map(|m| m.wither_invuln_ticks > 0).unwrap_or(false)
        {
            return (0.0, false, 0.0, false, 0);
        }
        let thorns_recoil = if matches!(mob_type, MobKind::Guardian | MobKind::ElderGuardian) {
            if self.environment.is_hard() { 2.5 } else { 2.0 }
        } else {
            0.0
        };
        let mut dmg = amount.max(0.0);
        if mob_type == MobKind::Armadillo
            && self.entity_meta.get(&entity_id).map(|m| m.armadillo_rolled).unwrap_or(false)
        {
            dmg = armadillo_shell_damage(dmg);
        } else if mob_type == MobKind::Shulker
            && self.entity_meta.get(&entity_id).map(|m| m.shulker_peek).unwrap_or(0) == 0
        {
            // Wave 18 Gap #5: Closed Shulker +20 natural armor (vanilla armor formula)!
            let eff_armor = (20.0_f32 - dmg / 2.0).clamp(4.0, 20.0);
            dmg *= 1.0 - (eff_armor / 25.0);
        }
        if let Some(m) = self.entity_meta.get(&entity_id).filter(|m| m.armor > 0.0) {
            dmg = crate::physics::mace_damage_after_armor(dmg as f64, m.armor as f64, m.armor_toughness as f64, 0) as f32;
        }
        // Record player-kill credit window (100 GT) for ZombifiedPiglin Java 26.1 vs 1.21.4 XP drop parity!
        if dmg > 0.0 {
            self.entity_meta.entry(entity_id).or_default().last_hurt_by_player_ticks = 100;
            self.entity_meta_flags |= EM_HAS_STATUS;
            if let (MobKind::Warden, Some(att)) = (mob_type, attacker) {
                let meta = self.entity_meta.entry(entity_id).or_default();
                meta.warden_anger = (meta.warden_anger + 100).min(WARDEN_MAX_ANGER);
                meta.warden_calm_ticks = 0;
                meta.warden_target = Some(att);
            }
            let hurt_at = Pos::new(epos[0].floor() as i32, epos[1].floor() as i32, epos[2].floor() as i32);
            self.emit_vibration_from(hurt_at, VIB_ENTITY_DAMAGE, Some(entity_id));
        }
        let mut died = false;
        if let EntityKind::Mob { health, hurt_cooldown, ai_timer, .. } = &mut self.entities[idx].kind {
            let _ = crate::physics::apply_damage_with_status(dmg, health, entity_id, false, &mut self.entity_meta);
            *hurt_cooldown = 10;
            if mob_type == MobKind::Shulker {
                *ai_timer = 0;
            }
            if *health <= 0.0 {
                if !crate::physics::try_totem_resurrection(
                    health,
                    entity_id,
                    epos[1],
                    self.rules,
                    &mut self.entity_meta,
                    &mut self.entity_meta_flags,
                ) {
                    died = true;
                }
            }
        }
        if !died {
            if mob_type == MobKind::Armadillo && amount > 0.0 {
                let meta = self.entity_meta.entry(entity_id).or_default();
                meta.armadillo_rolled = true;
                meta.armadillo_unroll_timer = 80;
                self.entity_meta_flags |= EM_HAS_STATUS;
            } else if mob_type == MobKind::Silverfish && amount > 0.0 {
                let meta = self.entity_meta.entry(entity_id).or_default();
                meta.silverfish_call_ticks = 20;
                self.entity_meta_flags |= EM_HAS_STATUS;
            } else if mob_type == MobKind::ZombifiedPiglin && amount > 0.0 {
                let _ = self.provoke_zombified_piglins(Some(entity_id), None, 600);
            } else if mob_type == MobKind::Camel && dmg > 0.0 {
                // A hurt camel gets up at once.
                if let Some(meta) = self.entity_meta.get_mut(&entity_id) {
                    meta.camel_sitting = false;
                    meta.camel_pose_ticks = 0;
                    meta.camel_rest_ticks = 0;
                }
            } else if mob_type == MobKind::Axolotl && dmg > 0.0 {
                let abp = Pos::new(epos[0].floor() as i32, epos[1].floor() as i32, epos[2].floor() as i32);
                let in_water = get_block(&self.blocks, abp).is_water() || self.waterlogged.contains(&abp);
                let rem_hp = match self.entities[idx].kind {
                    EntityKind::Mob { health, .. } => health,
                    _ => 0.0,
                };
                if in_water && (rem_hp <= 7.0 || (splitmix64(&mut self.world_rng_state) % 3) == 0) {
                    let meta = self.entity_meta.entry(entity_id).or_default();
                    meta.play_dead_ticks = 200;
                    meta.regeneration_ticks = meta.regeneration_ticks.max(200);
                    self.entity_meta_flags |= EM_HAS_STATUS;
                }
            }
        }
        if died {
            let has_death_fx = self.entity_meta.get(&entity_id).map_or(false, |m| {
                m.oozing_ticks > 0 || m.weaving_ticks > 0 || m.wind_charged_ticks > 0
            });
            if !has_death_fx {
                self.entities[idx].alive = false;
                let split_sz = MobKind::slime_size_of(max_health, self.entity_meta.get(&entity_id));
                if matches!(mob_type, MobKind::Slime | MobKind::MagmaCube) && split_sz > 1 {
                    let mut split_kids = Vec::new();
                    spawn_slime_split_children(
                        mob_type,
                        epos,
                        split_sz,
                        &mut self.next_entity_id,
                        &mut self.entity_meta,
                        &mut self.world_rng_state,
                        &mut split_kids,
                    );
                    self.entities.extend(split_kids);
                }
                for (item_name, cnt) in mob_type.death_loot_sized(sheared, cooked, split_sz) {
                    let iid = self.next_entity_id;
                    self.next_entity_id += 1;
                    self.entities.push(Entity {
                        id: iid,
                        pos: [epos[0], epos[1] + 0.35, epos[2]],
                        vel: [0.0, 0.12, 0.0],
                        kind: EntityKind::Item { name: item_name.into(), count: cnt },
                        age: 0,
                        on_ground: false,
                        alive: true,
                    });
                    self.entity_presence_mask |= EPM_ITEM;
                }
                if mob_type.is_mount() {
                    let drops = self.entity_meta.get(&entity_id).map(EntityMeta::mount_drops).unwrap_or_default();
                    for (name, count) in drops {
                        let iid = self.next_entity_id;
                        self.next_entity_id += 1;
                        self.entities.push(Entity {
                            id: iid,
                            pos: [epos[0], epos[1] + 0.35, epos[2]],
                            vel: [0.0, 0.12, 0.0],
                            kind: EntityKind::Item { name, count },
                            age: 0,
                            on_ground: false,
                            alive: true,
                        });
                        self.entity_presence_mask |= EPM_ITEM;
                    }
                }
                // Wave 18 Gap #1: Witch mid-drink held potion drop on player kill!
                if mob_type == MobKind::Witch {
                    if let Some(pot) = self.entity_meta.get(&entity_id)
                        .filter(|m| m.witch_drink_ticks > 0)
                        .and_then(|m| m.witch_drinking_potion.clone())
                    {
                        let pid = self.next_entity_id;
                        self.next_entity_id += 1;
                        self.entities.push(Entity {
                            id: pid,
                            pos: [epos[0], epos[1] + 0.35, epos[2]],
                            vel: [0.0, 0.12, 0.0],
                            kind: EntityKind::Item { name: format!("potion_{}", pot), count: 1 },
                            age: 0,
                            on_ground: false,
                            alive: true,
                        });
                        self.entity_presence_mask |= EPM_ITEM;
                    }
                }
                // Wave 18 Gap #9: Enderman held block drop on player kill!
                if mob_type == MobKind::Enderman {
                    if let Some(held) = self.entity_meta.get(&entity_id).and_then(|m| m.enderman_held_block.clone()) {
                        let hid = self.next_entity_id;
                        self.next_entity_id += 1;
                        self.entities.push(Entity {
                            id: hid,
                            pos: [epos[0], epos[1] + 0.35, epos[2]],
                            vel: [0.0, 0.12, 0.0],
                            kind: EntityKind::Item { name: held, count: 1 },
                            age: 0,
                            on_ground: false,
                            alive: true,
                        });
                        self.entity_presence_mask |= EPM_ITEM;
                    }
                }
                // Wave 18 Gap #4: Player-killed ZombifiedPiglin drops gold_ingot + 5 (adult) / 12 (baby) XP across ALL versions!
                let xp = if mob_type == MobKind::ZombifiedPiglin {
                    let gid = self.next_entity_id;
                    self.next_entity_id += 1;
                    self.entities.push(Entity {
                        id: gid,
                        pos: [epos[0], epos[1] + 0.35, epos[2]],
                        vel: [0.0, 0.12, 0.0],
                        kind: EntityKind::Item { name: "gold_ingot".into(), count: 1 },
                        age: 0,
                        on_ground: false,
                        alive: true,
                    });
                    self.entity_presence_mask |= EPM_ITEM;
                    if baby { 12 } else { 5 }
                } else {
                    mob_type.xp_value_sized(split_sz)
                };
                if xp > 0 {
                    let xid = self.next_entity_id;
                    self.next_entity_id += 1;
                    self.entities.push(Entity {
                        id: xid,
                        pos: [epos[0], epos[1] + 0.35, epos[2]],
                        vel: [0.0, 0.12, 0.0],
                        kind: EntityKind::XpOrb { value: xp },
                        age: 0,
                        on_ground: false,
                        alive: true,
                    });
                }
            }
        }
        (dmg, died, thorns_recoil, false, 0)
    }

    /// Wave 18 Gap #4: Provoke a `ZombifiedPiglin` (or center `pos`) cascading anger across `35x10x35` (`±17.5, ±5, ±17.5`).
    pub fn provoke_zombified_piglins(
        &mut self,
        entity_id: Option<u32>,
        pos: Option<Pos>,
        anger_ticks: u16,
    ) -> Result<Vec<u32>, String> {
        let center = if let Some(eid) = entity_id {
            let Some(e) = self.entities.iter().find(|e| e.alive && e.id == eid) else {
                return Err(format!("No alive entity with id {}", eid));
            };
            e.pos
        } else if let Some(p) = pos {
            [p.x as f64 + 0.5, p.y as f64 + 0.5, p.z as f64 + 0.5]
        } else {
            return Err("provoke_zombified_piglins requires entity_id or pos".into());
        };
        let dur = anger_ticks.max(1);
        let mut angered = Vec::new();
        for e in &self.entities {
            if !e.alive {
                continue;
            }
            if matches!(e.kind, EntityKind::Mob { mob_type: MobKind::ZombifiedPiglin, .. }) {
                if (e.pos[0] - center[0]).abs() <= 17.5
                    && (e.pos[1] - center[1]).abs() <= 5.0
                    && (e.pos[2] - center[2]).abs() <= 17.5
                {
                    let m = self.entity_meta.entry(e.id).or_default();
                    m.zombified_piglin_anger = m.zombified_piglin_anger.max(dur);
                    angered.push(e.id);
                }
            }
        }
        if !angered.is_empty() {
            self.entity_meta_flags |= EM_HAS_STATUS;
        }
        Ok(angered)
    }

    /// Wave 18 Gap #10: Eat 1 slice of a `cake` or `*_candle_cake` at `pos`!
    /// Pops candle item off `*_candle_cake` -> `cake[bites="1"]`; steps `bites` `0..=6` (`14->12->...->2->0`) & removes block on 7th bite!
    pub fn eat_cake(&mut self, pos: Pos) -> Result<(u8, u8, Option<String>, bool), String> {
        let Some(blk) = self.blocks.get(&pos).cloned() else {
            return Err(format!("No block at {}", pos));
        };
        let (is_candle_cake, popped_candle, cur_bites) = match &blk {
            Block::Custom { id, props, .. } if id == "cake" => {
                let b = props.get("bites").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
                (false, None, b)
            }
            Block::Custom { id, .. } if id == "candle_cake" || id.ends_with("_candle_cake") => {
                let cname = id.strip_suffix("_cake").unwrap_or("candle").to_string();
                (true, Some(cname), 0)
            }
            _ => return Err(format!("No cake or candle_cake at {}", pos)),
        };
        if let Some(ref cname) = popped_candle {
            let cid = self.next_entity_id;
            self.next_entity_id += 1;
            self.entities.push(Entity {
                id: cid,
                pos: [pos.x as f64 + 0.5, pos.y as f64 + 0.65, pos.z as f64 + 0.5],
                vel: [0.0, 0.12, 0.0],
                kind: EntityKind::Item { name: cname.clone(), count: 1 },
                age: 0,
                on_ground: false,
                alive: true,
            });
            self.entity_presence_mask |= EPM_ITEM;
        }
        let next_bites = cur_bites + 1;
        let (final_bites, signal, eaten_all) = if !is_candle_cake && next_bites >= 7 {
            self.remove_block_sync(pos);
            (7u8, 0u8, true)
        } else {
            let mut np = BTreeMap::new();
            np.insert("bites".into(), next_bites.to_string());
            self.set_block_sync(pos, Block::custom("cake", np));
            let sig = (7u8.saturating_sub(next_bites)) * 2;
            (next_bites, sig, false)
        };
        self.light_cache_dirty = true;
        self.propagate_instant(&[pos], true);
        self.emit_vibration(pos, VIB_BLOCK_CHANGE);
        Ok((final_bites, signal, popped_candle, eaten_all))
    }

    /// Wave 18 Gap #5: Set `Shulker` shell peek (`0` = closed +20 armor & deflects projectiles, `100` = open firing ShulkerBullet).
    pub fn set_shulker_peek(&mut self, entity_id: u32, peek: u8) -> Result<(u8, u8), String> {
        let Some(ent) = self.entities.iter().find(|e| e.alive && e.id == entity_id) else {
            return Err(format!("No alive entity with id {}", entity_id));
        };
        if !matches!(ent.kind, EntityKind::Mob { mob_type: MobKind::Shulker, .. }) {
            return Err(format!("Entity {} is not a Shulker", entity_id));
        }
        let clamped = peek.min(100);
        self.entity_meta.entry(entity_id).or_default().shulker_peek = clamped;
        if clamped > 0 {
            self.entity_meta_flags |= EM_HAS_STATUS;
        }
        let armor_bonus = if clamped == 0 { 20 } else { 0 };
        Ok((clamped, armor_bonus))
    }

    /// Wave 18 Gap #9: Enderman `#enderman_holdable` block `pickup` / `place` (enforces Mojang holdable tag & fires Observers!).
    pub fn enderman_block(
        &mut self,
        entity_id: u32,
        action: &str,
        pos: Option<Pos>,
    ) -> Result<(Option<String>, bool), String> {
        let Some(ent) = self.entities.iter().find(|e| e.alive && e.id == entity_id) else {
            return Err(format!("No alive entity with id {}", entity_id));
        };
        if !matches!(ent.kind, EntityKind::Mob { mob_type: MobKind::Enderman, .. }) {
            return Err(format!("Entity {} is not an Enderman", entity_id));
        }
        let target_pos = pos.unwrap_or_else(|| ent.block_pos().offset(Dir::East));
        let act = action.to_ascii_lowercase();
        let is_holdable = |id: &str| -> bool {
            matches!(
                id,
                "grass_block" | "dirt" | "coarse_dirt" | "podzol" | "rooted_dirt" | "mud" | "mycelium"
                    | "sand" | "red_sand" | "gravel" | "clay" | "tnt" | "melon" | "pumpkin"
                    | "carved_pumpkin" | "cactus" | "red_mushroom" | "brown_mushroom"
                    | "crimson_fungus" | "warped_fungus" | "crimson_nylium" | "warped_nylium"
                    | "crimson_roots" | "warped_roots" | "poppy" | "dandelion" | "blue_orchid"
                    | "allium" | "azure_bluet" | "oxeye_daisy" | "cornflower" | "lily_of_the_valley"
                    | "wither_rose" | "torchflower" | "moss_block"
            ) || id.ends_with("_tulip")
        };
        if act == "pickup" {
            let cur_held = self.entity_meta.get(&entity_id).and_then(|m| m.enderman_held_block.clone());
            if cur_held.is_some() {
                return Ok((cur_held, false));
            }
            let Some(blk) = self.blocks.get(&target_pos).cloned() else {
                return Ok((None, false));
            };
            let picked_id: Option<String> = match &blk {
                Block::Solid { material: Material::Dirt } => Some("dirt".into()),
                Block::Solid { material: Material::GrassBlock } => Some("grass_block".into()),
                Block::Falling { kind: GravityKind::Sand } => Some("sand".into()),
                Block::Falling { kind: GravityKind::Gravel } => Some("gravel".into()),
                Block::Tnt => Some("tnt".into()),
                Block::Custom { id, .. } if is_holdable(id) => Some(id.clone()),
                _ => None,
            };
            if let Some(pid) = picked_id {
                self.remove_block_sync(target_pos);
                self.entity_meta.entry(entity_id).or_default().enderman_held_block = Some(pid.clone());
                self.entity_meta_flags |= EM_HAS_STATUS;
                self.light_cache_dirty = true;
                self.propagate_instant(&[target_pos], true);
                self.emit_vibration(target_pos, VIB_BLOCK_DESTROY);
                Ok((Some(pid), true))
            } else {
                Ok((None, false))
            }
        } else if act == "place" {
            let Some(held) = self.entity_meta.get(&entity_id).and_then(|m| m.enderman_held_block.clone()) else {
                return Ok((None, false));
            };
            if !get_block(&self.blocks, target_pos).is_air()
                || !get_block(&self.blocks, target_pos.offset(Dir::Down)).has_sturdy_top_in(self.rules)
            {
                return Ok((Some(held), false));
            }
            let placed = match held.as_str() {
                "tnt" => Block::Tnt,
                "sand" => Block::Falling { kind: GravityKind::Sand },
                "gravel" => Block::Falling { kind: GravityKind::Gravel },
                _ => Block::custom(held.clone(), BTreeMap::new()),
            };
            self.set_block_sync(target_pos, placed);
            if let Some(m) = self.entity_meta.get_mut(&entity_id) {
                m.enderman_held_block = None;
            }
            self.light_cache_dirty = true;
            self.propagate_instant(&[target_pos], true);
            self.emit_vibration(target_pos, VIB_BLOCK_PLACE);
            Ok((None, true))
        } else {
            Err(format!("Unknown enderman_block action '{}' (expected 'pickup' or 'place')", action))
        }
    }

    /// Wave 18 Gap #10: Direct Composter deposit using exact 1.20/1.21 `composter_fill_percent` table (incl. torchflower/pitcher/seagrass/petals!).
    pub fn compost_item(&mut self, pos: Pos, item: &str) -> Result<(u8, u8, bool), String> {
        let cur_lvl = match self.blocks.get(&pos) {
            Some(Block::Container { kind: ContainerKind::Composter, signal, .. }) => *signal,
            Some(Block::Custom { id, props, .. }) if id == "composter" => {
                props.get("level").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0)
            }
            _ => return Err(format!("No composter at {}", pos)),
        };
        let Some(pct) = composter_fill_percent(item) else {
            return Err(format!("Item '{}' is not compostable", item));
        };
        if cur_lvl >= 7 {
            return Ok((pct, cur_lvl, false));
        }
        let roll = (splitmix64(&mut self.world_rng_state) % 100) as u8;
        let increased = cur_lvl == 0 || roll < pct;
        let next_lvl = if increased { (cur_lvl + 1).min(7) } else { cur_lvl };
        if increased {
            self.note_dirty_before(pos);
            match self.blocks.get_mut(&pos) {
                Some(Block::Container { signal, .. }) => *signal = next_lvl,
                Some(Block::Custom { props, .. }) => {
                    props.insert("level".into(), next_lvl.to_string());
                }
                _ => {}
            }
            self.sync_fast_cell_at(pos);
            if next_lvl == 7 {
                self.schedule_tick(pos, TickKind::ComposterReady, 20, 0);
            }
            self.propagate_instant(&[pos], true);
            self.emit_vibration(pos, VIB_BLOCK_CHANGE);
        }
        Ok((pct, next_lvl, increased))
    }

    /// Wave 19 RPC #1: Launch a Lingering Potion / Dragon Fireball OR harvest `"dragon_breath"` with `glass_bottle`!
    pub fn launch_lingering(
        &mut self,
        action: &str,
        kind: &str,
        pos: [f64; 3],
        vel: [f64; 3],
        potion: &str,
    ) -> Result<(Option<u32>, Option<String>, Option<f64>), String> {
        if action == "bottle_breath" {
            let mut harvested_rad: Option<f64> = None;
            for ent in &mut self.entities {
                if !ent.alive { continue; }
                if let EntityKind::AreaEffectCloud { ref mut radius, is_dragon_breath: true, .. } = ent.kind {
                    let d2 = (ent.pos[0] - pos[0]).powi(2)
                        + (ent.pos[1] - pos[1]).powi(2)
                        + (ent.pos[2] - pos[2]).powi(2);
                    if d2 <= 9.0 {
                        *radius -= 0.5;
                        let r_after = (*radius).max(0.0) as f64;
                        if *radius < 0.5 {
                            ent.alive = false;
                        }
                        harvested_rad = Some(r_after);
                        break;
                    }
                }
            }
            if let Some(ra) = harvested_rad {
                self.entities.retain(|e| e.alive);
                self.entity_presence_mask = compute_entity_presence_mask(&self.entities);
                return Ok((None, Some("dragon_breath".into()), Some(ra)));
            }
            return Ok((None, None, None));
        }
        let pk = match kind {
            "dragon_fireball" => ProjectileKind::DragonFireball,
            "lingering_potion" => ProjectileKind::LingeringPotion,
            _ => return Err(format!("Unknown lingering projectile kind '{}'", kind)),
        };
        let id = self.next_entity_id;
        self.next_entity_id += 1;
        self.entities.push(Entity {
            id,
            pos,
            vel,
            kind: EntityKind::Projectile { kind: pk, stuck: false },
            age: 0,
            on_ground: false,
            alive: true,
        });
        if pk == ProjectileKind::LingeringPotion {
            let clean = potion.strip_prefix("minecraft:").unwrap_or(potion).to_string();
            self.entity_meta.entry(id).or_default().potion_effect = Some(clean);
            self.entity_meta_flags |= EM_HAS_STATUS;
        }
        Ok((Some(id), None, None))
    }

    /// Wave 19 RPC #2: Bedrock-exclusive Potion Cauldron (`pour_potion`, `bottle_potion`, `dip_arrows`) + universal water/dye washing!
    pub fn interact_cauldron(
        &mut self,
        pos: Pos,
        action: &str,
        potion: Option<&str>,
        arrow_count: u8,
    ) -> Result<(bool, String, u8, Option<String>, bool, Option<String>, u16, u8), String> {
        let cur = get_block(&self.blocks, pos).clone();
        let (cur_kind, cur_lvl, cur_pot) = match &cur {
            Block::Custom { id, props, .. }
                if matches!(id.as_str(), "cauldron" | "water_cauldron" | "lava_cauldron" | "powder_snow_cauldron" | "potion_cauldron") =>
            {
                let lvl = if id == "cauldron" {
                    0
                } else if id == "lava_cauldron" {
                    3
                } else {
                    props.get("level").and_then(|s| s.parse::<u8>().ok()).unwrap_or(1).min(3)
                };
                let pot = props.get("potion").cloned();
                (id.clone(), lvl, pot)
            }
            Block::Container { kind: ContainerKind::Cauldron, signal, .. } => {
                let lvl = (*signal).min(3);
                let kind_str = if lvl > 0 { "water_cauldron" } else { "cauldron" };
                (kind_str.to_string(), lvl, None)
            }
            _ => return Err(format!("No cauldron at {}", pos)),
        };

        let is_potion_op = matches!(action, "pour_potion" | "bottle_potion" | "dip_arrows");
        if is_potion_op && !self.rules.bedrock_potion_cauldron {
            let ss = cur.analog_output().unwrap_or(0);
            return Ok((false, cur_kind, cur_lvl, cur_pot, false, None, 0, ss));
        }

        let mut new_kind = cur_kind.clone();
        let mut new_lvl = cur_lvl;
        let mut new_pot = cur_pot.clone();
        let mut evaporated = false;
        let mut ret_item: Option<String> = None;
        let mut ret_cnt: u16 = 0;

        match action {
            "pour_potion" => {
                let p_in = potion
                    .unwrap_or("swiftness")
                    .strip_prefix("minecraft:")
                    .unwrap_or(potion.unwrap_or("swiftness"))
                    .strip_prefix("potion_")
                    .unwrap_or(potion.unwrap_or("swiftness"))
                    .to_string();
                if cur_kind == "cauldron" || cur_lvl == 0 {
                    new_kind = "potion_cauldron".into();
                    new_lvl = 1;
                    new_pot = Some(p_in);
                    ret_item = Some("glass_bottle".into());
                    ret_cnt = 1;
                } else if cur_kind == "potion_cauldron" && cur_pot.as_deref() == Some(p_in.as_str()) {
                    if cur_lvl < 3 {
                        new_lvl = cur_lvl + 1;
                        ret_item = Some("glass_bottle".into());
                        ret_cnt = 1;
                    }
                } else {
                    // Cross-potion fizz evaporation -> empty cauldron!
                    new_kind = "cauldron".into();
                    new_lvl = 0;
                    new_pot = None;
                    evaporated = true;
                    ret_item = Some("glass_bottle".into());
                    ret_cnt = 1;
                }
            }
            "bottle_potion" => {
                if cur_kind == "potion_cauldron" && cur_lvl > 0 {
                    let pname = cur_pot.clone().unwrap_or_else(|| "swiftness".into());
                    new_lvl = cur_lvl - 1;
                    if new_lvl == 0 {
                        new_kind = "cauldron".into();
                        new_pot = None;
                    }
                    ret_item = Some(format!("potion_{}", pname));
                    ret_cnt = 1;
                }
            }
            "dip_arrows" | "dip_arrow" => {
                if cur_kind == "potion_cauldron" && cur_lvl > 0 {
                    let pname = cur_pot.clone().unwrap_or_else(|| "swiftness".into());
                    let want = arrow_count.clamp(1, 64);
                    let max_for_lvl: u8 = match cur_lvl {
                        1 => 16,
                        2 => 32,
                        _ => 64,
                    };
                    let tipped = want.min(max_for_lvl);
                    let layers_used: u8 = if tipped <= 16 { 1 } else if tipped <= 32 { 2 } else { 3 };
                    new_lvl = cur_lvl.saturating_sub(layers_used);
                    if new_lvl == 0 {
                        new_kind = "cauldron".into();
                        new_pot = None;
                    }
                    ret_item = Some(format!("tipped_arrow_{}", pname));
                    ret_cnt = tipped as u16;
                }
            }
            "fill_water" => {
                new_kind = "water_cauldron".into();
                new_lvl = 3;
                new_pot = None;
                ret_item = Some("bucket".into());
                ret_cnt = 1;
            }
            "empty_water" => {
                if cur_kind == "water_cauldron" && cur_lvl == 3 {
                    new_kind = "cauldron".into();
                    new_lvl = 0;
                    new_pot = None;
                    ret_item = Some("water_bucket".into());
                    ret_cnt = 1;
                }
            }
            "wash_dye" => {
                if cur_kind == "water_cauldron" && cur_lvl > 0 {
                    new_lvl = cur_lvl - 1;
                    if new_lvl == 0 {
                        new_kind = "cauldron".into();
                    }
                    ret_item = Some("washed_item".into());
                    ret_cnt = 1;
                }
            }
            _ => return Err(format!("Unknown cauldron action '{}'", action)),
        }

        let mut props = BTreeMap::new();
        if new_lvl > 0 && new_kind != "cauldron" && new_kind != "lava_cauldron" {
            props.insert("level".into(), new_lvl.to_string());
        }
        if let Some(ref p) = new_pot {
            props.insert("potion".into(), p.clone());
        }
        let next_blk = Block::custom(new_kind.clone(), props);
        let ss = next_blk.analog_output().unwrap_or(0);
        if next_blk != cur {
            self.set_block_sync(pos, next_blk);
            self.propagate_instant(&[pos], true);
            self.emit_vibration(pos, VIB_BLOCK_CHANGE);
        }
        Ok((true, new_kind, new_lvl, new_pot, evaporated, ret_item, ret_cnt, ss))
    }

    /// Wave 19 RPC #3: Harvest a `beehive`/`bee_nest` with campfire-smoke pacification (`source = "player" | "dispenser"`).
    /// Dispenser harvest NEVER angers bees even without a campfire; Player harvest without campfire angers bees within 8 blocks!
    pub fn harvest_beehive(
        &mut self,
        pos: Pos,
        tool: &str,
        source: &str,
    ) -> Result<(bool, Option<Pos>, u8, String, u8, u32), String> {
        let cur_lvl = match self.blocks.get(&pos) {
            Some(Block::Custom { id, props, .. }) if id == "beehive" || id == "bee_nest" => {
                props.get("honey_level").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0)
            }
            _ => return Err(format!("No beehive or bee_nest at {}", pos)),
        };
        let campfire_pos = crate::physics::is_beehive_pacified(&self.blocks, pos);
        let pacified = campfire_pos.is_some();
        if cur_lvl < 5 {
            return Ok((pacified, campfire_pos, cur_lvl, String::new(), 0, 0));
        }
        let (item, cnt): (&str, u8) = match tool {
            "shears" => ("honeycomb", 3),
            "glass_bottle" => ("honey_bottle", 1),
            _ => return Err(format!("Unknown beehive harvest tool '{}' (expected 'shears' or 'glass_bottle')", tool)),
        };
        self.note_dirty_before(pos);
        if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&pos) {
            props.insert("honey_level".into(), "0".into());
        }
        self.sync_fast_cell_at(pos);
        let mut angered = 0u32;
        if source != "dispenser" && !pacified {
            let hc = pos.center();
            for e in &self.entities {
                if !e.alive { continue; }
                if matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Bee, .. }) {
                    let dx = e.pos[0] - hc[0];
                    let dy = e.pos[1] - hc[1];
                    let dz = e.pos[2] - hc[2];
                    if dx * dx + dy * dy + dz * dz <= 64.0 {
                        let bm = self.entity_meta.entry(e.id).or_default();
                        bm.bee_angry_ticks = 600;
                        angered += 1;
                    }
                }
            }
            if angered > 0 {
                self.entity_meta_flags |= EM_HAS_STATUS;
            }
        }
        self.propagate_instant(&[pos], true);
        self.emit_vibration(pos, if tool == "shears" { VIB_SHEAR } else { VIB_ACTIVATE });
        Ok((pacified, campfire_pos, 0, item.into(), cnt, angered))
    }

    /// Wave 19 RPC #4: Chiseled Bookshelf slot-indexed (`0..=5`) insert/extract (`last_interacted_slot 1..=6` persists!)
    /// OR Lectern `place_book` / `take_book` / `turn_page` with exact `1 + ((page-1)*14)/(total_pages-1)` formula & 2-GT pulse!
    pub fn interact_bookshelf(
        &mut self,
        pos: Pos,
        slot: Option<u8>,
        book: Option<&str>,
        lectern_action: Option<&str>,
        page: Option<u16>,
        total_pages: Option<u16>,
    ) -> Result<(String, String, Option<u8>, Option<u8>, Option<u16>, Option<u16>, Option<String>, u8, bool), String> {
        let cur = get_block(&self.blocks, pos).clone();
        match cur {
            Block::Custom { ref id, .. } if id == "chiseled_bookshelf" => {
                if !self.rules.has_chiseled_bookshelf {
                    let ss = cur.analog_output().unwrap_or(0);
                    return Ok(("chiseled_bookshelf".into(), "unsupported".into(), slot, None, None, None, None, ss, false));
                }
                let sidx = slot.unwrap_or(0).min(5);
                let inv = self.inventories.entry(pos).or_insert_with(|| Inventory::new(6));
                if inv.slots.len() < 6 {
                    inv.slots.resize(6, None);
                }
                let (action_done, item_ret, occupied_now) = if let Some(taken) = inv.slots[sidx as usize].take() {
                    ("extract".to_string(), Some(taken.item), false)
                } else {
                    let bname = book.unwrap_or("book").strip_prefix("minecraft:").unwrap_or(book.unwrap_or("book"));
                    let valid = matches!(
                        bname,
                        "book" | "written_book" | "writable_book" | "enchanted_book" | "knowledge_book"
                    );
                    if !valid {
                        return Err(format!("Item '{}' is not a valid bookshelf book", bname));
                    }
                    inv.slots[sidx as usize] = Some(crate::storage::ItemStack::new(bname, 1));
                    ("insert".to_string(), Some(bname.to_string()), true)
                };
                let last_slot = sidx + 1;
                self.note_dirty_before(pos);
                if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&pos) {
                    props.insert(format!("slot_{}_occupied", sidx), if occupied_now { "true" } else { "false" }.into());
                    props.insert("last_interacted_slot".into(), last_slot.to_string());
                }
                self.sync_fast_cell_at(pos);
                self.propagate_instant(&[pos], true);
                self.emit_vibration(pos, VIB_BLOCK_CHANGE);
                let ss = get_block(&self.blocks, pos).analog_output().unwrap_or(last_slot);
                Ok((
                    "chiseled_bookshelf".into(),
                    action_done,
                    Some(sidx),
                    Some(last_slot),
                    None,
                    None,
                    item_ret,
                    ss,
                    false,
                ))
            }
            Block::Custom { ref id, .. } if id == "lectern" => {
                let act = lectern_action.unwrap_or("turn_page");
                match act {
                    "place_book" => {
                        let tp = total_pages.unwrap_or(15).max(1);
                        let pg = page.unwrap_or(1).clamp(1, tp);
                        let ss: u8 = if tp <= 1 {
                            15
                        } else {
                            (1 + (((pg - 1) as u32) * 14) / ((tp - 1) as u32)).min(15) as u8
                        };
                        self.note_dirty_before(pos);
                        if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&pos) {
                            props.insert("has_book".into(), "true".into());
                            props.insert("page".into(), pg.to_string());
                            props.insert("total_pages".into(), tp.to_string());
                            props.insert("signal".into(), ss.to_string());
                            props.insert("powered".into(), "false".into());
                        }
                        self.sync_fast_cell_at(pos);
                        self.propagate_instant(&[pos], true);
                        self.emit_vibration(pos, VIB_BLOCK_CHANGE);
                        Ok(("lectern".into(), "place_book".into(), None, None, Some(pg), Some(tp), Some(book.unwrap_or("written_book").into()), ss, false))
                    }
                    "take_book" => {
                        self.note_dirty_before(pos);
                        if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&pos) {
                            props.insert("has_book".into(), "false".into());
                            props.remove("page");
                            props.remove("total_pages");
                            props.insert("signal".into(), "0".into());
                            props.insert("powered".into(), "false".into());
                        }
                        self.sync_fast_cell_at(pos);
                        self.propagate_instant(&[pos], true);
                        self.emit_vibration(pos, VIB_BLOCK_CHANGE);
                        Ok(("lectern".into(), "take_book".into(), None, None, None, None, Some("written_book".into()), 0, false))
                    }
                    "turn_page" => {
                        let existing_tp = match self.blocks.get(&pos) {
                            Some(Block::Custom { props, .. }) => props
                                .get("total_pages")
                                .or_else(|| props.get("pages"))
                                .and_then(|s| s.parse::<u16>().ok())
                                .unwrap_or(15),
                            _ => 15,
                        };
                        let tp = total_pages.unwrap_or(existing_tp).max(1);
                        let pg = page.unwrap_or(1).clamp(1, tp);
                        let ss: u8 = if tp <= 1 {
                            15
                        } else {
                            (1 + (((pg - 1) as u32) * 14) / ((tp - 1) as u32)).min(15) as u8
                        };
                        if let Some(Block::Custom { props, .. }) = self.blocks.get_mut(&pos) {
                            props.insert("page".into(), pg.to_string());
                            props.insert("total_pages".into(), tp.to_string());
                        }
                        self.turn_lectern_page(pos, ss);
                        Ok(("lectern".into(), "turn_page".into(), None, None, Some(pg), Some(tp), None, ss, true))
                    }
                    _ => Err(format!("Unknown lectern_action '{}'", act)),
                }
            }
            Block::Container { kind: ContainerKind::Lectern, .. } => {
                let act = lectern_action.unwrap_or("turn_page");
                let tp = total_pages.unwrap_or(15).max(1);
                let pg = page.unwrap_or(1).clamp(1, tp);
                let ss: u8 = if act == "take_book" {
                    0
                } else if tp <= 1 {
                    15
                } else {
                    (1 + (((pg - 1) as u32) * 14) / ((tp - 1) as u32)).min(15) as u8
                };
                if act == "turn_page" {
                    self.turn_lectern_page(pos, ss);
                    Ok(("lectern".into(), "turn_page".into(), None, None, Some(pg), Some(tp), None, ss, true))
                } else {
                    self.note_dirty_before(pos);
                    if let Some(Block::Container { signal, items, .. }) = self.blocks.get_mut(&pos) {
                        *signal = ss;
                        *items = 0;
                    }
                    self.sync_fast_cell_at(pos);
                    self.propagate_instant(&[pos], true);
                    Ok(("lectern".into(), act.into(), None, None, if act == "take_book" { None } else { Some(pg) }, if act == "take_book" { None } else { Some(tp) }, None, ss, false))
                }
            }
            _ => Err(format!("No chiseled_bookshelf or lectern at {}", pos)),
        }
    }

    /// Wave 19 RPC #5: Trigger Mob Combat mechanics (`equip_totem`, `shield_block_ravager`, `trigger_goat_ram`, `cast_evoker_spell`, `ignite_creeper`).
    pub fn trigger_mob_combat(
        &mut self,
        entity_id: u32,
        action: &str,
        target_pos: Option<[f64; 3]>,
        spell: Option<&str>,
        deterministic_stun: bool,
    ) -> Result<(Vec<u32>, u16, u16, Option<String>), String> {
        let Some(ei) = self.entities.iter().position(|e| e.alive && e.id == entity_id) else {
            return Err(format!("No alive entity with id {}", entity_id));
        };
        let epos = self.entities[ei].pos;
        let mut spawned_ids = Vec::new();
        let mut stun_ticks = 0u16;
        let mut roar_ticks = 0u16;
        let mut offhand_out: Option<String> = None;

        match action {
            "equip_totem" => {
                let m = self.entity_meta.entry(entity_id).or_default();
                m.offhand_item = Some("totem_of_undying".into());
                self.entity_meta_flags |= EM_HAS_STATUS;
                offhand_out = Some("totem_of_undying".into());
            }
            "shield_block_ravager" => {
                if !matches!(self.entities[ei].kind, EntityKind::Mob { mob_type: MobKind::Ravager, .. }) {
                    return Err(format!("Entity {} is not a Ravager", entity_id));
                }
                let do_stun = deterministic_stun || (splitmix64(&mut self.world_rng_state) % 2 == 0);
                if do_stun {
                    let m = self.entity_meta.entry(entity_id).or_default();
                    m.ravager_stun_ticks = 40;
                    m.ravager_roar_ticks = 0;
                    stun_ticks = 40;
                    self.entity_meta_flags |= EM_HAS_STATUS;
                }
            }
            "trigger_goat_ram" => {
                if !matches!(self.entities[ei].kind, EntityKind::Mob { mob_type: MobKind::Goat, .. }) {
                    return Err(format!("Entity {} is not a Goat", entity_id));
                }
                let tgt = target_pos.unwrap_or([epos[0], epos[1], epos[2] + 6.0]);
                let m = self.entity_meta.entry(entity_id).or_default();
                m.goat_ram_target = Some(tgt);
                m.goat_ram_cd = 0;
                self.entity_meta_flags |= EM_HAS_STATUS;
            }
            "cast_evoker_spell" => {
                if !matches!(self.entities[ei].kind, EntityKind::Mob { mob_type: MobKind::Evoker, .. }) {
                    return Err(format!("Entity {} is not an Evoker", entity_id));
                }
                if !self.rules.has_evoker_and_totem {
                    return Ok((vec![], 0, 0, None));
                }
                let sp = spell.unwrap_or("fangs_line");
                match sp {
                    "fangs_line" | "fangs_ring" => {
                        let tgt = target_pos.unwrap_or([epos[0] + 4.0, epos[1], epos[2]]);
                        let mut spawned = Vec::new();
                        spawned_ids = crate::physics::spawn_evoker_fangs_spell(
                            epos,
                            tgt,
                            entity_id,
                            Some(sp),
                            &self.blocks,
                            &mut self.next_entity_id,
                            &mut spawned,
                        );
                        self.entities.extend(spawned);
                    }
                    "summon_vex" => {
                        let mut spawned = Vec::new();
                        spawned_ids = crate::physics::spawn_evoker_vex_batch(
                            epos,
                            &mut self.next_entity_id,
                            &mut self.entity_meta,
                            &mut self.entity_meta_flags,
                            &mut self.world_rng_state,
                            &mut spawned,
                        );
                        self.entities.extend(spawned);
                    }
                    "wololo" => {
                        for e in &self.entities {
                            if e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Sheep, .. }) {
                                if self.entity_meta.get(&e.id).map(|m| m.sheep_color == 11).unwrap_or(false) {
                                    self.entity_meta.entry(e.id).or_default().sheep_color = 14;
                                    spawned_ids.push(e.id);
                                    break;
                                }
                            }
                        }
                    }
                    _ => return Err(format!("Unknown Evoker spell '{}'", sp)),
                }
            }
            "ignite_creeper" => {
                if !matches!(self.entities[ei].kind, EntityKind::Mob { mob_type: MobKind::Creeper, .. }) {
                    return Err(format!("Entity {} is not a Creeper", entity_id));
                }
                let m = self.entity_meta.entry(entity_id).or_default();
                m.creeper_ignited = true;
                self.entity_meta_flags |= EM_HAS_STATUS;
            }
            _ => return Err(format!("Unknown mob combat action '{}'", action)),
        }
        if let Some(m) = self.entity_meta.get(&entity_id) {
            stun_ticks = stun_ticks.max(m.ravager_stun_ticks);
            roar_ticks = m.ravager_roar_ticks;
            if offhand_out.is_none() {
                offhand_out = m.offhand_item.clone();
            }
        }
        Ok((spawned_ids, stun_ticks, roar_ticks, offhand_out))
    }
}

/// Zero-BTreeMap compiled flat-index event engine for pure static Lever / unlocked-Repeater / Dust / Lamp networks.
/// Guaranteed 100% bit-identical to `Simulator::step_tick()` + `set_input_idx()` (including exact `prio`/`seq` tie-breaking,
/// initial pending ticks, and full write-back to `blocks` + `fast_grid` + `tick_wheel` at the end!).
struct FastRepeaterPlan {
    lever_pos: Vec<Pos>,
    lever_on: Vec<bool>,
    rep_pos: Vec<Pos>,
    rep_delay: Vec<u8>,
    rep_front_diode: Vec<bool>,
    rep_powered: Vec<bool>,
    rep_refcnt: Vec<u16>,
    rep_pending: Vec<bool>,
    lamp_pos: Vec<Pos>,
    lamp_lit: Vec<bool>,
    lamp_refcnt: Vec<u16>,
    lamp_pending: Vec<bool>,
    /// Emitter index `0..n_levers` = Levers, `n_levers..n_levers+n_reps` = Repeaters.
    out_reps: Vec<Vec<u16>>,
    out_lamps: Vec<Vec<u16>>,
    in0_lever: Option<usize>,
    out0_kind: u8, // 0=none, 1=lamp, 2=rep, 3=lever, 4=digital_dust
    out0_idx: usize,
    out0_dust_refcnt: u16,
    out0_dust_emitters: Vec<bool>,
}

impl FastRepeaterPlan {
    fn try_build(sim: &mut Simulator) -> Option<Self> {
        if !sim.fast_grid_valid
            || sim.record_trace
            || sim.record_events
            || sim.track_dirty
            || sim.subtick_stage != SubTickStage::Idle
            || !sim.entities.is_empty()
            || !sim.pending_vibrations.is_empty()
            || !sim.block_events.is_empty()
            || !sim.retracting_pistons.is_empty()
            || !sim.chunk_tickets.is_empty()
            || !sim.sculk_cursors.is_empty()
            || !sim.active_effects.is_empty()
            || !sim.tick_queue.is_empty()
            || sim.dust_graph_dirty
            || sim.rail_cache_dirty
            || sim.physics_cache_dirty
            || sim.has_observers
            || sim.has_comparators
            || sim.has_qc_blocks
            || sim.has_powered_rails
            || sim.has_moving_pistons
            || sim.has_hoppers
            || sim.has_furnaces
            || sim.has_brewing_stands
            || sim.has_falling
            || sim.has_fluids
            || sim.has_entity_sensors
            || sim.has_random_tickables
            || sim.has_daylight_detectors
            || sim.has_beacons
            || sim.has_conduits
            || sim.environment.trader_spawning
            || sim.has_trial_spawners
            || sim.has_pale_garden_blocks
            || sim.has_vaults
            || sim.has_sculk_sensors
        {
            return None;
        }
        // Only handle simple pending Repeater / LampOff ticks in the 32-slot wheel.
        let mut wm = sim.tick_wheel_mask;
        while wm != 0 {
            let s = wm.trailing_zeros() as usize;
            wm &= wm - 1;
            for t in &sim.tick_wheel[s] {
                if !matches!(t.kind, TickKind::Repeater | TickKind::LampOff) {
                    return None;
                }
            }
        }

        let mut lever_pos = Vec::new();
        let mut lever_on = Vec::new();
        let mut rep_pos = Vec::new();
        let mut rep_delay = Vec::new();
        let mut rep_front_diode = Vec::new();
        let mut rep_powered = Vec::new();
        let mut lamp_pos = Vec::new();
        let mut lamp_lit = Vec::new();

        for (&p, blk) in &sim.blocks {
            match *blk {
                Block::Lever { powered, .. } => {
                    lever_pos.push(p);
                    lever_on.push(powered);
                }
                Block::Repeater {
                    facing,
                    delay,
                    powered,
                    locked,
                } => {
                    if locked {
                        return None;
                    }
                    // Reject if any side repeater could lock this repeater!
                    for side in [facing.rotate_cw(), facing.rotate_ccw()] {
                        if let Some(Block::Repeater { facing: sf, .. }) = sim.blocks.get(&p.offset(side)) {
                            if *sf == side.opposite() {
                                return None;
                            }
                        }
                    }
                    let front_diode = matches!(
                        sim.blocks.get(&p.offset(facing)),
                        Some(Block::Repeater { facing: ff, .. }) if *ff != facing
                    );
                    rep_pos.push(p);
                    rep_delay.push((delay.clamp(1, 4)) * 2);
                    rep_front_diode.push(front_diode);
                    rep_powered.push(powered);
                }
                Block::Lamp { lit } => {
                    lamp_pos.push(p);
                    lamp_lit.push(lit);
                }
                Block::Dust { .. }
                | Block::Solid { .. }
                | Block::Glass
                | Block::TopSlab
                | Block::Obsidian
                | Block::GlazedTerracotta
                | Block::Slime
                | Block::Honey
                | Block::RedstoneBlock
                | Block::Air => {}
                _ => return None,
            }
        }
        if rep_pos.is_empty() && lamp_pos.is_empty() {
            return None;
        }
        if rep_pos.len() > 2048 || lamp_pos.len() > 2048 || lever_pos.len() > 256 {
            return None;
        }

        let in0_lever = if let Some(in0) = sim.inputs.first() {
            if in0.kind != PortKind::Digital {
                return None;
            }
            let idx = lever_pos.iter().position(|&p| p == in0.pos)?;
            Some(idx)
        } else {
            None
        };

        let (out0_kind, out0_idx, out0_dust_pos) = if let Some(o0) = sim.outputs.first() {
            if let Some(li) = lamp_pos.iter().position(|&p| p == o0.pos) {
                (1u8, li, None)
            } else if let Some(ri) = rep_pos.iter().position(|&p| p == o0.pos) {
                (2u8, ri, None)
            } else if let Some(vi) = lever_pos.iter().position(|&p| p == o0.pos) {
                (3u8, vi, None)
            } else if o0.kind == PortKind::Digital
                && matches!(sim.blocks.get(&o0.pos), Some(Block::Dust { .. }))
            {
                (4u8, 0usize, Some(o0.pos))
            } else {
                return None;
            }
        } else {
            (0u8, 0usize, None)
        };

        // Build exact monotone-OR adjacency graph using a zero-BTreeMap scratch clone of `fast_grid`!
        let n_lev = lever_pos.len();
        let n_rep = rep_pos.len();
        let n_lamp = lamp_pos.len();
        let n_emit = n_lev + n_rep;

        let mut scratch_grid = sim.fast_grid.clone();
        for &p in &lever_pos {
            if let Some(c) = scratch_grid.get_mut(p) {
                *c = c.with_b0(false);
            }
        }
        for &p in &rep_pos {
            if let Some(c) = scratch_grid.get_mut(p) {
                *c = c.with_b0(false);
            }
        }
        for &p in &sim.dust_graph.positions {
            if let Some(c) = scratch_grid.get_mut(p) {
                *c = c.with_sig(0);
            }
        }

        let mut dummy_blocks: BTreeMap<Pos, Block> = BTreeMap::new();
        let mut dust_ch: Vec<Pos> = Vec::new();
        let mut scratch_dirty: Vec<u32> = Vec::new();
        if sim.has_dust {
            sim.dust_graph.recompute_dirty_fast(
                &mut dummy_blocks,
                Some(&mut scratch_grid),
                true,
                sim.rules,
                &[],
                true,
                &mut dust_ch,
                None,
                Some(&mut scratch_dirty),
            );
        }

        let mut rep_refcnt = vec![0u16; n_rep];
        let mut lamp_refcnt = vec![0u16; n_lamp];
        let mut out0_dust_refcnt: u16 = 0;

        let rules = sim.rules;
        {
            let fv = FastBlockView::new(&scratch_grid, &dummy_blocks, true, rules);
            for (ri, &rp) in rep_pos.iter().enumerate() {
                let f = scratch_grid.get(rp).copied().unwrap_or(FastCell::AIR).dir();
                if diode_rear_signal_fast(fv, rp, f, &sim.dust_graph.pointing_masks) > 0 {
                    rep_refcnt[ri] += 1; // constant-ON (e.g. RedstoneBlock)
                }
            }
            for (li, &lp) in lamp_pos.iter().enumerate() {
                if component_power_fast(fv, lp, None, &sim.dust_graph.pointing_masks) > 0 {
                    lamp_refcnt[li] += 1;
                }
            }
            if let Some(dp) = out0_dust_pos {
                if scratch_grid.get(dp).copied().unwrap_or(FastCell::AIR).sig() > 0 {
                    out0_dust_refcnt += 1;
                }
            }
        }

        let mut rep_by_pos: FastMap<Pos, u16> = fast_map();
        for (ri, &rp) in rep_pos.iter().enumerate() {
            rep_by_pos.insert(rp, ri as u16);
        }
        let mut lamp_by_pos: FastMap<Pos, u16> = fast_map();
        for (li, &lp) in lamp_pos.iter().enumerate() {
            lamp_by_pos.insert(lp, li as u16);
        }

        let mut out_reps: Vec<Vec<u16>> = vec![Vec::new(); n_emit];
        let mut out_lamps: Vec<Vec<u16>> = vec![Vec::new(); n_emit];
        let mut out0_dust_emitters = vec![false; n_emit];
        let mut changed_src: Vec<Pos> = Vec::with_capacity(32);

        for ei in 0..n_emit {
            let epos = if ei < n_lev { lever_pos[ei] } else { rep_pos[ei - n_lev] };
            let prev_cell = scratch_grid.get(epos).copied().unwrap_or(FastCell::AIR);
            if let Some(c) = scratch_grid.get_mut(epos) {
                *c = prev_cell.with_b0(true);
            }
            changed_src.clear();
            changed_src.push(epos);
            if sim.has_dust {
                dust_ch.clear();
                scratch_dirty.clear();
                sim.dust_graph.recompute_dirty_fast(
                    &mut dummy_blocks,
                    Some(&mut scratch_grid),
                    true,
                    rules,
                    &[epos],
                    false,
                    &mut dust_ch,
                    None,
                    Some(&mut scratch_dirty),
                );
                changed_src.extend_from_slice(&dust_ch);
            }
            // Discover all repeaters & lamps affected in exact `Dir::UPDATE_ORDER` + dust order!
            {
                let fv = FastBlockView::new(&scratch_grid, &dummy_blocks, true, rules);
                for &sp in &changed_src {
                    // Check direct neighbors and conductive-block-mediated neighbors (`dist <= 2`).
                    for d1 in Dir::UPDATE_ORDER {
                        let p1 = sp.offset(d1);
                        let c1 = scratch_grid.get(p1).copied().unwrap_or(FastCell::AIR);
                        if c1.tag() == FC_REPEATER {
                            if let Some(&ri) = rep_by_pos.get(&p1) {
                                if !out_reps[ei].contains(&ri)
                                    && diode_rear_signal_fast(fv, p1, c1.dir(), &sim.dust_graph.pointing_masks) > 0
                                {
                                    out_reps[ei].push(ri);
                                }
                            }
                        } else if c1.tag() == FC_LAMP {
                            if let Some(&li) = lamp_by_pos.get(&p1) {
                                if !out_lamps[ei].contains(&li)
                                    && component_power_fast(fv, p1, None, &sim.dust_graph.pointing_masks) > 0
                                {
                                    out_lamps[ei].push(li);
                                }
                            }
                        }
                        if c1.is_conductor() {
                            for d2 in Dir::UPDATE_ORDER {
                                let p2 = p1.offset(d2);
                                let c2 = scratch_grid.get(p2).copied().unwrap_or(FastCell::AIR);
                                if c2.tag() == FC_REPEATER {
                                    if let Some(&ri) = rep_by_pos.get(&p2) {
                                        if !out_reps[ei].contains(&ri)
                                            && diode_rear_signal_fast(fv, p2, c2.dir(), &sim.dust_graph.pointing_masks) > 0
                                        {
                                            out_reps[ei].push(ri);
                                        }
                                    }
                                } else if c2.tag() == FC_LAMP {
                                    if let Some(&li) = lamp_by_pos.get(&p2) {
                                        if !out_lamps[ei].contains(&li)
                                            && component_power_fast(fv, p2, None, &sim.dust_graph.pointing_masks) > 0
                                        {
                                            out_lamps[ei].push(li);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if let Some(dp) = out0_dust_pos {
                    if scratch_grid.get(dp).copied().unwrap_or(FastCell::AIR).sig() > 0 {
                        out0_dust_emitters[ei] = true;
                    }
                }
            }
            // Restore emitter OFF & reset touched dust back to baseline.
            if let Some(c) = scratch_grid.get_mut(epos) {
                *c = prev_cell;
            }
            if sim.has_dust {
                dust_ch.clear();
                scratch_dirty.clear();
                sim.dust_graph.recompute_dirty_fast(
                    &mut dummy_blocks,
                    Some(&mut scratch_grid),
                    true,
                    rules,
                    &[epos],
                    false,
                    &mut dust_ch,
                    None,
                    Some(&mut scratch_dirty),
                );
            }
        }

        // Accumulate initial live refcounts from currently-ON Levers & Repeaters!
        for ei in 0..n_emit {
            let is_on = if ei < n_lev { lever_on[ei] } else { rep_powered[ei - n_lev] };
            if is_on {
                for &ri in &out_reps[ei] {
                    rep_refcnt[ri as usize] += 1;
                }
                for &li in &out_lamps[ei] {
                    lamp_refcnt[li as usize] += 1;
                }
                if out0_dust_emitters[ei] {
                    out0_dust_refcnt += 1;
                }
            }
        }

        Some(Self {
            lever_pos,
            lever_on,
            rep_pos,
            rep_delay,
            rep_front_diode,
            rep_powered,
            rep_refcnt,
            rep_pending: vec![false; n_rep],
            lamp_pos,
            lamp_lit,
            lamp_refcnt,
            lamp_pending: vec![false; n_lamp],
            out_reps,
            out_lamps,
            in0_lever,
            out0_kind,
            out0_idx,
            out0_dust_refcnt,
            out0_dust_emitters,
        })
    }

    fn run_active_toggle(&mut self, sim: &mut Simulator, ticks: u64) -> u64 {
        // Wave 15 Perf P5: stack-only `u64` bitmask timing wheel when n_rep <= 64, n_lamp <= 64, n_lev <= 8 (zero heap allocs!).
        let n_lev = self.lever_pos.len();
        let n_rep = self.rep_pos.len();
        let n_lamp = self.lamp_pos.len();
        if n_lev <= 8
            && n_rep <= 64
            && n_lamp <= 64
            && self.rep_delay.iter().all(|&d| d > 0 && d <= 15)
        {
            let mut out_rep_mask = [0u64; 72];
            let mut out_lamp_mask = [0u64; 72];
            let mut no_dups = true;
            for ei in 0..(n_lev + n_rep) {
                for &ri in &self.out_reps[ei] {
                    let b = 1u64 << (ri as usize);
                    if (out_rep_mask[ei] & b) != 0 {
                        no_dups = false;
                        break;
                    }
                    out_rep_mask[ei] |= b;
                }
                if !no_dups { break; }
                for &li in &self.out_lamps[ei] {
                    let b = 1u64 << (li as usize);
                    if (out_lamp_mask[ei] & b) != 0 {
                        no_dups = false;
                        break;
                    }
                    out_lamp_mask[ei] |= b;
                }
                if !no_dups { break; }
            }
            if no_dups {
                return self.run_active_toggle_u64(sim, ticks, &out_rep_mask, &out_lamp_mask);
            }
        }
        // 16-slot timing wheel (max delay = 8 GT for 4-tick repeater, 4 GT for LampOff!).
        // Packed entry: `(trigger_gt, prio, seq, is_lamp_and_idx)` where bit 15 = is_lamp.
        let mut wheel: [Vec<(u64, i8, u32, u16)>; 16] = std::array::from_fn(|_| Vec::new());
        let mut wheel_mask: u16 = 0;
        let mut next_seq: u32 = sim.next_seq;
        let mut gt: u64 = sim.gt;

        // Seed wheel from any existing pending ticks in `sim.tick_wheel`.
        let mut rep_by_pos: FastMap<Pos, u16> = fast_map();
        for (ri, &rp) in self.rep_pos.iter().enumerate() {
            rep_by_pos.insert(rp, ri as u16);
        }
        let mut lamp_by_pos: FastMap<Pos, u16> = fast_map();
        for (li, &lp) in self.lamp_pos.iter().enumerate() {
            lamp_by_pos.insert(lp, li as u16);
        }
        let mut wm = sim.tick_wheel_mask;
        while wm != 0 {
            let s = wm.trailing_zeros() as usize;
            wm &= wm - 1;
            let drained: Vec<ScheduledTick> = sim.tick_wheel[s].drain(..).collect();
            for t in drained {
                sim.clear_pending_tick(t.pos, t.kind);
                let slot = (t.trigger_gt & 15) as usize;
                match t.kind {
                    TickKind::Repeater => {
                        if let Some(&ri) = rep_by_pos.get(&t.pos) {
                            self.rep_pending[ri as usize] = true;
                            wheel[slot].push((t.trigger_gt, t.priority, t.seq, ri));
                            wheel_mask |= 1u16 << slot;
                        }
                    }
                    TickKind::LampOff => {
                        if let Some(&li) = lamp_by_pos.get(&t.pos) {
                            self.lamp_pending[li as usize] = true;
                            wheel[slot].push((t.trigger_gt, t.priority, t.seq, 0x8000 | li));
                            wheel_mask |= 1u16 << slot;
                        }
                    }
                    _ => {}
                }
            }
            sim.tick_wheel_max_due[s] = 0;
        }
        sim.tick_wheel_mask = 0;

        let n_lev = self.lever_pos.len();
        let mut due_buf: Vec<(u64, i8, u32, u16)> = Vec::with_capacity(64);
        let mut checksum: u64 = 0;
        let out0_analog = sim
            .outputs
            .first()
            .map(|p| p.kind == PortKind::Analog)
            .unwrap_or(false);

        macro_rules! propagate_emitter {
            ($ei:expr, $turned_on:expr) => {{
                let ei_u: usize = $ei;
                if $turned_on {
                    if self.out0_dust_emitters[ei_u] {
                        self.out0_dust_refcnt += 1;
                    }
                    for &ri in &self.out_reps[ei_u] {
                        let ru = ri as usize;
                        self.rep_refcnt[ru] += 1;
                        if self.rep_refcnt[ru] == 1 && !self.rep_powered[ru] && !self.rep_pending[ru] {
                            self.rep_pending[ru] = true;
                            let trig = gt + self.rep_delay[ru] as u64;
                            let prio = if self.rep_front_diode[ru] { -3i8 } else { -1i8 };
                            let seq = next_seq;
                            next_seq = next_seq.wrapping_add(1);
                            let sl = (trig & 15) as usize;
                            wheel[sl].push((trig, prio, seq, ri));
                            wheel_mask |= 1u16 << sl;
                        }
                    }
                    for &li in &self.out_lamps[ei_u] {
                        let lu = li as usize;
                        self.lamp_refcnt[lu] += 1;
                        if self.lamp_refcnt[lu] == 1 && !self.lamp_lit[lu] {
                            self.lamp_lit[lu] = true;
                        }
                    }
                } else {
                    if self.out0_dust_emitters[ei_u] {
                        self.out0_dust_refcnt = self.out0_dust_refcnt.saturating_sub(1);
                    }
                    for &ri in &self.out_reps[ei_u] {
                        let ru = ri as usize;
                        self.rep_refcnt[ru] = self.rep_refcnt[ru].saturating_sub(1);
                        if self.rep_refcnt[ru] == 0 && self.rep_powered[ru] && !self.rep_pending[ru] {
                            self.rep_pending[ru] = true;
                            let trig = gt + self.rep_delay[ru] as u64;
                            let prio = if self.rep_front_diode[ru] { -3i8 } else { -2i8 };
                            let seq = next_seq;
                            next_seq = next_seq.wrapping_add(1);
                            let sl = (trig & 15) as usize;
                            wheel[sl].push((trig, prio, seq, ri));
                            wheel_mask |= 1u16 << sl;
                        }
                    }
                    for &li in &self.out_lamps[ei_u] {
                        let lu = li as usize;
                        self.lamp_refcnt[lu] = self.lamp_refcnt[lu].saturating_sub(1);
                        if self.lamp_refcnt[lu] == 0 && self.lamp_lit[lu] && !self.lamp_pending[lu] {
                            self.lamp_pending[lu] = true;
                            let trig = gt + 4;
                            let seq = next_seq;
                            next_seq = next_seq.wrapping_add(1);
                            let sl = (trig & 15) as usize;
                            wheel[sl].push((trig, 0i8, seq, 0x8000 | li));
                            wheel_mask |= 1u16 << sl;
                        }
                    }
                }
            }};
        }

        for t in 0..ticks {
            if let Some(in_li) = self.in0_lever {
                if (t & 7) == 0 {
                    let want = ((t >> 3) & 1) != 0;
                    if self.lever_on[in_li] != want {
                        self.lever_on[in_li] = want;
                        propagate_emitter!(in_li, want);
                    }
                }
            }
            gt += 1;
            let sl = (gt & 15) as usize;
            if (wheel_mask & (1u16 << sl)) != 0 {
                due_buf.clear();
                std::mem::swap(&mut due_buf, &mut wheel[sl]);
                wheel_mask &= !(1u16 << sl);
                if due_buf.len() > 1 {
                    let sorted = due_buf.windows(2).all(|w| (w[0].0, w[0].1, w[0].2) <= (w[1].0, w[1].1, w[1].2));
                    if !sorted {
                        due_buf.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)).then_with(|| a.2.cmp(&b.2)));
                    }
                }
                for i in 0..due_buf.len() {
                    let tag = due_buf[i].3;
                    if (tag & 0x8000) != 0 {
                        let lu = (tag & 0x7FFF) as usize;
                        self.lamp_pending[lu] = false;
                        if self.lamp_lit[lu] && self.lamp_refcnt[lu] == 0 {
                            self.lamp_lit[lu] = false;
                        }
                    } else {
                        let ru = tag as usize;
                        self.rep_pending[ru] = false;
                        let has_in = self.rep_refcnt[ru] > 0;
                        if self.rep_powered[ru] && !has_in {
                            self.rep_powered[ru] = false;
                            propagate_emitter!(n_lev + ru, false);
                        } else if !self.rep_powered[ru] {
                            self.rep_powered[ru] = true;
                            if !has_in {
                                self.rep_pending[ru] = true;
                                let trig = gt + self.rep_delay[ru] as u64;
                                let prio = if self.rep_front_diode[ru] { -3i8 } else { -2i8 };
                                let seq = next_seq;
                                next_seq = next_seq.wrapping_add(1);
                                let dsl = (trig & 15) as usize;
                                wheel[dsl].push((trig, prio, seq, tag));
                                wheel_mask |= 1u16 << dsl;
                            }
                            propagate_emitter!(n_lev + ru, true);
                        }
                    }
                }
            }
            if self.out0_kind != 0 {
                let on = match self.out0_kind {
                    1 => self.lamp_lit[self.out0_idx],
                    2 => self.rep_powered[self.out0_idx],
                    3 => self.lever_on[self.out0_idx],
                    4 => self.out0_dust_refcnt > 0,
                    _ => false,
                };
                let val: u64 = if on { if out0_analog { 15 } else { 1 } } else { 0 };
                checksum = checksum.wrapping_mul(31).wrapping_add(val);
            }
        }

        // Write back exact final state to `sim` (`gt`, `next_seq`, `blocks`, `fast_grid`, `dust`, `tick_wheel`, `pending_tick_bits`)!
        sim.gt = gt;
        sim.next_seq = next_seq;
        for (i, &p) in self.lever_pos.iter().enumerate() {
            let on = self.lever_on[i];
            if let Some(Block::Lever { powered, .. }) = sim.blocks.get_mut(&p) {
                *powered = on;
            }
            if let Some(c) = sim.fast_grid.get_mut(p) {
                *c = c.with_b0(on);
            }
        }
        for (i, &p) in self.rep_pos.iter().enumerate() {
            let on = self.rep_powered[i];
            if let Some(Block::Repeater { powered, .. }) = sim.blocks.get_mut(&p) {
                *powered = on;
            }
            if let Some(c) = sim.fast_grid.get_mut(p) {
                *c = c.with_b0(on);
            }
        }
        for (i, &p) in self.lamp_pos.iter().enumerate() {
            let lit_v = self.lamp_lit[i];
            if let Some(Block::Lamp { lit }) = sim.blocks.get_mut(&p) {
                *lit = lit_v;
            }
            if let Some(c) = sim.fast_grid.get_mut(p) {
                *c = c.with_b0(lit_v);
            }
        }
        if sim.has_dust {
            let mut dch = Vec::new();
            sim.dust_graph.recompute_dirty_fast(
                &mut sim.blocks,
                Some(&mut sim.fast_grid),
                sim.fast_grid_valid,
                sim.rules,
                &[],
                true,
                &mut dch,
                None,
                None,
            );
        }
        for s in 0..16 {
            for (trig, prio, seq, tag) in wheel[s].drain(..) {
                let (pos, kind) = if (tag & 0x8000) != 0 {
                    (self.lamp_pos[(tag & 0x7FFF) as usize], TickKind::LampOff)
                } else {
                    (self.rep_pos[tag as usize], TickKind::Repeater)
                };
                if sim.fast_grid_valid && sim.pending_tick_bits.is_empty() {
                    let fb = sim.fast_grid.bounds();
                    sim.pending_tick_bits = DenseGrid3D::new(fb.min, fb.max, 0u32);
                }
                if let Some(bits) = sim.pending_tick_bits.get_mut(pos) {
                    *bits |= tick_kind_bit(kind);
                } else {
                    sim.pending_ticks.insert((pos, kind));
                }
                let wsl = (trig & 31) as usize;
                sim.tick_wheel[wsl].push(ScheduledTick {
                    trigger_gt: trig,
                    priority: prio,
                    seq,
                    pos,
                    kind,
                });
                sim.tick_wheel_mask |= 1u32 << wsl;
                if trig > sim.tick_wheel_max_due[wsl] {
                    sim.tick_wheel_max_due[wsl] = trig;
                }
            }
        }
        checksum
    }

    #[inline]
    fn run_active_toggle_u64(
        &mut self,
        sim: &mut Simulator,
        ticks: u64,
        out_rep_mask: &[u64; 72],
        out_lamp_mask: &[u64; 72],
    ) -> u64 {
        let n_lev = self.lever_pos.len();
        let n_rep = self.rep_pos.len();
        let n_lamp = self.lamp_pos.len();
        let mut w_rep_m3 = [0u64; 16];
        let mut w_rep_m2 = [0u64; 16];
        let mut w_rep_m1 = [0u64; 16];
        let mut w_lamp_0 = [0u64; 16];
        let mut wheel_mask: u16 = 0;

        let mut rep_powered: u64 = 0;
        let mut rep_pending: u64 = 0;
        let mut rep_front_mask: u64 = 0;
        let mut rep_delay = [2u8; 64];
        let mut rep_refcnt = [0u8; 64];
        for i in 0..n_rep {
            if self.rep_powered[i] { rep_powered |= 1u64 << i; }
            if self.rep_pending[i] { rep_pending |= 1u64 << i; }
            if self.rep_front_diode[i] { rep_front_mask |= 1u64 << i; }
            rep_delay[i] = self.rep_delay[i];
            rep_refcnt[i] = self.rep_refcnt[i].min(255) as u8;
        }
        let mut lamp_lit: u64 = 0;
        let mut lamp_pending: u64 = 0;
        let mut lamp_refcnt = [0u8; 64];
        for i in 0..n_lamp {
            if self.lamp_lit[i] { lamp_lit |= 1u64 << i; }
            if self.lamp_pending[i] { lamp_pending |= 1u64 << i; }
            lamp_refcnt[i] = self.lamp_refcnt[i].min(255) as u8;
        }
        let mut out0_dust_mask_lo: u64 = 0;
        let mut out0_dust_mask_hi: u16 = 0;
        for (ei, &b) in self.out0_dust_emitters.iter().enumerate() {
            if b {
                if ei < 64 { out0_dust_mask_lo |= 1u64 << ei; } else { out0_dust_mask_hi |= 1u16 << (ei - 64); }
            }
        }
        let mut out0_dust_refcnt = self.out0_dust_refcnt;
        let mut lever_on_mask: u8 = 0;
        for i in 0..n_lev {
            if self.lever_on[i] { lever_on_mask |= 1u8 << i; }
        }

        let mut gt = sim.gt;
        let mut next_seq = sim.next_seq;

        // Seed existing pending ticks from `sim.tick_wheel` without allocating any HashMaps!
        let mut wm = sim.tick_wheel_mask;
        while wm != 0 {
            let s = wm.trailing_zeros() as usize;
            wm &= wm - 1;
            let mut slot_ticks = std::mem::take(&mut sim.tick_wheel[s]);
            for t in slot_ticks.drain(..) {
                sim.clear_pending_tick(t.pos, t.kind);
                let sl = (t.trigger_gt & 15) as usize;
                match t.kind {
                    TickKind::Repeater => {
                        if let Some(ri) = self.rep_pos.iter().position(|&p| p == t.pos) {
                            let bit = 1u64 << ri;
                            rep_pending |= bit;
                            if t.priority <= -3 { w_rep_m3[sl] |= bit; }
                            else if t.priority == -2 { w_rep_m2[sl] |= bit; }
                            else { w_rep_m1[sl] |= bit; }
                            wheel_mask |= 1u16 << sl;
                        }
                    }
                    TickKind::LampOff => {
                        if let Some(li) = self.lamp_pos.iter().position(|&p| p == t.pos) {
                            let bit = 1u64 << li;
                            lamp_pending |= bit;
                            w_lamp_0[sl] |= bit;
                            wheel_mask |= 1u16 << sl;
                        }
                    }
                    _ => {}
                }
            }
            sim.tick_wheel[s] = slot_ticks;
            sim.tick_wheel_max_due[s] = 0;
        }
        sim.tick_wheel_mask = 0;

        let out0_analog = sim
            .outputs
            .first()
            .map(|p| p.kind == PortKind::Analog)
            .unwrap_or(false);
        let out0_kind = self.out0_kind;
        let out0_idx = self.out0_idx;
        let in0_lever = self.in0_lever;
        let mut checksum: u64 = 0;

        macro_rules! prop_u64 {
            ($ei:expr, $on:expr) => {{
                let ei_u: usize = $ei;
                let has_d0 = if ei_u < 64 { (out0_dust_mask_lo & (1u64 << ei_u)) != 0 } else { (out0_dust_mask_hi & (1u16 << (ei_u - 64))) != 0 };
                if $on {
                    if has_d0 { out0_dust_refcnt += 1; }
                    let mut rm = out_rep_mask[ei_u];
                    while rm != 0 {
                        let ru = rm.trailing_zeros() as usize;
                        rm &= rm - 1;
                        let bit = 1u64 << ru;
                        let nc = rep_refcnt[ru] + 1;
                        rep_refcnt[ru] = nc;
                        if nc == 1 && ((rep_powered | rep_pending) & bit) == 0 {
                            rep_pending |= bit;
                            let sl = ((gt + rep_delay[ru] as u64) & 15) as usize;
                            if (rep_front_mask & bit) != 0 {
                                w_rep_m3[sl] |= bit;
                            } else {
                                w_rep_m1[sl] |= bit;
                            }
                            wheel_mask |= 1u16 << sl;
                            next_seq = next_seq.wrapping_add(1);
                        }
                    }
                    let mut lm = out_lamp_mask[ei_u];
                    while lm != 0 {
                        let lu = lm.trailing_zeros() as usize;
                        lm &= lm - 1;
                        let bit = 1u64 << lu;
                        let nc = lamp_refcnt[lu] + 1;
                        lamp_refcnt[lu] = nc;
                        if nc == 1 {
                            lamp_lit |= bit;
                        }
                    }
                } else {
                    if has_d0 { out0_dust_refcnt = out0_dust_refcnt.saturating_sub(1); }
                    let mut rm = out_rep_mask[ei_u];
                    while rm != 0 {
                        let ru = rm.trailing_zeros() as usize;
                        rm &= rm - 1;
                        let bit = 1u64 << ru;
                        let nc = rep_refcnt[ru].saturating_sub(1);
                        rep_refcnt[ru] = nc;
                        if nc == 0 && (rep_powered & bit) != 0 && (rep_pending & bit) == 0 {
                            rep_pending |= bit;
                            let sl = ((gt + rep_delay[ru] as u64) & 15) as usize;
                            if (rep_front_mask & bit) != 0 {
                                w_rep_m3[sl] |= bit;
                            } else {
                                w_rep_m2[sl] |= bit;
                            }
                            wheel_mask |= 1u16 << sl;
                            next_seq = next_seq.wrapping_add(1);
                        }
                    }
                    let mut lm = out_lamp_mask[ei_u];
                    while lm != 0 {
                        let lu = lm.trailing_zeros() as usize;
                        lm &= lm - 1;
                        let bit = 1u64 << lu;
                        let nc = lamp_refcnt[lu].saturating_sub(1);
                        lamp_refcnt[lu] = nc;
                        if nc == 0 && (lamp_lit & bit) != 0 && (lamp_pending & bit) == 0 {
                            lamp_pending |= bit;
                            let sl = ((gt + 4) & 15) as usize;
                            w_lamp_0[sl] |= bit;
                            wheel_mask |= 1u16 << sl;
                            next_seq = next_seq.wrapping_add(1);
                        }
                    }
                }
            }};
        }

        macro_rules! fire_rep_mask {
            ($mask_expr:expr) => {{
                let mut m: u64 = $mask_expr;
                while m != 0 {
                    let ru = m.trailing_zeros() as usize;
                    m &= m - 1;
                    let bit = 1u64 << ru;
                    rep_pending &= !bit;
                    let has_in = rep_refcnt[ru] > 0;
                    if (rep_powered & bit) != 0 && !has_in {
                        rep_powered &= !bit;
                        prop_u64!(n_lev + ru, false);
                    } else if (rep_powered & bit) == 0 {
                        rep_powered |= bit;
                        if !has_in {
                            rep_pending |= bit;
                            let sl = ((gt + rep_delay[ru] as u64) & 15) as usize;
                            if (rep_front_mask & bit) != 0 {
                                w_rep_m3[sl] |= bit;
                            } else {
                                w_rep_m2[sl] |= bit;
                            }
                            wheel_mask |= 1u16 << sl;
                            next_seq = next_seq.wrapping_add(1);
                        }
                        prop_u64!(n_lev + ru, true);
                    }
                }
            }};
        }

        for t in 0..ticks {
            if let Some(in_li) = in0_lever {
                if (t & 7) == 0 {
                    let want = ((t >> 3) & 1) != 0;
                    let lbit = 1u8 << in_li;
                    let cur = (lever_on_mask & lbit) != 0;
                    if cur != want {
                        if want { lever_on_mask |= lbit; } else { lever_on_mask &= !lbit; }
                        prop_u64!(in_li, want);
                    }
                }
            }
            gt += 1;
            let sl = (gt & 15) as usize;
            if (wheel_mask & (1u16 << sl)) != 0 {
                wheel_mask &= !(1u16 << sl);
                let m3 = w_rep_m3[sl];
                if m3 != 0 { w_rep_m3[sl] = 0; fire_rep_mask!(m3); }
                let m2 = w_rep_m2[sl];
                if m2 != 0 { w_rep_m2[sl] = 0; fire_rep_mask!(m2); }
                let m1 = w_rep_m1[sl];
                if m1 != 0 { w_rep_m1[sl] = 0; fire_rep_mask!(m1); }
                let mut ml = w_lamp_0[sl];
                if ml != 0 {
                    w_lamp_0[sl] = 0;
                    while ml != 0 {
                        let lu = ml.trailing_zeros() as usize;
                        ml &= ml - 1;
                        let bit = 1u64 << lu;
                        lamp_pending &= !bit;
                        if (lamp_lit & bit) != 0 && lamp_refcnt[lu] == 0 {
                            lamp_lit &= !bit;
                        }
                    }
                }
            }
            if out0_kind != 0 {
                let on = match out0_kind {
                    1 => (lamp_lit & (1u64 << out0_idx)) != 0,
                    2 => (rep_powered & (1u64 << out0_idx)) != 0,
                    3 => (lever_on_mask & (1u8 << out0_idx)) != 0,
                    4 => out0_dust_refcnt > 0,
                    _ => false,
                };
                let val: u64 = if on { if out0_analog { 15 } else { 1 } } else { 0 };
                checksum = checksum.wrapping_mul(31).wrapping_add(val);
            }
        }

        // Write back exact final state to `self` and `sim`!
        for i in 0..n_lev { self.lever_on[i] = (lever_on_mask & (1u8 << i)) != 0; }
        for i in 0..n_rep {
            self.rep_powered[i] = (rep_powered & (1u64 << i)) != 0;
            self.rep_pending[i] = (rep_pending & (1u64 << i)) != 0;
            self.rep_refcnt[i] = rep_refcnt[i] as u16;
        }
        for i in 0..n_lamp {
            self.lamp_lit[i] = (lamp_lit & (1u64 << i)) != 0;
            self.lamp_pending[i] = (lamp_pending & (1u64 << i)) != 0;
            self.lamp_refcnt[i] = lamp_refcnt[i] as u16;
        }
        self.out0_dust_refcnt = out0_dust_refcnt;

        sim.gt = gt;
        sim.next_seq = next_seq;
        for (i, &p) in self.lever_pos.iter().enumerate() {
            let on = self.lever_on[i];
            if let Some(Block::Lever { powered, .. }) = sim.blocks.get_mut(&p) { *powered = on; }
            if let Some(c) = sim.fast_grid.get_mut(p) { *c = c.with_b0(on); }
        }
        for (i, &p) in self.rep_pos.iter().enumerate() {
            let on = self.rep_powered[i];
            if let Some(Block::Repeater { powered, .. }) = sim.blocks.get_mut(&p) { *powered = on; }
            if let Some(c) = sim.fast_grid.get_mut(p) { *c = c.with_b0(on); }
        }
        for (i, &p) in self.lamp_pos.iter().enumerate() {
            let lit_v = self.lamp_lit[i];
            if let Some(Block::Lamp { lit }) = sim.blocks.get_mut(&p) { *lit = lit_v; }
            if let Some(c) = sim.fast_grid.get_mut(p) { *c = c.with_b0(lit_v); }
        }
        if sim.has_dust {
            let mut dch = Vec::new();
            sim.dust_graph.recompute_dirty_fast(
                &mut sim.blocks,
                Some(&mut sim.fast_grid),
                sim.fast_grid_valid,
                sim.rules,
                &[],
                true,
                &mut dch,
                None,
                None,
            );
        }
        if wheel_mask != 0 && sim.fast_grid_valid && sim.pending_tick_bits.is_empty() {
            let fb = sim.fast_grid.bounds();
            sim.pending_tick_bits = DenseGrid3D::new(fb.min, fb.max, 0u32);
        }
        let cur_sl = (gt & 15) as usize;
        let push_rem = |sim: &mut Simulator, pos: Pos, kind: TickKind, trig: u64, prio: i8, seq: u32| {
            if let Some(bits) = sim.pending_tick_bits.get_mut(pos) {
                *bits |= tick_kind_bit(kind);
            } else {
                sim.pending_ticks.insert((pos, kind));
            }
            let wsl = (trig & 31) as usize;
            sim.tick_wheel[wsl].push(ScheduledTick { trigger_gt: trig, priority: prio, seq, pos, kind });
            sim.tick_wheel_mask |= 1u32 << wsl;
            if trig > sim.tick_wheel_max_due[wsl] {
                sim.tick_wheel_max_due[wsl] = trig;
            }
        };
        let mut wb_seq = next_seq;
        for delta in 1..=15usize {
            let s = (cur_sl + delta) & 15;
            if (wheel_mask & (1u16 << s)) == 0 { continue; }
            let trig = gt + delta as u64;
            let mut m3 = w_rep_m3[s];
            while m3 != 0 {
                let ru = m3.trailing_zeros() as usize; m3 &= m3 - 1;
                push_rem(sim, self.rep_pos[ru], TickKind::Repeater, trig, -3, wb_seq);
                wb_seq = wb_seq.wrapping_add(1);
            }
            let mut m2 = w_rep_m2[s];
            while m2 != 0 {
                let ru = m2.trailing_zeros() as usize; m2 &= m2 - 1;
                push_rem(sim, self.rep_pos[ru], TickKind::Repeater, trig, -2, wb_seq);
                wb_seq = wb_seq.wrapping_add(1);
            }
            let mut m1 = w_rep_m1[s];
            while m1 != 0 {
                let ru = m1.trailing_zeros() as usize; m1 &= m1 - 1;
                push_rem(sim, self.rep_pos[ru], TickKind::Repeater, trig, -1, wb_seq);
                wb_seq = wb_seq.wrapping_add(1);
            }
            let mut ml = w_lamp_0[s];
            while ml != 0 {
                let lu = ml.trailing_zeros() as usize; ml &= ml - 1;
                push_rem(sim, self.lamp_pos[lu], TickKind::LampOff, trig, 0, wb_seq);
                wb_seq = wb_seq.wrapping_add(1);
            }
        }
        checksum
    }
}
