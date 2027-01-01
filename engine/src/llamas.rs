//! Leads, llama caravans and spit, and the trader llama's countdown. Java 1.21.4 `Leashable`,
//! `LlamaFollowCaravanGoal`, `RangedAttackGoal`, `Llama.spit` and `TraderLlama`.

use super::animals::habits;
use super::interactions::dist2;
use super::*;

const LEASH_SNAP: f64 = 10.0;
const LEASH_PULL: f64 = 6.0;
const LEASH_SLACK: f64 = 2.0;
const CARAVAN_LIMIT: usize = 8;
const CARAVAN_SPEED: f64 = 2.1;
/// A llama further than this behind the one it follows drops out after two seconds.
const CARAVAN_LOST: f64 = 26.0;
const SPIT_INTERVAL: u8 = 40;
const SPIT_RANGE: f64 = 20.0;
const LLAMA_SPEED: f64 = 0.175;

/// Chest columns of a llama; each one has three slots.
pub fn llama_strength(meta: Option<&EntityMeta>) -> u8 {
    match meta.map_or(0, |m| m.llama_strength) {
        0 => 3,
        s => s.min(5),
    }
}

impl Simulator {
    /// Tie a mob to an entity or a fence, or take its lead off (`None`, `None`). `Ok(Some(..))` says why not.
    pub fn leash_mob(
        &mut self,
        entity_id: u32,
        holder: Option<u32>,
        knot: Option<Pos>,
    ) -> Result<Option<&'static str>, String> {
        let (idx, mob) = self.mob_kind_of(entity_id)?;
        if holder.is_none() && knot.is_none() {
            let held = self.entity_meta.get(&entity_id).is_some_and(|m| m.leash_holder.is_some() || m.leash_knot.is_some());
            if !held {
                return Ok(Some("it is not on a lead"));
            }
            self.drop_lead(idx);
            return Ok(None);
        }
        if !(mob.grows_up() || matches!(mob, MobKind::IronGolem | MobKind::SnowGolem | MobKind::Allay | MobKind::Parrot | MobKind::Frog))
            || matches!(mob, MobKind::Villager | MobKind::Turtle)
        {
            return Ok(Some("this mob cannot be leashed"));
        }
        let at = match (holder, knot) {
            (Some(h), _) => {
                let other = self.entities.iter().find(|e| e.alive && e.id == h && h != entity_id);
                other.ok_or_else(|| format!("No alive entity with id {}", h))?.pos
            }
            (_, Some(p)) => {
                let id = get_block(&self.blocks, p).kind_name();
                if !id.ends_with("fence") {
                    return Ok(Some("a lead can only be tied to a fence"));
                }
                p.center()
            }
            _ => unreachable!(),
        };
        if dist2(at, self.entities[idx].pos) > LEASH_SNAP * LEASH_SNAP {
            return Ok(Some("too far away"));
        }
        let meta = self.entity_meta.entry(entity_id).or_default();
        (meta.leash_holder, meta.leash_knot) = (holder, if holder.is_some() { None } else { knot });
        self.entity_meta_flags |= EM_HAS_LIVING;
        Ok(None)
    }

    fn drop_lead(&mut self, idx: usize) {
        let (id, pos) = (self.entities[idx].id, self.entities[idx].pos);
        if let Some(m) = self.entity_meta.get_mut(&id) {
            (m.leash_holder, m.leash_knot) = (None, None);
        }
        self.spawn_simple(pos, [0.0, 0.2, 0.0], EntityKind::Item { name: "lead".into(), count: 1 });
    }

    /// `Leashable.tickLeash`: snaps past 10 blocks, yanks past 6, and the mob walks after its holder past 2.
    pub(super) fn tick_lead(&mut self, idx: usize, mob: MobKind) {
        let Some(m) = self.entity_meta.get(&self.entities[idx].id) else { return };
        let at = match (m.leash_holder, m.leash_knot) {
            (Some(h), _) => self.entities.iter().find(|e| e.alive && e.id == h).map(|e| e.pos),
            (None, Some(p)) => get_block(&self.blocks, p)
                .kind_name()
                .ends_with("fence")
                .then(|| [p.x as f64 + 0.5, p.y as f64 + 0.375, p.z as f64 + 0.5]),
            _ => return,
        };
        let pos = self.entities[idx].pos;
        let Some(at) = at.filter(|&a| dist2(a, pos) <= LEASH_SNAP * LEASH_SNAP) else {
            self.drop_lead(idx);
            return;
        };
        let far = dist2(at, pos).sqrt();
        if far > LEASH_PULL {
            let ent = &mut self.entities[idx];
            for axis in 0..3 {
                let d = (at[axis] - pos[axis]) / far;
                ent.vel[axis] += (d * d * 0.4).copysign(d);
            }
        } else if far > LEASH_SLACK {
            let speed = match mob {
                _ if mob.is_llama() => LLAMA_SPEED * 2.0,
                _ if mob.is_mount() => super::breeding::base_mount_attributes(mob).1,
                _ => habits(mob).map_or(0.25, |h| h.speed),
            };
            self.follow(idx, at, speed);
        }
    }

    /// Walk towards a point two blocks short of `to`. The path ends a block before that, so 3 to 4 blocks stay between.
    fn follow(&mut self, idx: usize, to: [f64; 3], speed: f64) {
        let me = &self.entities[idx];
        let far = dist2(to, me.pos).sqrt();
        if far > LEASH_SLACK {
            let part = (far - LEASH_SLACK) / far;
            let goal = std::array::from_fn(|i| me.pos[i] + (to[i] - me.pos[i]) * part);
            let (next, near) = Self::path_step(me, to, goal);
            self.stroll(idx, next, speed, near);
        }
    }

    fn is_leashed(&self, id: u32) -> bool {
        self.entity_meta.get(&id).is_some_and(|m| m.leash_holder.is_some() || m.leash_knot.is_some())
    }

    /// The caravan ahead of `id` has a leashed llama at its front and room for another one.
    fn caravan_is_led(&self, mut id: u32) -> bool {
        for _ in 0..CARAVAN_LIMIT {
            let Some(head) = self.entity_meta.get(&id).and_then(|m| m.caravan_head) else { return false };
            if self.is_leashed(head) {
                return true;
            }
            id = head;
        }
        false
    }

    fn leave_caravan(&mut self, id: u32) {
        let Some(head) = self.entity_meta.get_mut(&id).and_then(|m| m.caravan_head.take()) else { return };
        if let Some(m) = self.entity_meta.get_mut(&head).filter(|m| m.caravan_tail == Some(id)) {
            m.caravan_tail = None;
        }
    }

    fn tick_caravan(&mut self, idx: usize) {
        let (id, pos) = (self.entities[idx].id, self.entities[idx].pos);
        if let Some(tail) = self.entity_meta.get(&id).and_then(|m| m.caravan_tail) {
            if !self.entities.iter().any(|e| e.alive && e.id == tail) {
                self.entity_meta.entry(id).or_default().caravan_tail = None;
            }
        }
        if let Some(head) = self.entity_meta.get(&id).and_then(|m| m.caravan_head) {
            let to = self.entities.iter().find(|e| e.alive && e.id == head).map(|e| e.pos);
            match to {
                Some(to) if self.caravan_is_led(id) && dist2(to, pos) <= CARAVAN_LOST * CARAVAN_LOST => {
                    self.follow(idx, to, LLAMA_SPEED * CARAVAN_SPEED);
                }
                _ => self.leave_caravan(id),
            }
            return;
        }
        if self.is_leashed(id) || self.goals_rest(idx) {
            return;
        }
        // First the tail of a caravan that already walks, then a llama on a lead.
        let find = |want_follower: bool| {
            self.entities
                .iter()
                .filter(|e| e.alive && e.id != id && e.mob_kind().is_some_and(MobKind::is_llama))
                .filter(|e| {
                    (e.pos[0] - pos[0]).abs() <= 9.9 && (e.pos[1] - pos[1]).abs() <= 5.87 && (e.pos[2] - pos[2]).abs() <= 9.9
                })
                .filter(|e| {
                    let m = self.entity_meta.get(&e.id);
                    let follows = m.is_some_and(|m| m.caravan_head.is_some());
                    m.is_none_or(|m| m.caravan_tail.is_none())
                        && if want_follower { follows } else { self.is_leashed(e.id) }
                })
                .map(|e| (dist2(e.pos, pos), e.id))
                .min_by(|a, b| a.0.total_cmp(&b.0))
        };
        let Some((d2, head)) = find(true).or_else(|| find(false)) else { return };
        if d2 < LEASH_SLACK * LEASH_SLACK || !(self.is_leashed(head) || self.caravan_is_led(head)) {
            return;
        }
        self.entity_meta.entry(head).or_default().caravan_tail = Some(id);
        self.entity_meta.entry(id).or_default().caravan_head = Some(head);
    }

    /// Goals start only every second tick since 1.17.
    fn goals_rest(&self, idx: usize) -> bool {
        let e = &self.entities[idx];
        self.rules.version.goals_every_second_tick() && e.age > 1 && (self.gt + e.id as u64) % 2 != 0
    }

    /// What a llama spits at: wild wolves within 4 blocks; trader llamas also zombies and illagers within 16.
    fn spit_reach(&self, me: MobKind, ent: &Entity) -> f64 {
        let Some(mob) = ent.mob_kind() else { return 0.0 };
        match mob {
            MobKind::Wolf if !self.entity_meta.get(&ent.id).is_some_and(|m| m.tamed) => 4.0,
            MobKind::Zombie
            | MobKind::Husk
            | MobKind::Drowned
            | MobKind::ZombieVillager
            | MobKind::Pillager
            | MobKind::Vindicator
            | MobKind::Evoker
                if me == MobKind::TraderLlama =>
            {
                16.0
            }
            _ => 0.0,
        }
    }

    fn sees(&self, from: usize, to: usize) -> bool {
        let eye = |e: &Entity| [e.pos[0], e.pos[1] + e.height() * 0.85, e.pos[2]];
        has_blast_los(&self.blocks, eye(&self.entities[from]), eye(&self.entities[to]))
    }

    fn tick_spit(&mut self, idx: usize, mob: MobKind) {
        let (id, pos) = (self.entities[idx].id, self.entities[idx].pos);
        let target = self.entity_meta.get(&id).and_then(|m| m.spit_target);
        let held = target.and_then(|t| self.entities.iter().position(|e| e.alive && e.id == t)).filter(|&j| {
            let reach = self.spit_reach(mob, &self.entities[j]);
            dist2(self.entities[j].pos, pos) <= reach * reach
        });
        let Some(j) = held else {
            if target.is_some() {
                self.entity_meta.entry(id).or_default().spit_target = None;
            }
            if self.goals_rest(idx) {
                return;
            }
            let found = (0..self.entities.len())
                .filter(|&j| j != idx && self.entities[j].alive)
                .filter_map(|j| {
                    let reach = self.spit_reach(mob, &self.entities[j]);
                    let d2 = dist2(self.entities[j].pos, pos);
                    (reach > 0.0 && d2 <= reach * reach).then_some((d2, j))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((_, j)) = found else { return };
            // It looks for wolves once in 8 goal checks and for zombies and illagers once in 5.
            let one_in = if self.entities[j].mob_kind() == Some(MobKind::Wolf) { 8 } else { 5 };
            if splitmix64(&mut self.world_rng_state) % one_in != 0 || !self.sees(idx, j) {
                return;
            }
            let target = self.entities[j].id;
            let meta = self.entity_meta.entry(id).or_default();
            (meta.spit_target, meta.spit_cooldown) = (Some(target), SPIT_INTERVAL + 1);
            return;
        };
        let meta = self.entity_meta.entry(id).or_default();
        meta.spit_cooldown = meta.spit_cooldown.saturating_sub(1);
        if meta.spit_cooldown > 0 {
            return;
        }
        meta.spit_cooldown = SPIT_INTERVAL;
        if dist2(self.entities[j].pos, pos) <= SPIT_RANGE * SPIT_RANGE && self.sees(idx, j) {
            self.spit(idx, j);
        }
    }

    fn spit(&mut self, idx: usize, at: usize) {
        let (me, target) = (&self.entities[idx], &self.entities[at]);
        let (id, pos, to) = (me.id, me.pos, target.pos);
        let flat = crate::detmath::hypot(to[0] - pos[0], to[2] - pos[2]).max(1e-6);
        let reach = (me.half_width() * 2.0 + 1.0) * 0.5;
        // From the mouth: eye height 1.7765, a tenth lower.
        let from = [
            pos[0] + (to[0] - pos[0]) / flat * reach,
            pos[1] + me.height() * 0.95 - 0.1,
            pos[2] + (to[2] - pos[2]) / flat * reach,
        ];
        let aim = [to[0] - pos[0], to[1] + target.height() / 3.0 - from[1] + flat * 0.2, to[2] - pos[2]];
        let len = (aim[0] * aim[0] + aim[1] * aim[1] + aim[2] * aim[2]).sqrt();
        let rng = &mut self.world_rng_state;
        let mut unit = || (splitmix64(rng) >> 11) as f64 / (1u64 << 53) as f64;
        let vel = aim.map(|a| (a / len + 0.172275 * (unit() - unit())) * 1.5);
        let kind = EntityKind::Projectile { kind: ProjectileKind::LlamaSpit, stuck: false };
        let spit = self.spawn_simple(from, vel, kind);
        self.entity_meta.entry(spit).or_default().fireball_source_id = Some(id);
        let cell = Pos::new(from[0].floor() as i32, from[1].floor() as i32, from[2].floor() as i32);
        self.emit_vibration(cell, VIB_PROJECTILE_SHOOT);
    }

    /// False once a trader llama's time is up. A tamed one, one tied to anything but a trader, or a ridden one stays.
    fn trader_llama_stays(&mut self, idx: usize) -> bool {
        let id = self.entities[idx].id;
        let Some(m) = self.entity_meta.get(&id) else { return true };
        if m.trader_despawn_ticks == 0 || m.tamed || m.leash_knot.is_some() || m.passenger.is_some() {
            return true;
        }
        let left = match m.leash_holder {
            None => m.trader_despawn_ticks - 1,
            Some(h) => {
                let trader = self.entities.iter().any(|e| e.alive && e.id == h && e.mob_kind() == Some(MobKind::WanderingTrader));
                let time = self.entity_meta.get(&h).map_or(0, |t| t.trader_despawn_ticks);
                if !trader || time == 0 {
                    return true;
                }
                time - 1
            }
        };
        self.entity_meta.entry(id).or_default().trader_despawn_ticks = left;
        left > 0
    }

    pub(super) fn tick_llama(&mut self, idx: usize, mob: MobKind) {
        if mob == MobKind::TraderLlama && !self.trader_llama_stays(idx) {
            self.entities[idx].alive = false;
            return;
        }
        if !self.lacks_ai(idx) {
            self.tick_caravan(idx);
            self.tick_spit(idx, mob);
        }
    }
}
