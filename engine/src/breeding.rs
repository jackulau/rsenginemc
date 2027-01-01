//! Breeding of horses, donkeys and camels, and foals following an adult. Java 1.21.4 `BreedGoal`,
//! `AbstractHorse.createOffspringAttribute`, `Horse.getBreedOffspring` and `AnimalMakeLove` (camels).

use super::interactions::dist2;
use super::*;

/// Ticks a fed adult stays in love.
pub const LOVE_GT: u16 = 600;
/// Ticks before a parent can be bred again.
pub const BREED_COOLDOWN_GT: u16 = 6000;
/// Horses and donkeys: how long a pair courts before the foal appears, and when it gives up.
const COURT_GT: u8 = 60;
const COURT_GIVE_UP_GT: u8 = 120;
const COURT_RANGE: f64 = 8.0;
const CAMEL_COURT_RANGE: f64 = 16.0;
/// The pair must be closer than this when the foal is due.
const MATE_RANGE: f64 = 3.0;
const FOLLOW_RANGE: f64 = 16.0;

/// Lowest and highest value a horse can roll for max health, jump strength and movement speed.
const HEALTH_RANGE: (f64, f64) = (15.0, 30.0);
const JUMP_RANGE: (f64, f64) = (0.4, 1.0);
const SPEED_RANGE: (f64, f64) = (0.1125, 0.3375);

fn unit(rng: &mut u64) -> f64 {
    (splitmix64(rng) >> 11) as f64 / (1u64 << 53) as f64
}

/// 1.19.4+: around the parents' average, spread wider the more they differ, reflected back into range.
pub fn offspring_attribute(a: f64, b: f64, (min, max): (f64, f64), rng: &mut u64) -> f64 {
    let (a, b) = (a.clamp(min, max), b.clamp(min, max));
    let spread = (a - b).abs() + 0.15 * (max - min) * 2.0;
    let roll = (unit(rng) + unit(rng) + unit(rng)) / 3.0 - 0.5;
    let value = (a + b) / 2.0 + spread * roll;
    if value > max {
        max - (value - max)
    } else if value < min {
        min + (min - value)
    } else {
        value
    }
}

/// A wild horse's rolls: health in whole points, jump and speed from three uniform draws.
fn wild_health(rng: &mut u64) -> f64 {
    (15 + splitmix64(rng) % 8 + splitmix64(rng) % 9) as f64
}
fn wild_jump(rng: &mut u64) -> f64 {
    0.4 + 0.2 * (unit(rng) + unit(rng) + unit(rng))
}
fn wild_speed(rng: &mut u64) -> f64 {
    (0.45 + 0.3 * (unit(rng) + unit(rng) + unit(rng))) * 0.25
}

/// Coat of a foal: each parent's colour 4 in 9 and a random one 1 in 9; markings 2, 2 and 1 in 5.
pub fn offspring_variant(a: u16, b: u16, rng: &mut u64) -> u16 {
    let coat = match splitmix64(rng) % 9 {
        0..=3 => a & 0xff,
        4..=7 => b & 0xff,
        _ => (splitmix64(rng) % 7) as u16,
    };
    let marks = match splitmix64(rng) % 5 {
        0..=1 => a >> 8,
        2..=3 => b >> 8,
        _ => (splitmix64(rng) % 5) as u16,
    };
    coat | marks << 8
}

/// Jump strength and speed a mount has without rolled attributes.
pub(super) fn base_mount_attributes(mob: MobKind) -> (f64, f64) {
    match mob {
        MobKind::Horse => (0.7, 0.225),
        MobKind::Camel => (0.42, 0.09),
        _ => (0.5, 0.175),
    }
}

impl Simulator {
    /// Jump strength and movement speed of a mount.
    fn mount_attributes(&self, id: u32, mob: MobKind) -> (f64, f64) {
        let (jump, speed) = base_mount_attributes(mob);
        let meta = self.entity_meta.get(&id);
        let pick = |v: f32, base: f64| if v > 0.0 { v as f64 } else { base };
        (
            pick(meta.map_or(0.0, |m| m.horse_jump_strength), jump),
            pick(meta.map_or(0.0, |m| m.horse_speed), speed),
        )
    }

    /// Golden carrot or golden apple (cactus for camels) on a tamed adult that is ready to breed.
    pub(super) fn fall_in_love(&mut self, idx: usize, mob: MobKind) -> bool {
        let ent = &self.entities[idx];
        let baby = matches!(ent.kind, EntityKind::Mob { baby: true, .. });
        let meta = self.entity_meta.entry(ent.id).or_default();
        let ready = !baby
            && meta.breed_cooldown == 0
            && meta.in_love_ticks == 0
            && (meta.tamed || mob == MobKind::Camel);
        if ready {
            meta.in_love_ticks = LOVE_GT;
        }
        ready
    }

    /// `AbstractHorse.canParent`, with the love check of `canMate`. Mules never pass.
    fn can_parent(&self, ent: &Entity) -> bool {
        let EntityKind::Mob { mob_type, health, max_health, baby, .. } = ent.kind else { return false };
        matches!(mob_type, MobKind::Horse | MobKind::Donkey | MobKind::Camel)
            && ent.alive
            && !baby
            && health >= max_health
            && self.entity_meta.get(&ent.id).is_some_and(|m| {
                m.in_love_ticks > 0 && (m.tamed || mob_type == MobKind::Camel) && m.passenger.is_none() && m.vehicle.is_none()
            })
    }

    fn find_mate(&self, idx: usize, mob: MobKind) -> Option<u32> {
        let me = &self.entities[idx];
        if !self.can_parent(me) {
            return None;
        }
        let camel = mob == MobKind::Camel;
        let range = if camel { CAMEL_COURT_RANGE } else { COURT_RANGE };
        self.entities
            .iter()
            .filter(|e| e.id != me.id && (e.mob_kind() == Some(MobKind::Camel)) == camel && self.can_parent(e))
            .map(|e| (dist2(e.pos, me.pos), e.id))
            .filter(|&(d2, _)| d2 <= range * range)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id)
    }

    /// One tick of a mob's `MoveControl` walking to a point; ground friction takes its share after the move.
    fn walk_towards(&mut self, idx: usize, to: [f64; 3], speed: f64, stop: f64) {
        let ent = &mut self.entities[idx];
        let (dx, dz) = (to[0] - ent.pos[0], to[2] - ent.pos[2]);
        let flat = crate::detmath::hypot(dx, dz);
        if flat > stop && ent.on_ground {
            let v = (0.98 * speed * speed).min(flat - stop);
            ent.vel[0] += dx / flat * v;
            ent.vel[2] += dz / flat * v;
        }
    }

    /// Courtship, love and following, once per tick for every mount.
    pub(super) fn tick_breeding(&mut self, idx: usize, mob: MobKind) {
        let id = self.entities[idx].id;
        let EntityKind::Mob { baby, hurt_cooldown, .. } = self.entities[idx].kind else { return };
        if baby {
            if let Some(m) = self.entity_meta.get_mut(&id) {
                m.in_love_ticks = 0;
            }
            self.follow_adult(idx, mob);
            return;
        }
        let Some(meta) = self.entity_meta.get_mut(&id) else { return };
        if meta.breed_cooldown > 0 {
            meta.in_love_ticks = 0;
        }
        // Taking damage ends the mood.
        if hurt_cooldown >= 9 {
            meta.in_love_ticks = 0;
        }
        if meta.in_love_ticks == 0 {
            meta.court_ticks = 0;
            meta.mate = None;
            return;
        }
        if mob == MobKind::Camel {
            self.court_camel(idx);
        } else {
            self.court_horse(idx, mob);
        }
        if let Some(m) = self.entity_meta.get_mut(&id) {
            m.in_love_ticks = m.in_love_ticks.saturating_sub(1);
        }
    }

    fn mate_index(&self, mate: Option<u32>) -> Option<usize> {
        self.entities.iter().position(|e| Some(e.id) == mate && e.alive && self.can_parent(e))
    }

    fn court_horse(&mut self, idx: usize, mob: MobKind) {
        let id = self.entities[idx].id;
        let (mate, ticks) = self.entity_meta.get(&id).map_or((None, 0), |m| (m.mate, m.court_ticks));
        // Goals run on the first tick and then every second one; the walk itself never pauses.
        let age = self.entities[idx].age;
        let every_second = self.rules.version.goals_every_second_tick();
        if every_second && age > 1 && (age + id as u64) % 2 != 0 {
            if let Some(mate) = mate {
                self.approach_mate(idx, mate);
            }
            return;
        }
        let (mate, ticks) = match self.mate_index(mate).filter(|_| ticks < COURT_GIVE_UP_GT) {
            Some(j) => (self.entities[j].id, ticks),
            None => match self.find_mate(idx, mob) {
                Some(found) => (found, 0),
                None => {
                    let meta = self.entity_meta.entry(id).or_default();
                    (meta.mate, meta.court_ticks) = (None, 0);
                    return;
                }
            },
        };
        let ticks = ticks + if every_second { 2 } else { 1 };
        let meta = self.entity_meta.entry(id).or_default();
        (meta.mate, meta.court_ticks) = (Some(mate), ticks);
        self.approach_mate(idx, mate);
        if ticks >= COURT_GT {
            self.try_birth(idx, mate);
        }
    }

    /// Camels pick a moment 60 to 109 ticks ahead and need to be close at exactly that time.
    fn court_camel(&mut self, idx: usize) {
        let id = self.entities[idx].id;
        let (mate, left) = self.entity_meta.get(&id).map_or((None, 0), |m| (m.mate, m.court_ticks));
        if let Some(j) = self.mate_index(mate) {
            let mate = self.entities[j].id;
            self.approach_mate(idx, mate);
            if left > 1 {
                self.entity_meta.entry(id).or_default().court_ticks = left - 1;
            } else if left == 1 {
                let born = self.try_birth(idx, mate);
                for cid in [id, mate] {
                    let meta = self.entity_meta.entry(cid).or_default();
                    (meta.mate, meta.court_ticks) = (None, 0);
                }
                if !born {
                    return;
                }
            }
            return;
        }
        // A camel looks around every 20 ticks, each on its own beat.
        let looks = (self.entities[idx].age + splitmix64(&mut (id as u64)) % 20) % 20 == 0;
        let Some(mate) = self.find_mate(idx, MobKind::Camel).filter(|_| looks) else {
            let meta = self.entity_meta.entry(id).or_default();
            (meta.mate, meta.court_ticks) = (None, 0);
            return;
        };
        let due = 60 + (splitmix64(&mut self.world_rng_state) % 50) as u8;
        let meta = self.entity_meta.entry(id).or_default();
        (meta.mate, meta.court_ticks) = (Some(mate), due);
        // The partner walks over too, but only the one that started has the timer.
        let other = self.entity_meta.entry(mate).or_default();
        (other.mate, other.court_ticks) = (Some(id), 0);
    }

    fn approach_mate(&mut self, idx: usize, mate: u32) {
        let Some(j) = self.entities.iter().position(|e| e.id == mate) else { return };
        let me = &self.entities[idx];
        let Some(mob) = me.mob_kind() else { return };
        if self.entity_meta.get(&me.id).is_some_and(|m| m.camel_sitting || m.camel_pose_ticks > 0) {
            return;
        }
        let stop = if mob == MobKind::Camel { 2.0 } else { me.half_width() + self.entities[j].half_width() };
        let speed = self.mount_attributes(me.id, mob).1;
        self.walk_towards(idx, self.entities[j].pos, speed, stop);
    }

    fn try_birth(&mut self, idx: usize, mate: u32) -> bool {
        let Some(j) = self.entities.iter().position(|e| e.id == mate) else { return false };
        let (pos, id) = (self.entities[idx].pos, self.entities[idx].id);
        if dist2(pos, self.entities[j].pos) >= MATE_RANGE * MATE_RANGE {
            return false;
        }
        let (Some(a), Some(b)) = (self.entities[idx].mob_kind(), self.entities[j].mob_kind()) else { return false };
        let foal = if a == b { a } else { MobKind::Mule };
        let mut meta = EntityMeta::default();
        let mut hp = foal.max_health();
        if foal != MobKind::Camel {
            let max_hp = |e: &Entity| match e.kind {
                EntityKind::Mob { max_health, .. } => max_health as f64,
                _ => 0.0,
            };
            let parents = [
                (max_hp(&self.entities[idx]), max_hp(&self.entities[j]), HEALTH_RANGE),
                (self.mount_attributes(id, a).0, self.mount_attributes(mate, b).0, JUMP_RANGE),
                (self.mount_attributes(id, a).1, self.mount_attributes(mate, b).1, SPEED_RANGE),
            ];
            let rng = &mut self.world_rng_state;
            let [health, jump, speed] = if self.rules.foal_stats_bounded_by_parents {
                parents.map(|(x, y, range)| offspring_attribute(x, y, range, rng))
            } else {
                // Before 1.19.4, and on Bedrock: the average of both parents and a fresh wild roll.
                let wild = [wild_health(rng), wild_jump(rng), wild_speed(rng)];
                std::array::from_fn(|i| (parents[i].0 + parents[i].1 + wild[i]) / 3.0)
            };
            hp = health as f32;
            meta.horse_jump_strength = jump as f32;
            meta.horse_speed = speed as f32;
            if foal == MobKind::Horse {
                let coat = |id: u32| self.entity_meta.get(&id).map_or(0, |m| m.horse_variant);
                let (x, y) = (coat(id), coat(mate));
                meta.horse_variant = offspring_variant(x, y, &mut self.world_rng_state);
            }
        }
        let kind = EntityKind::Mob {
            mob_type: foal,
            health: hp,
            max_health: hp,
            sheared: false,
            baby: true,
            ai_timer: 10,
            fall_distance: 0.0,
            hurt_cooldown: 0,
            on_fire: 0,
        };
        let child = self.spawn_simple(pos, [0.0; 3], kind);
        self.entity_meta.insert(child, meta);
        for parent in [id, mate] {
            let meta = self.entity_meta.entry(parent).or_default();
            meta.in_love_ticks = 0;
            meta.court_ticks = 0;
            meta.mate = None;
            meta.breed_cooldown = BREED_COOLDOWN_GT;
        }
        self.entity_meta_flags |= EM_HAS_STATUS;
        let value = 1 + (splitmix64(&mut self.world_rng_state) % 7) as u16;
        self.spawn_simple(pos, [0.0; 3], EntityKind::XpOrb { value });
        true
    }

    /// A foal more than three blocks (camels: five) from the nearest adult of its kind walks to it.
    fn follow_adult(&mut self, idx: usize, mob: MobKind) {
        let me = &self.entities[idx];
        let (pos, id) = (me.pos, me.id);
        let keep = if mob == MobKind::Camel { 5.0 } else { 3.0 };
        let adult = self
            .entities
            .iter()
            .filter(|e| e.alive && e.id != id && matches!(e.kind, EntityKind::Mob { mob_type, baby: false, .. } if mob_type == mob))
            .map(|e| (dist2(e.pos, pos), e.pos))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((d2, to)) = adult {
            if d2 > keep * keep && d2 <= FOLLOW_RANGE * FOLLOW_RANGE {
                let speed = self.mount_attributes(id, mob).1;
                self.walk_towards(idx, to, speed, keep);
            }
        }
    }
}
