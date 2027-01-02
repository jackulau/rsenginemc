//! Player interactions and the per-tick state they start: mounts, fishing, bells, name tags, anvils
//! and grindstones, plus the mobs whose behaviour is driven from here (horse, donkey, camel, tadpole,
//! wandering trader, vindicator). Constants are from Java 1.21.4.

use super::*;
use crate::item_work::{anvil_result, grindstone_result, AnvilResult, GrindstoneResult, WorkItem};
use crate::trades::{roll_trader_offers, TradeOffer};
use crate::world_logic::{sky_darken_for_time, Precipitation};

/// Ticks from ringing a bell to the raiders glowing: 5 to notice them, 40 of resonance.
pub const BELL_REVEAL_GT: u64 = 45;
const BELL_SHAKE_GT: u8 = 50;
const BELL_DETECT_RANGE: f64 = 32.0;
const BELL_GLOW_RANGE: f64 = 48.0;

const CAMEL_SIT_GT: u8 = 40;
const CAMEL_STAND_GT: u8 = 52;
const CAMEL_DASH_COOLDOWN: u8 = 55;
/// An idle camel keeps a pose for at least 20 seconds.
const CAMEL_REST_GT: u64 = 400;
const DONKEY_CHEST_SLOTS: usize = 15;
pub(super) const BABY_GROW_GT: u32 = 24_000;
const DRINK_GT: u8 = 32;
const INVISIBILITY_POTION_GT: u16 = 3600;
const DOOR_BREAK_GT: u16 = 240;
const VINDICATOR_RANGE: f64 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BellState {
    pub pos: Pos,
    pub ticks: u8,
    pub shaking: bool,
    pub resonating: bool,
    pub resonation_ticks: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotePlay {
    pub gt: u64,
    pub pos: Pos,
    pub instrument: &'static str,
    pub note: u8,
    pub is_mob_head: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReelResult {
    pub hooked_entity: Option<u32>,
    pub biting: bool,
    pub in_open_water: bool,
    pub caught_category: Option<&'static str>,
    pub caught_item: Option<&'static str>,
    pub xp_awarded: u16,
    pub durability_cost: u8,
}

/// Outcome of `mount_action`. `refused` says why a valid request did nothing.
#[derive(Debug, Clone, PartialEq)]
pub struct MountResult {
    pub mob_type: MobKind,
    pub jumped_vy: f64,
    pub refused: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnvilUse {
    pub work: AnvilResult,
    pub chipped: bool,
    pub block_after: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TraderSale {
    pub offer: TradeOffer,
    /// How often the trade went through before the offer sold out.
    pub times: u8,
    pub xp_dropped: u16,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GrindstoneUse {
    pub work: GrindstoneResult,
    pub xp_dropped: u16,
}

pub(super) fn dist2(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}

/// Weighted pick; entries with a weight of zero or less are never chosen.
fn pick_weighted<T: Copy>(table: &[(T, i32)], rng: &mut u64) -> Option<T> {
    let total: i32 = table.iter().map(|(_, w)| (*w).max(0)).sum();
    if total <= 0 {
        return None;
    }
    let mut roll = (splitmix64(rng) % total as u64) as i32;
    for &(item, w) in table {
        let w = w.max(0);
        if roll < w {
            return Some(item);
        }
        roll -= w;
    }
    None
}

/// Charge of the jump bar (`0..=1`) to the share of the jump it gives: a tap is 40 %, 90 % and up is full.
pub fn ridden_jump_scale(power: f64) -> f64 {
    if power >= 0.9 {
        1.0
    } else {
        0.4 + 0.4 * power.max(0.0) / 0.9
    }
}

/// Java 1.16+ open water: 5x5 columns from one below to two above the bobber's water block. Every layer is all
/// water sources or all air/lily pads, and water never sits on top of air.
pub fn is_open_water(blocks: &BTreeMap<Pos, Block>, waterlogged: &BTreeSet<Pos>, at: Pos) -> bool {
    #[derive(PartialEq, Clone, Copy)]
    enum Layer {
        Above,
        Inside,
    }
    let classify = |p: Pos| match get_block(blocks, p) {
        Block::Air => Some(Layer::Above),
        Block::Fluid { kind: FluidKind::Water, level: 0 } | Block::BubbleColumn { .. } => Some(Layer::Inside),
        Block::Custom { id, .. } if id == "lily_pad" => Some(Layer::Above),
        Block::Custom { id, .. } if matches!(id.as_str(), "seagrass" | "tall_seagrass" | "kelp" | "kelp_plant") => {
            Some(Layer::Inside)
        }
        b if !b.is_collidable() && (b.is_waterlogged() || waterlogged.contains(&p)) => Some(Layer::Inside),
        _ => None,
    };
    let mut prev: Option<Layer> = None;
    for dy in -1..=2 {
        let mut layer: Option<Layer> = None;
        for dx in -2..=2 {
            for dz in -2..=2 {
                let here = classify(at.add(dx, dy, dz));
                if here.is_none() || (layer.is_some() && layer != here) {
                    return false;
                }
                layer = here;
            }
        }
        match (prev, layer) {
            (None, Some(Layer::Above)) | (Some(Layer::Above), Some(Layer::Inside)) => return false,
            _ => prev = layer,
        }
    }
    true
}

/// Highest temper: a ride tames with a chance of temper out of this.
fn max_temper(mob: MobKind) -> u8 {
    if mob.is_llama() {
        30
    } else {
        100
    }
}

/// Frog colour a tadpole grows into: 0 temperate, 1 cold, 2 warm (`spawns_cold/warm_variant_frogs` biome tags).
fn frog_variant_for(env: &WorldEnvironment) -> u8 {
    match (env.dimension, env.biome) {
        (Dimension::End, _) => 1,
        (Dimension::Nether, _) => 2,
        (_, Biome::SnowyPlains | Biome::DeepDark) => 1,
        (_, Biome::Desert | Biome::Jungle | Biome::Savanna | Biome::Badlands) => 2,
        _ => 0,
    }
}

fn is_closed_wooden_door(blk: &Block) -> bool {
    match blk {
        Block::Door { iron, open, .. } => !*iron && !*open,
        Block::Custom { id, props, .. } => {
            id.ends_with("_door")
                && id != "iron_door"
                && !id.contains("copper")
                && props.get("open").map(String::as_str) != Some("true")
        }
        _ => false,
    }
}

impl Simulator {
    pub(super) fn mob_kind_of(&self, entity_id: u32) -> Result<(usize, MobKind), String> {
        let idx = self
            .entities
            .iter()
            .position(|e| e.alive && e.id == entity_id)
            .ok_or_else(|| format!("No alive entity with id {}", entity_id))?;
        match self.entities[idx].kind {
            EntityKind::Mob { mob_type, .. } => Ok((idx, mob_type)),
            _ => Err(format!("Entity {} is not a mob", entity_id)),
        }
    }

    pub(super) fn spawn_simple(&mut self, pos: [f64; 3], vel: [f64; 3], kind: EntityKind) -> u32 {
        let id = self.next_entity_id;
        self.next_entity_id += 1;
        self.entities.push(Entity { id, pos, vel, kind, age: 0, on_ground: false, alive: true });
        self.entity_presence_mask = compute_entity_presence_mask(&self.entities);
        id
    }

    // ---- Note blocks -------------------------------------------------------------------------------------------

    /// A note block sounds with air above it, or with a mob head on versions that have head sounds.
    pub(super) fn note_block_sounds(&self, pos: Pos) -> bool {
        let above = get_block(&self.blocks, pos.offset(Dir::Up));
        above.is_air() || (self.rules.has_note_block_mob_heads && is_mob_head_block(above))
    }

    pub(super) fn record_note_play(&mut self, pos: Pos, note: u8) -> &'static str {
        let play = NotePlay {
            gt: self.gt,
            pos,
            instrument: note_block_instrument_v(&self.blocks, pos, self.rules),
            note,
            is_mob_head: is_mob_head_block(get_block(&self.blocks, pos.offset(Dir::Up))),
        };
        self.last_note_played = Some(play);
        if self.record_events {
            self.events.push(SimEvent::NoteBlockPlay(play));
        }
        play.instrument
    }

    // ---- Bells -------------------------------------------------------------------------------------------------

    /// Start the bell's shake. Ringing it again restarts the countdown.
    pub(super) fn start_bell(&mut self, pos: Pos) {
        match self.bell_states.iter_mut().find(|b| b.pos == pos) {
            Some(b) => {
                b.ticks = 0;
                b.resonation_ticks = 0;
                b.shaking = true;
            }
            None => self.bell_states.push(BellState {
                pos,
                ticks: 0,
                shaking: true,
                resonating: false,
                resonation_ticks: 0,
            }),
        }
    }

    fn raiders_within(&self, pos: Pos, range: f64) -> Vec<u32> {
        let c = pos.center();
        self.entities
            .iter()
            .filter(|e| {
                e.alive
                    && matches!(e.kind, EntityKind::Mob { mob_type, .. } if mob_type.is_raider())
                    && dist2(e.pos, c) <= range * range
            })
            .map(|e| e.id)
            .collect()
    }

    /// Ring the bell at `pos` by hand. Returns how many raiders will glow when it has finished resonating.
    pub fn ring_bell(&mut self, pos: Pos) -> usize {
        if !matches!(self.blocks.get(&pos), Some(Block::Custom { id, .. }) if id == "bell") {
            return 0;
        }
        self.start_bell(pos);
        self.emit_vibration(pos, VIB_BLOCK_CHANGE);
        if self.raiders_within(pos, BELL_DETECT_RANGE).is_empty() {
            0
        } else {
            self.raiders_within(pos, BELL_GLOW_RANGE).len()
        }
    }

    pub(super) fn tick_bells(&mut self) {
        let mut bells = std::mem::take(&mut self.bell_states);
        bells.retain_mut(|b| {
            if !matches!(self.blocks.get(&b.pos), Some(Block::Custom { id, .. }) if id == "bell") {
                return false;
            }
            if b.shaking {
                b.ticks += 1;
            }
            if b.ticks >= BELL_SHAKE_GT {
                b.shaking = false;
                b.ticks = 0;
            }
            if b.ticks >= 5 && b.resonation_ticks == 0 && !self.raiders_within(b.pos, BELL_DETECT_RANGE).is_empty() {
                b.resonating = true;
            }
            if b.resonating {
                if b.resonation_ticks < 40 {
                    b.resonation_ticks += 1;
                } else {
                    b.resonating = false;
                    let raiders = self.raiders_within(b.pos, BELL_GLOW_RANGE);
                    for &id in &raiders {
                        let meta = self.entity_meta.entry(id).or_default();
                        meta.glowing_ticks = meta.glowing_ticks.max(60);
                        self.entity_meta_flags |= EM_HAS_STATUS;
                    }
                    if self.record_events {
                        self.events.push(SimEvent::BellResonate {
                            gt: self.gt,
                            pos: b.pos,
                            raiders_revealed: raiders.len(),
                        });
                    }
                }
            }
            b.shaking || b.resonating
        });
        self.bell_states = bells;
    }

    // ---- Fishing -----------------------------------------------------------------------------------------------

    pub fn cast_fishing_rod(&mut self, pos: [f64; 3], vel: [f64; 3], lure: u8, luck: u8) -> u32 {
        let id = self.spawn_simple(
            pos,
            vel,
            EntityKind::Projectile { kind: ProjectileKind::FishingBobber, stuck: false },
        );
        let meta = self.entity_meta.entry(id).or_default();
        meta.fishing_lure = lure.min(3);
        meta.fishing_luck = luck.min(3);
        let bp = self.entities[self.entities.len() - 1].block_pos();
        self.emit_vibration(bp, VIB_PROJECTILE_SHOOT);
        id
    }

    /// The water block a floating bobber sits in (its own cell, or the one just under it).
    fn bobber_water(&self, pos: [f64; 3]) -> Option<Pos> {
        [0.0, 0.25]
            .iter()
            .map(|dy| Pos::new(pos[0].floor() as i32, (pos[1] - dy).floor() as i32, pos[2].floor() as i32))
            .find(|p| get_block(&self.blocks, *p).is_water() || self.waterlogged.contains(p))
    }

    /// `FishingHook.catchingFish`: wait, then a fish swims in, then a 20-40 GT bite.
    fn tick_bobber(&mut self, idx: usize) {
        let (id, pos) = (self.entities[idx].id, self.entities[idx].pos);
        let Some(water) = self.bobber_water(pos) else { return };
        if self.entity_meta.get(&id).is_some_and(|m| m.hooked_entity.is_some()) {
            return;
        }
        let open = is_open_water(&self.blocks, &self.waterlogged, water);
        let sky = can_see_sky(&self.blocks, water.offset(Dir::Up));
        let raining = sky && self.environment.precipitation() == Precipitation::Rain;
        let rng = &mut self.world_rng_state;
        let mut step: u16 = 1;
        if splitmix64(rng) % 4 == 0 && raining {
            step += 1;
        }
        if splitmix64(rng) % 2 == 0 && !sky {
            step -= 1;
        }
        let meta = self.entity_meta.entry(id).or_default();
        meta.fishing_open_water = open;
        if meta.fishing_bite_ticks > 0 {
            meta.fishing_bite_ticks -= 1;
        } else if meta.fishing_hook_ticks > 0 {
            meta.fishing_hook_ticks = meta.fishing_hook_ticks.saturating_sub(step as u8);
            if meta.fishing_hook_ticks == 0 {
                meta.fishing_bite_ticks = 20 + (splitmix64(rng) % 21) as u8;
                let pull = 0.6 + (splitmix64(rng) % 1000) as f64 / 2500.0;
                self.entities[idx].vel[1] -= 0.4 * pull;
                self.emit_vibration(water, VIB_PROJECTILE_LAND);
            }
        } else if meta.fishing_wait_ticks > 0 {
            meta.fishing_wait_ticks = meta.fishing_wait_ticks.saturating_sub(step);
            if meta.fishing_wait_ticks == 0 {
                meta.fishing_hook_ticks = 20 + (splitmix64(rng) % 61) as u8;
            }
        } else {
            // A short roll minus Lure can land at zero or below, which rolls again next tick.
            let roll = 100 + (splitmix64(rng) % 501) as i32 - 100 * meta.fishing_lure as i32;
            meta.fishing_wait_ticks = roll.max(0) as u16;
        }
    }

    fn roll_fishing_loot(&mut self, luck: i32, open_water: bool) -> (&'static str, &'static str, u16) {
        let treasure_ok = open_water || !self.rules.has_open_water_fishing;
        let rng = &mut self.world_rng_state;
        let category = pick_weighted(
            &[
                ("fish", 85 - luck),
                ("junk", 10 - 2 * luck),
                ("treasure", if treasure_ok { 5 + 2 * luck } else { 0 }),
            ],
            rng,
        )
        .unwrap_or("fish");
        let item = match category {
            "fish" => pick_weighted(&[("cod", 60), ("salmon", 25), ("tropical_fish", 2), ("pufferfish", 13)], rng),
            "treasure" => pick_weighted(
                &[
                    ("name_tag", 1),
                    ("saddle", 1),
                    ("bow", 1),
                    ("fishing_rod", 1),
                    ("enchanted_book", 1),
                    ("nautilus_shell", 1),
                ],
                rng,
            ),
            _ => {
                let bamboo = if self.environment.biome == Biome::Jungle { 10 } else { 0 };
                pick_weighted(
                    &[
                        ("lily_pad", 17),
                        ("leather_boots", 10),
                        ("leather", 10),
                        ("bone", 10),
                        ("potion", 10),
                        ("string", 5),
                        ("fishing_rod", 2),
                        ("bowl", 10),
                        ("stick", 5),
                        ("ink_sac", 1),
                        ("tripwire_hook", 10),
                        ("rotten_flesh", 10),
                        ("bamboo", bamboo),
                    ],
                    rng,
                )
            }
        }
        .unwrap_or("cod");
        (category, item, if item == "ink_sac" { 10 } else { 1 })
    }

    /// Reel in a fishing bobber: pulls a hooked entity to the caster, or lands the catch during a bite.
    /// Returns `None` if there is no such bobber.
    pub fn reel_fishing_bobber(&mut self, entity_id: u32) -> Option<ReelResult> {
        let idx = self.entities.iter().position(|e| {
            e.alive
                && e.id == entity_id
                && matches!(e.kind, EntityKind::Projectile { kind: ProjectileKind::FishingBobber, .. })
        })?;
        let (bpos, grounded) = (self.entities[idx].pos, self.entities[idx].on_ground);
        self.entities[idx].alive = false;
        let (hooked, bite, luck) = self
            .entity_meta
            .get(&entity_id)
            .map(|m| (m.hooked_entity, m.fishing_bite_ticks > 0, m.fishing_luck as i32))
            .unwrap_or((None, false, 0));
        let mut out = ReelResult { biting: bite, ..ReelResult::default() };
        let water = self.bobber_water(bpos);
        out.in_open_water = water.is_some_and(|w| is_open_water(&self.blocks, &self.waterlogged, w));
        let caster = self.environment.player_pos.unwrap_or([bpos[0] - 4.0, bpos[1] + 1.0, bpos[2]]);
        let pull = |from: [f64; 3]| {
            let d = [caster[0] - from[0], caster[1] - from[1], caster[2] - from[2]];
            let reach = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().sqrt();
            [d[0] * 0.1, d[1] * 0.1 + reach * 0.08, d[2] * 0.1]
        };
        if let Some(target) = hooked.and_then(|h| self.entities.iter_mut().find(|e| e.alive && e.id == h)) {
            let v = pull(target.pos);
            for (axis, add) in v.iter().enumerate() {
                target.vel[axis] += if matches!(target.kind, EntityKind::Item { .. }) || axis != 1 { *add } else { add + 0.12 };
            }
            target.on_ground = false;
            out.durability_cost = if matches!(target.kind, EntityKind::Item { .. }) { 3 } else { 5 };
            out.hooked_entity = hooked;
        } else if bite {
            let (category, item, count) = self.roll_fishing_loot(luck, out.in_open_water);
            out.caught_category = Some(category);
            out.caught_item = Some(item);
            out.xp_awarded = 1 + (splitmix64(&mut self.world_rng_state) % 6) as u16;
            out.durability_cost = 1;
            self.spawn_simple(bpos, pull(bpos), EntityKind::Item { name: item.into(), count });
            self.spawn_simple(
                [caster[0], caster[1] + 0.5, caster[2]],
                [0.0; 3],
                EntityKind::XpOrb { value: out.xp_awarded },
            );
        }
        if grounded && water.is_none() {
            out.durability_cost = 2;
        }
        self.entities.retain(|e| e.id != entity_id);
        self.entity_presence_mask = compute_entity_presence_mask(&self.entities);
        Some(out)
    }

    // ---- Mounts ------------------------------------------------------------------------------------------------

    /// Tame, equip, ride or jump a horse, donkey or camel. A request the game would ignore comes back as `refused`.
    pub fn mount_action(
        &mut self,
        entity_id: u32,
        action: &str,
        power: f64,
        armor: Option<&str>,
        yaw_deg: Option<f64>,
        passenger_id: Option<u32>,
    ) -> Result<MountResult, String> {
        let (idx, mob) = self.mob_kind_of(entity_id)?;
        if !mob.is_mount() {
            return Err(format!("{} cannot be used as a mount", mob.as_str()));
        }
        let baby = matches!(self.entities[idx].kind, EntityKind::Mob { baby: true, .. });
        let on_ground = self.entities[idx].on_ground;
        let camel = mob == MobKind::Camel;
        let llama = mob.is_llama();
        let ride_roll = splitmix64(&mut self.world_rng_state);
        let meta = self.entity_meta.entry(entity_id).or_default();
        // Camels never need taming.
        let tamed = meta.tamed || camel;
        let (sin, cos) = crate::detmath::sin_cos(yaw_deg.unwrap_or(0.0).to_radians());
        let scale = ridden_jump_scale(power.clamp(0.0, 1.0));
        let mut jumped_vy = 0.0;
        let mut refused = None;
        let mut refuse = |why: &'static str| refused = Some(why);
        match action {
            "tame" => meta.tamed = true,
            // `RunAroundLikeCrazyGoal`: the moment that decides one ride on a wild horse or llama.
            "try_tame" => match () {
                _ if tamed => refuse("it is already tamed"),
                _ if baby => refuse("babies cannot be ridden"),
                _ if ride_roll % max_temper(mob) as u64 >= meta.temper as u64 => {
                    meta.temper = (meta.temper + 5).min(max_temper(mob));
                    refuse("it threw the rider off");
                }
                _ => meta.tamed = true,
            },
            "saddle" => match () {
                _ if llama => refuse("llamas cannot wear a saddle"),
                _ if baby => refuse("babies cannot wear a saddle"),
                _ if !tamed => refuse("tame it first"),
                _ => meta.saddled = true,
            },
            "equip_chest" => match () {
                _ if !llama && !matches!(mob, MobKind::Donkey | MobKind::Mule) => {
                    refuse("only donkeys, mules and llamas carry a chest")
                }
                _ if baby || !tamed => refuse("needs a tamed adult"),
                _ if meta.has_chest => refuse("it already has a chest"),
                _ => {
                    meta.has_chest = true;
                    let slots = if llama { 3 * llama_strength(Some(meta)) as usize } else { DONKEY_CHEST_SLOTS as usize };
                    meta.mob_inventory = Some(Inventory::new(slots as _));
                }
            },
            "equip_carpet" => {
                let item = armor.unwrap_or("white_carpet");
                let item = item.strip_prefix("minecraft:").unwrap_or(item).to_ascii_lowercase();
                if !item.ends_with("_carpet") || item == "moss_carpet" || item == "pale_moss_carpet" {
                    return Err(format!("'{}' is not a wool carpet", item));
                }
                match () {
                    _ if !llama => refuse("only llamas wear a carpet"),
                    _ if baby || !tamed => refuse("needs a tamed adult"),
                    _ => meta.llama_carpet = Some(item),
                }
            }
            "equip_armor" => {
                let item = armor.unwrap_or("iron_horse_armor");
                let item = item.strip_prefix("minecraft:").unwrap_or(item).to_ascii_lowercase();
                let (points, toughness) =
                    horse_armor_points(&item).ok_or_else(|| format!("'{}' is not horse armor", item))?;
                match () {
                    _ if mob != MobKind::Horse => refuse("only horses wear horse armor"),
                    _ if baby || !tamed => refuse("needs a tamed adult"),
                    _ => {
                        meta.armor = points;
                        meta.armor_toughness = toughness;
                        meta.horse_armor = Some(item);
                    }
                }
            }
            "jump" => match () {
                _ if camel => refuse("camels dash instead of jumping"),
                _ if llama => refuse("llamas cannot be steered"),
                _ if !meta.saddled => refuse("needs a saddle"),
                _ if !on_ground => refuse("already in the air"),
                _ => {
                    let strength = match meta.horse_jump_strength {
                        s if s > 0.0 => s as f64,
                        _ => super::breeding::base_mount_attributes(mob).0,
                    };
                    jumped_vy = strength * scale;
                    let ent = &mut self.entities[idx];
                    ent.vel[1] = jumped_vy;
                    // A horse that is being steered forward also leaps forward.
                    if yaw_deg.is_some() {
                        ent.vel[0] -= 0.4 * sin * scale;
                        ent.vel[2] += 0.4 * cos * scale;
                    }
                    ent.on_ground = false;
                }
            },
            "dash" => match () {
                _ if !camel => refuse("only camels dash"),
                _ if !meta.saddled => refuse("needs a saddle"),
                _ if meta.camel_sitting || meta.camel_pose_ticks > 0 => refuse("it is not standing"),
                _ if meta.camel_dash_cooldown > 0 => refuse("dash is on cooldown"),
                _ if !on_ground => refuse("already in the air"),
                _ => {
                    jumped_vy = 1.4285 * scale * 0.42;
                    let run = 22.2222 * scale * if meta.horse_speed > 0.0 { meta.horse_speed as f64 } else { 0.09 };
                    meta.camel_dash_cooldown = CAMEL_DASH_COOLDOWN;
                    let ent = &mut self.entities[idx];
                    ent.vel = [ent.vel[0] - sin * run, jumped_vy, ent.vel[2] + cos * run];
                    ent.on_ground = false;
                }
            },
            "toggle_sit" => match () {
                _ if !camel => refuse("only camels sit down"),
                _ if meta.camel_pose_ticks > 0 => refuse("it is changing pose"),
                _ => {
                    meta.camel_sitting = !meta.camel_sitting;
                    meta.camel_pose_ticks = if meta.camel_sitting { CAMEL_SIT_GT } else { CAMEL_STAND_GT };
                    meta.camel_rest_ticks = 0;
                }
            },
            "mount" => {
                let rider = passenger_id.ok_or("mount needs 'passenger_id'")?;
                let (first, second) = (meta.passenger, meta.passenger2);
                if rider == entity_id || !self.entities.iter().any(|e| e.alive && e.id == rider) {
                    return Err(format!("Cannot seat entity {}", rider));
                }
                let busy = self.entity_meta.get(&rider).is_some_and(|m| m.vehicle.is_some());
                let meta = self.entity_meta.entry(entity_id).or_default();
                match () {
                    _ if baby => refuse("babies cannot be ridden"),
                    _ if busy => refuse("the rider is already riding"),
                    _ if first.is_none() => meta.passenger = Some(rider),
                    _ if camel && second.is_none() => meta.passenger2 = Some(rider),
                    _ => refuse("no free seat"),
                }
                if refused.is_none() {
                    self.entity_meta.entry(rider).or_default().vehicle = Some(entity_id);
                    self.entity_meta_flags |= EM_HAS_PASSENGER;
                }
            }
            "dismount" => {
                let mut riders = vec![];
                for seat in [&mut meta.passenger, &mut meta.passenger2] {
                    if seat.is_some() && (passenger_id.is_none() || *seat == passenger_id) {
                        riders.extend(seat.take());
                    }
                }
                if meta.passenger.is_none() {
                    meta.passenger = meta.passenger2.take();
                }
                if riders.is_empty() {
                    refuse("nobody is riding it");
                }
                let side = self.entities[idx].half_width() + 0.5;
                let base = self.entities[idx].pos;
                for r in riders {
                    if let Some(m) = self.entity_meta.get_mut(&r) {
                        m.vehicle = None;
                    }
                    if let Some(e) = self.entities.iter_mut().find(|e| e.id == r) {
                        e.pos = [base[0] + side, base[1], base[2]];
                        e.vel = [0.0; 3];
                    }
                }
            }
            other => return Err(format!("Unknown mount action '{}'", other)),
        }
        Ok(MountResult { mob_type: mob, jumped_vy, refused })
    }

    /// Health, growth, temper and love from feeding a horse, donkey, mule, llama, camel or tadpole. `None` if it does not eat that.
    pub(super) fn feed_mount_or_tadpole(&mut self, idx: usize, mob: MobKind, item: &str) -> Option<&'static str> {
        let id = self.entities[idx].id;
        if mob == MobKind::Tadpole {
            if item != "slime_ball" {
                return None;
            }
            let meta = self.entity_meta.entry(id).or_default();
            // `AgeableMob.getSpeedUpSecondsWhenFeeding`: a tenth of what is left, in whole seconds.
            let left = TADPOLE_GROW_AGE.saturating_sub(meta.tadpole_age);
            meta.tadpole_age += left / 20 / 10 * 20;
            return Some("fed");
        }
        // Health, seconds of growth for a baby, and temper for one that is still wild.
        let llama = mob.is_llama();
        let (heal, grow_s, temper) = match (mob, item) {
            (MobKind::Camel, "cactus") => (2.0, 10, 0),
            (MobKind::Camel, _) => return None,
            (_, "wheat") if llama => (2.0, 10, 3),
            (_, "hay_block") if llama => (10.0, 90, 6),
            _ if llama => return None,
            (_, "sugar") => (1.0, 30, 3),
            (_, "wheat") => (2.0, 20, 3),
            (_, "apple") => (3.0, 60, 3),
            (_, "golden_carrot") => (4.0, 60, 5),
            (_, "golden_apple" | "enchanted_golden_apple") => (10.0, 240, 10),
            (_, "hay_block") => (20.0, 180, 0),
            _ => return None,
        };
        let loves = match item {
            "hay_block" => llama,
            _ => matches!(item, "cactus" | "golden_carrot" | "golden_apple" | "enchanted_golden_apple"),
        };
        let meta = self.entity_meta.entry(id).or_default();
        let calms = temper > 0 && meta.temper < max_temper(mob);
        let calmer = calms && !meta.tamed;
        let in_love = loves && self.fall_in_love(idx, mob);
        // A tamed one's temper only rises when the food did something else too.
        let hungry = matches!(self.entities[idx].kind, EntityKind::Mob { health, max_health, .. } if health < max_health);
        if calms && (calmer || in_love || hungry) {
            let meta = self.entity_meta.entry(id).or_default();
            meta.temper = (meta.temper + temper).min(max_temper(mob));
        }
        if let EntityKind::Mob { health, max_health, baby, .. } = &mut self.entities[idx].kind {
            let hurt = *health < *max_health;
            *health = (*health + heal).min(*max_health);
            if *baby {
                self.entity_meta.entry(id).or_default().baby_grow_ticks += grow_s * 20;
            } else if in_love {
                return Some("in_love");
            } else if !hurt && !calmer {
                return Some("noop");
            }
        }
        Some("fed")
    }

    // ---- Wandering trader --------------------------------------------------------------------------------------

    /// A wandering trader's offers, rolled on first use and fixed afterwards: a sold-out one never restocks.
    pub fn trader_offers(&mut self, entity_id: u32) -> Result<&mut Vec<TradeOffer>, String> {
        let (_, mob) = self.mob_kind_of(entity_id)?;
        if mob != MobKind::WanderingTrader {
            return Err(format!("{} is not a wandering trader", mob.as_str()));
        }
        let offers = &mut self.entity_meta.entry(entity_id).or_default().trader_offers;
        if offers.is_empty() {
            *offers = roll_trader_offers(self.rules.version, &mut self.world_rng_state)
                .ok_or("this version has no wandering traders")?;
        }
        Ok(offers)
    }

    /// Buy an offer up to `times` times. Every trade drops a 3 to 6 point experience orb.
    pub fn trade_with_trader(&mut self, entity_id: u32, offer: usize, times: u8) -> Result<TraderSale, String> {
        let offers = self.trader_offers(entity_id)?;
        let count = offers.len();
        let line = offers.get_mut(offer).ok_or_else(|| format!("offer must be 0..{}", count))?;
        let times = times.min(line.max_uses.saturating_sub(line.uses));
        line.uses += times;
        let offer = line.clone();
        let (idx, _) = self.mob_kind_of(entity_id)?;
        let [x, y, z] = self.entities[idx].pos;
        let mut xp_dropped = 0;
        for _ in 0..times {
            let value = 3 + (splitmix64(&mut self.world_rng_state) % 4) as u16;
            xp_dropped += value;
            self.spawn_simple([x, y + 0.5, z], [0.0; 3], EntityKind::XpOrb { value });
        }
        Ok(TraderSale { offer, times, xp_dropped })
    }

    // ---- Name tags ---------------------------------------------------------------------------------------------

    /// Use a name tag. Returns the easter egg the name triggers on this mob.
    pub fn name_mob(&mut self, entity_id: u32, name: &str) -> Result<Option<&'static str>, String> {
        let (idx, mob) = self.mob_kind_of(entity_id)?;
        let name: String = name.trim().chars().take(50).collect();
        if name.is_empty() {
            return Err("a blank name tag does nothing".into());
        }
        let egg = match (name.as_str(), mob) {
            ("Johnny", MobKind::Vindicator) => Some("johnny"),
            ("jeb_", MobKind::Sheep) => Some("jeb_"),
            ("Toast", MobKind::Rabbit) => Some("toast"),
            ("Dinnerbone" | "Grumm", _) => Some("dinnerbone"),
            _ => None,
        };
        let meta = self.entity_meta.entry(entity_id).or_default();
        meta.vindicator_johnny |= egg == Some("johnny");
        meta.custom_name = Some(name);
        let bp = self.entities[idx].block_pos();
        self.emit_vibration(bp, VIB_SHEAR);
        Ok(egg)
    }

    // ---- Anvil and grindstone ----------------------------------------------------------------------------------

    /// Take the result out of the anvil at `pos`. Each survival use has a 12 % chance to damage the anvil.
    pub fn use_anvil(
        &mut self,
        pos: Pos,
        left: &WorkItem,
        right: Option<&WorkItem>,
        rename: Option<&str>,
        creative: bool,
    ) -> Result<AnvilUse, String> {
        let before = get_block(&self.blocks, pos).kind_name();
        let next = match before.as_str() {
            "anvil" => Some("chipped_anvil"),
            "chipped_anvil" => Some("damaged_anvil"),
            "damaged_anvil" => None,
            _ => return Err(format!("No anvil at {}", pos)),
        };
        let work = anvil_result(left, right, rename, creative, self.rules.version.is_bedrock());
        let chipped = work.result.is_some() && !creative && splitmix64(&mut self.world_rng_state) % 100 < 12;
        if chipped {
            match next {
                Some(id) => {
                    let blk = match get_block(&self.blocks, pos) {
                        Block::Custom { props, .. } => Block::custom(id, props.clone()),
                        _ => Block::Falling {
                            kind: GravityKind::from_str(id).ok_or("unknown anvil stage")?,
                        },
                    };
                    self.set_block_sync(pos, blk);
                }
                None => {
                    self.remove_block_sync(pos);
                    self.emit_vibration(pos, VIB_BLOCK_DESTROY);
                }
            }
            self.light_cache_dirty = true;
            self.propagate_instant(&[pos], true);
        }
        let block_after = get_block(&self.blocks, pos).kind_name();
        Ok(AnvilUse { work, chipped, block_after })
    }

    pub fn use_grindstone(
        &mut self,
        pos: Pos,
        left: &WorkItem,
        right: Option<&WorkItem>,
    ) -> Result<GrindstoneUse, String> {
        if get_block(&self.blocks, pos).kind_name() != "grindstone" {
            return Err(format!("No grindstone at {}", pos));
        }
        let work = grindstone_result(left, right);
        let mut xp_dropped = 0;
        if work.result.is_some() && work.xp_base > 0 {
            let bonus = splitmix64(&mut self.world_rng_state) % work.xp_base as u64;
            xp_dropped = (work.xp_base as u64 + bonus).min(u16::MAX as u64) as u16;
            let c = pos.center();
            self.spawn_simple([c[0], c[1] + 0.6, c[2]], [0.0; 3], EntityKind::XpOrb { value: xp_dropped });
        }
        Ok(GrindstoneUse { work, xp_dropped })
    }

    /// Right-click a daylight detector: swap between day and night mode.
    pub fn toggle_daylight_detector(&mut self, pos: Pos) -> Option<bool> {
        self.note_dirty_before(pos);
        let inverted = match self.blocks.get_mut(&pos)? {
            Block::DaylightDetector { inverted, .. } => {
                *inverted = !*inverted;
                *inverted
            }
            Block::Custom { id, props, .. } if id == "daylight_detector" => {
                let now = props.get("inverted").map(String::as_str) != Some("true");
                props.insert("inverted".into(), now.to_string());
                now
            }
            _ => return None,
        };
        self.sync_fast_cell_at(pos);
        let mut ch = self.sync_daylight_detectors();
        if !ch.contains(&pos) {
            ch.push(pos);
        }
        self.propagate_instant(&ch, true);
        self.emit_vibration(pos, VIB_BLOCK_CHANGE);
        Some(inverted)
    }

    // ---- Per-tick behaviour ------------------------------------------------------------------------------------

    /// Runs after entity physics, only while one of the mobs above or a fishing bobber exists.
    pub(super) fn tick_living_extras(&mut self, changed: &mut Vec<Pos>, vibs: &mut Vec<(Pos, u8)>) {
        for idx in 0..self.entities.len() {
            if !self.entities[idx].alive {
                continue;
            }
            match self.entities[idx].kind {
                EntityKind::Projectile { kind: ProjectileKind::FishingBobber, .. } => self.tick_bobber(idx),
                EntityKind::Mob { mob_type, health, .. } if health > 0.0 => match mob_type {
                    MobKind::Bat | MobKind::Vindicator if self.lacks_ai(idx) => {}
                    _ if mob_type.is_mount() => self.tick_mount(idx, mob_type),
                    MobKind::Bat => self.tick_bat(idx),
                    MobKind::Tadpole => self.tick_tadpole(idx),
                    MobKind::WanderingTrader => self.tick_trader(idx),
                    MobKind::Vindicator => self.tick_vindicator(idx, changed, vibs),
                    _ => self.tick_animal(idx, mob_type, changed, vibs),
                },
                _ => {}
            }
            if (self.entity_meta_flags & EM_HAS_LIVING) != 0 {
                if let (true, Some(mob)) = (self.entities[idx].alive, self.entities[idx].mob_kind()) {
                    self.tick_lead(idx, mob);
                }
            }
        }
        if (self.entity_meta_flags & EM_HAS_LIVING) != 0 && self.gt % 20 == 0 {
            let flags = recompute_entity_meta_flags(&self.entity_meta);
            self.entity_meta_flags &= flags | !EM_HAS_LIVING;
        }
    }

    pub(super) fn lacks_ai(&self, idx: usize) -> bool {
        (self.entity_meta_flags & EM_HAS_NO_AI) != 0 && self.entity_meta.get(&self.entities[idx].id).is_some_and(|m| m.no_ai)
    }

    fn tick_mount(&mut self, idx: usize, mob: MobKind) {
        self.tick_breeding(idx, mob);
        let id = self.entities[idx].id;
        if mob == MobKind::Camel {
            self.entity_meta.entry(id).or_default();
        }
        let heal = splitmix64(&mut self.world_rng_state) % 900 == 0;
        let riders = self.entity_meta.get(&id).map_or([None, None], |m| [m.passenger, m.passenger2]);
        let gone = riders.map(|r| r.is_some_and(|r| !self.entities.iter().any(|e| e.alive && e.id == r)));
        let ent = &mut self.entities[idx];
        let EntityKind::Mob { health, max_health, .. } = &mut ent.kind else { return };
        if heal {
            *health = (*health + 1.0).min(*max_health);
        }
        self.grow_up(idx);
        if mob.is_llama() {
            self.tick_llama(idx, mob);
        }
        let ent = &mut self.entities[idx];
        let Some(meta) = self.entity_meta.get_mut(&id) else { return };
        if gone[0] {
            meta.passenger = None;
        }
        if gone[1] {
            meta.passenger2 = None;
        }
        if mob != MobKind::Camel {
            return;
        }
        if meta.camel_dash_cooldown > 0 {
            if meta.camel_dash_cooldown == CAMEL_DASH_COOLDOWN {
                // The dash starts from the ground, so its first tick loses speed to ground friction (0.6).
                ent.vel[0] *= 0.6;
                ent.vel[2] *= 0.6;
            }
            meta.camel_dash_cooldown -= 1;
        }
        meta.camel_pose_ticks = meta.camel_pose_ticks.saturating_sub(1);
        if meta.camel_sitting || meta.camel_pose_ticks > 0 {
            ent.vel[0] = 0.0;
            ent.vel[2] = 0.0;
        }
        self.camel_rests(idx);
    }

    /// An idle camel sits down and gets up by itself (`CamelAi.RandomSitting`), but not on a lead, in water, with a
    /// rider or while courting. 400 ticks after the last change it gets a chance every 30 to 60 ticks; that it takes
    /// two in five of them was fitted to 49 recorded changes.
    fn camel_rests(&mut self, idx: usize) {
        let ent = &self.entities[idx];
        let (fresh, grounded, cell) = (ent.age <= 1, ent.on_ground, ent.block_pos());
        let Some(m) = self.entity_meta.get(&ent.id) else { return };
        let busy = m.no_ai || m.passenger.is_some() || m.mate.is_some() || m.leash_holder.is_some() || m.leash_knot.is_some();
        let (id, left) = (ent.id, m.camel_rest_ticks);
        if left == 0 {
            let rng = &mut self.world_rng_state;
            // One that just appeared may move after a single pause.
            let mut wait = if fresh { 30 } else { CAMEL_REST_GT } + splitmix64(rng) % 46;
            while splitmix64(rng) % 5 >= 2 {
                wait += 30 + splitmix64(rng) % 31;
            }
            self.entity_meta.entry(id).or_default().camel_rest_ticks = wait.clamp(1, u16::MAX as u64) as u16;
            return;
        }
        if left > 1 {
            self.entity_meta.entry(id).or_default().camel_rest_ticks = left - 1;
        } else if !busy && grounded && !get_block(&self.blocks, cell).is_water() {
            let meta = self.entity_meta.entry(id).or_default();
            meta.camel_sitting = !meta.camel_sitting;
            meta.camel_pose_ticks = if meta.camel_sitting { CAMEL_SIT_GT } else { CAMEL_STAND_GT };
            meta.camel_rest_ticks = 0;
        }
    }

    fn tick_tadpole(&mut self, idx: usize) {
        let id = self.entities[idx].id;
        let variant = frog_variant_for(&self.environment);
        let meta = self.entity_meta.entry(id).or_default();
        meta.tadpole_age += 1;
        if meta.tadpole_age < TADPOLE_GROW_AGE {
            return;
        }
        meta.tadpole_age = 0;
        meta.frog_variant = variant;
        meta.air_lost = 0;
        if let EntityKind::Mob { mob_type, health, max_health, .. } = &mut self.entities[idx].kind {
            *mob_type = MobKind::Frog;
            *max_health = MobKind::Frog.max_health();
            *health = *max_health;
        }
    }

    fn tick_trader(&mut self, idx: usize) {
        let (id, pos, grounded) = (self.entities[idx].id, self.entities[idx].pos, self.entities[idx].on_ground);
        let daylight = self.environment.dimension.has_sky_light().then(|| sky_darken_for_time(&self.environment) < 4);
        let goals_now = !self.rules.version.goals_every_second_tick()
            || self.entities[idx].age <= 1
            || (self.gt + id as u64) % 2 == 0;
        let meta = self.entity_meta.entry(id).or_default();
        if meta.trader_despawn_ticks > 0 {
            meta.trader_despawn_ticks -= 1;
            if meta.trader_despawn_ticks == 0 {
                self.entities[idx].alive = false;
                return;
            }
        }
        if meta.no_ai {
            return;
        }
        // Vanilla `UseItemGoal`. Finishing a drink updates "is invisible" only one tick later, so when goals are
        // checked on the finishing tick the trader takes the same drink again.
        let was_invisible = meta.invisibility_ticks > 0;
        meta.invisibility_ticks = meta.invisibility_ticks.saturating_sub(1);
        if meta.drink_timer > 0 {
            meta.drink_timer -= 1;
            if meta.drink_timer == 0 {
                let milk = meta.drinking_item.take().as_deref() == Some("milk_bucket");
                meta.invisibility_ticks = if milk { 0 } else { INVISIBILITY_POTION_GT };
            }
        }
        if meta.drink_timer == 0 && goals_now {
            if let Some(item) = match (daylight, was_invisible) {
                (Some(false), false) => Some("potion"),
                (Some(true), true) => Some("milk_bucket"),
                _ => None,
            } {
                meta.drink_timer = DRINK_GT;
                meta.drinking_item = Some(item.into());
            }
        }
        // Keeps clear of zombies and illagers.
        let threat = self
            .entities
            .iter()
            .filter_map(|e| {
                let EntityKind::Mob { mob_type, .. } = e.kind else { return None };
                let range: f64 = match mob_type {
                    MobKind::Evoker => 12.0,
                    MobKind::Zombie
                    | MobKind::Husk
                    | MobKind::ZombieVillager
                    | MobKind::Drowned
                    | MobKind::Zoglin
                    | MobKind::Vindicator
                    | MobKind::Vex
                    | MobKind::Pillager => 8.0,
                    _ => return None,
                };
                let d2 = dist2(e.pos, pos);
                (e.alive && d2 <= range * range).then_some((e.pos, d2))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let (Some((from, _)), true) = (threat, grounded) {
            let (dx, dz) = (pos[0] - from[0], pos[2] - from[2]);
            let len = crate::detmath::hypot(dx, dz).max(1e-3);
            self.entities[idx].vel[0] = dx / len * 0.12;
            self.entities[idx].vel[2] = dz / len * 0.12;
        }
    }

    fn tick_vindicator(&mut self, idx: usize, changed: &mut Vec<Pos>, vibs: &mut Vec<(Pos, u8)>) {
        let (id, pos, grounded) = (self.entities[idx].id, self.entities[idx].pos, self.entities[idx].on_ground);
        let bp = self.entities[idx].block_pos();
        let (johnny, cooldown, door_ticks, door_pos) = match self.entity_meta.get_mut(&id) {
            Some(m) => {
                m.melee_cooldown = m.melee_cooldown.saturating_sub(1);
                m.vindicator_johnny |= m.custom_name.as_deref() == Some("Johnny");
                (m.vindicator_johnny, m.melee_cooldown, m.door_break_ticks, m.door_break_pos)
            }
            None => (false, 0, 0, None),
        };
        if self.environment.is_peaceful() {
            return;
        }
        let eye = [pos[0], pos[1] + 1.62, pos[2]];
        let mut targets: Vec<(f64, usize)> = self
            .entities
            .iter()
            .enumerate()
            .filter_map(|(j, e)| {
                let EntityKind::Mob { mob_type, health, .. } = e.kind else { return None };
                let illager = matches!(mob_type, MobKind::Pillager | MobKind::Vindicator | MobKind::Evoker);
                let wanted = if johnny {
                    !illager
                } else {
                    matches!(mob_type, MobKind::Villager | MobKind::WanderingTrader | MobKind::IronGolem)
                };
                let d2 = dist2(e.pos, pos);
                (j != idx && e.alive && health > 0.0 && wanted && d2 <= VINDICATOR_RANGE * VINDICATOR_RANGE)
                    .then_some((d2, j))
            })
            .collect();
        if targets.is_empty() && door_ticks == 0 {
            return;
        }
        targets.sort_by(|a, b| a.0.total_cmp(&b.0));
        let seen = targets.iter().copied().find(|&(_, j)| {
            let e = &self.entities[j];
            has_blast_los(&self.blocks, eye, [e.pos[0], e.pos[1] + e.height() * 0.85, e.pos[2]])
        });
        // Out of sight it only keeps coming during a raid, and then it hacks through wooden doors.
        let breaks_doors = self.environment.raid_active && !self.environment.is_easy();
        let chase = seen.or(if self.environment.raid_active { targets.first().copied() } else { None });
        if let (None, true, Some(&(_, j))) = (seen, breaks_doors, targets.first()) {
            let door = door_pos
                .filter(|p| is_closed_wooden_door(get_block(&self.blocks, *p)) && dist2(p.center(), pos) < 4.0)
                .or_else(|| {
                    let goal = self.entities[j].pos;
                    Dir::HORIZONTAL
                        .iter()
                        .map(|&d| bp.offset(d))
                        .filter(|p| is_closed_wooden_door(get_block(&self.blocks, *p)))
                        .min_by(|a, b| dist2(a.center(), goal).total_cmp(&dist2(b.center(), goal)))
                        .filter(|_| door_ticks > 0 || splitmix64(&mut self.world_rng_state) % 10 == 0)
                });
            let meta = self.entity_meta.entry(id).or_default();
            meta.door_break_pos = door;
            if let Some(door) = door {
                meta.door_break_ticks += 1;
                self.entities[idx].vel[0] = 0.0;
                self.entities[idx].vel[2] = 0.0;
                if self.entity_meta[&id].door_break_ticks >= DOOR_BREAK_GT {
                    let meta = self.entity_meta.entry(id).or_default();
                    meta.door_break_ticks = 0;
                    meta.door_break_pos = None;
                    for half in [door, door.offset(Dir::Up), door.offset(Dir::Down)] {
                        if is_closed_wooden_door(get_block(&self.blocks, half)) {
                            self.remove_block_sync(half);
                            self.door_powered.remove(&half);
                            changed.push(half);
                        }
                    }
                    vibs.push((door, VIB_BLOCK_DESTROY));
                    self.light_cache_dirty = true;
                }
                return;
            }
            meta.door_break_ticks = 0;
        } else if door_ticks > 0 {
            let meta = self.entity_meta.entry(id).or_default();
            meta.door_break_ticks = 0;
            meta.door_break_pos = None;
        }
        let Some((_, j)) = chase else { return };
        let (tid, tpos, reach) = (
            self.entities[j].id,
            self.entities[j].pos,
            self.entities[idx].half_width() + self.entities[j].half_width() + 0.83,
        );
        let (dx, dz) = (tpos[0] - pos[0], tpos[2] - pos[2]);
        let flat = crate::detmath::hypot(dx, dz);
        if seen.is_some() && flat <= reach && (tpos[1] - pos[1]).abs() < 2.5 {
            if cooldown == 0 {
                // Attack 5 plus an iron axe's 8, scaled by difficulty.
                let hit = match () {
                    _ if self.environment.is_easy() => 7.5,
                    _ if self.environment.is_hard() => 19.5,
                    _ => 13.0,
                };
                self.entity_meta.entry(id).or_default().melee_cooldown = 20;
                self.damage_mob_with_weapon(tid, hit, true);
                // Not a player kill.
                if let Some(m) = self.entity_meta.get_mut(&tid) {
                    m.last_hurt_by_player_ticks = 0;
                    m.last_attacker_kind = Some(MobKind::Vindicator);
                }
            }
        } else if grounded {
            self.entities[idx].vel[0] = dx / flat.max(1e-3) * 0.26;
            self.entities[idx].vel[2] = dz / flat.max(1e-3) * 0.26;
        }
    }
}
