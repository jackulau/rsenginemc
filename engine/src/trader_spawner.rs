//! Wandering traders that arrive by themselves, each with two trader llamas on leads.
//! Java 1.21.4 `WanderingTraderSpawner` and `TraderLlama.finalizeSpawn`.

use super::breeding::wild_health;
use super::interactions::dist2;
use super::*;
use crate::world_logic::{is_non_spawn_blocking_space, is_spawnable_surface};

const CHECK_GT: u16 = 1200;
const DAY_GT: u16 = 24_000;
const CHANCE_STEP: u8 = 25;
const MAX_CHANCE: u8 = 75;
const TRADER_RANGE: i32 = 48;
const LLAMA_RANGE: i32 = 4;
const TRIES: u32 = 10;
/// How long a trader that came by itself stays.
pub const TRADER_STAY_GT: u32 = 48_000;

/// The countdown to the next daily roll and the chance (in percent) it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TraderSpawner {
    pub check_in: u16,
    pub day_left: u16,
    pub chance: u8,
}

impl Default for TraderSpawner {
    fn default() -> Self {
        Self { check_in: CHECK_GT, day_left: DAY_GT, chance: CHANCE_STEP }
    }
}

impl Simulator {
    /// One tick of the daily roll: 25% on the first day, 25 more after each miss up to 75, and then one in ten.
    pub(super) fn tick_trader_spawner(&mut self) {
        let clock = &mut self.trader_spawner;
        clock.check_in = clock.check_in.saturating_sub(1);
        if clock.check_in > 0 {
            return;
        }
        clock.check_in = CHECK_GT;
        clock.day_left = clock.day_left.saturating_sub(CHECK_GT);
        if clock.day_left > 0 {
            return;
        }
        clock.day_left = DAY_GT;
        let chance = clock.chance as u64;
        clock.chance = (clock.chance + CHANCE_STEP).min(MAX_CHANCE);
        if splitmix64(&mut self.world_rng_state) % 100 > chance {
            return;
        }
        let Some(player) = self.environment.player_pos else {
            // With nobody online the roll counts as a success.
            self.trader_spawner.chance = CHANCE_STEP;
            return;
        };
        if splitmix64(&mut self.world_rng_state) % 10 == 0 && self.spawn_wandering_trader(player).is_ok() {
            self.trader_spawner.chance = CHANCE_STEP;
        }
    }

    /// How many ticks nothing but the countdown to the next check happens.
    pub(super) fn ticks_until_trader_check(&mut self) -> u64 {
        self.environment.trader_spawning = false;
        let idle = self.is_completely_idle();
        self.environment.trader_spawning = true;
        if idle { self.trader_spawner.check_in.saturating_sub(1) as u64 } else { 0 }
    }

    /// A trader with two llamas within 48 blocks of the village bell near `around`, or of `around` itself.
    /// Returns the ids, the trader first. `Err` says why none came.
    pub fn spawn_wandering_trader(&mut self, around: [f64; 3]) -> Result<Vec<u32>, &'static str> {
        if self.rules.version < MinecraftVersion::Java1_16 {
            return Err("wandering traders came with Java 1.14");
        }
        if self.environment.dimension != Dimension::Overworld {
            return Err("traders only come in the Overworld");
        }
        let reach = (TRADER_RANGE * TRADER_RANGE) as f64;
        let bell = self
            .blocks
            .iter()
            .filter(|(_, b)| matches!(b, Block::Custom { id, .. } if id == "bell"))
            .map(|(&p, _)| (dist2(p.center(), around), p))
            .filter(|&(d2, _)| d2 <= reach)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let centre = bell.map_or(Pos::new(around[0].floor() as i32, around[1].floor() as i32, around[2].floor() as i32), |(_, p)| p);
        let spot = self.surface_near(centre, TRADER_RANGE).ok_or("no open ground found in ten tries")?;
        let roomy = (0..12).all(|i| is_non_spawn_blocking_space(self.blocks.get(&spot.add(i % 2, i / 4, i / 2 % 2))));
        if !roomy {
            return Err("not enough room at the chosen spot");
        }
        let meta = EntityMeta { trader_despawn_ticks: TRADER_STAY_GT, ..EntityMeta::default() };
        let trader = self.spawn_adult(MobKind::WanderingTrader, spot, MobKind::WanderingTrader.max_health(), meta);
        let mut ids = vec![trader];
        for _ in 0..2 {
            let Some(at) = self.surface_near(spot, LLAMA_RANGE) else { continue };
            let rng = &mut self.world_rng_state;
            let most = if splitmix64(rng) % 100 < 4 { 5 } else { 3 };
            let meta = EntityMeta {
                llama_strength: 1 + (splitmix64(rng) % most) as u8,
                llama_variant: (splitmix64(rng) % 4) as u8,
                trader_despawn_ticks: TRADER_STAY_GT - 1,
                leash_holder: Some(trader),
                ..EntityMeta::default()
            };
            let hp = wild_health(rng) as f32;
            ids.push(self.spawn_adult(MobKind::TraderLlama, at, hp, meta));
        }
        self.entity_meta_flags |= EM_HAS_LIVING;
        Ok(ids)
    }

    fn spawn_adult(&mut self, mob: MobKind, at: Pos, hp: f32, meta: EntityMeta) -> u32 {
        let pos = [at.x as f64 + 0.5, at.y as f64, at.z as f64 + 0.5];
        let id = self.spawn_baby(mob, pos, hp, meta);
        if let Some(Entity { kind: EntityKind::Mob { baby, .. }, .. }) = self.entities.last_mut() {
            *baby = false;
        }
        id
    }

    /// A random column within `range` whose top block a mob can stand on, in ten tries.
    fn surface_near(&mut self, centre: Pos, range: i32) -> Option<Pos> {
        for _ in 0..TRIES {
            let mut offset = || (splitmix64(&mut self.world_rng_state) % (2 * range) as u64) as i32 - range;
            let (x, z) = (centre.x + offset(), centre.z + offset());
            let top = self.blocks.iter().filter(|(p, b)| p.x == x && p.z == z && !b.is_air()).max_by_key(|(p, _)| p.y);
            let Some((&ground, block)) = top else { continue };
            let feet = ground.offset(Dir::Up);
            if is_spawnable_surface(block) {
                return Some(feet);
            }
        }
        None
    }
}
