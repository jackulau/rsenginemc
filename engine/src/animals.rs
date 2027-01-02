//! Farm animals, pets and bats: what they eat, who breeds with whom and what is born, growing up, turtle nests,
//! frogspawn, sniffer eggs and bat flight. Java 1.21.4 `Animal`, `AgeableMob` and the classes named below.

use super::breeding::LOVE_GT;
use super::interactions::{dist2, BABY_GROW_GT};
use super::*;

/// How a species walks while courting or following a parent.
pub(super) struct Habits {
    /// Movement speed attribute.
    pub speed: f64,
    /// Multiplier on it while courting.
    pub court: f64,
    /// Multiplier while a baby follows an adult. `0.0` = babies of this kind do not follow.
    pub follow: f64,
    /// `AnimalMakeLove` (brain) instead of `BreedGoal`.
    pub brain: bool,
}

pub(super) const fn habits(mob: MobKind) -> Option<Habits> {
    let (speed, court, follow, brain) = match mob {
        MobKind::Cow | MobKind::Mooshroom => (0.2, 1.0, 1.25, false),
        MobKind::Pig => (0.25, 1.0, 1.1, false),
        MobKind::Sheep => (0.23, 1.0, 1.1, false),
        MobKind::Chicken => (0.25, 1.0, 1.1, false),
        MobKind::Rabbit => (0.3, 0.8, 0.0, false),
        MobKind::Wolf => (0.3, 1.0, 0.0, false),
        MobKind::Cat | MobKind::Ocelot => (0.3, 0.8, 0.0, false),
        MobKind::Fox => (0.3, 1.0, 1.25, false),
        MobKind::Bee => (0.6, 1.0, 1.25, false),
        MobKind::Strider => (0.175, 1.0, 1.0, false),
        MobKind::Turtle => (0.25, 1.0, 0.0, false),
        MobKind::Goat => (0.2, 1.0, 1.25, true),
        MobKind::Hoglin => (0.3, 0.6, 0.6, true),
        MobKind::Axolotl => (1.0, 0.2, 0.6, true),
        MobKind::Frog => (1.0, 1.0, 0.0, true),
        MobKind::Armadillo => (0.14, 1.0, 1.25, true),
        MobKind::Sniffer => (0.1, 1.0, 0.0, true),
        _ => return None,
    };
    Some(Habits { speed, court, follow, brain })
}

const SEEDS: [&str; 6] =
    ["wheat_seeds", "melon_seeds", "pumpkin_seeds", "beetroot_seeds", "torchflower_seeds", "pitcher_pod"];
const MEAT: [&str; 11] = [
    "beef", "chicken", "cooked_beef", "cooked_chicken", "cooked_mutton", "cooked_porkchop", "cooked_rabbit", "mutton",
    "porkchop", "rabbit", "rotten_flesh",
];
const WOLF_FISH: [&str; 7] =
    ["cod", "cooked_cod", "salmon", "cooked_salmon", "tropical_fish", "pufferfish", "rabbit_stew"];
const BEE_FLOWERS: [&str; 27] = [
    "dandelion", "open_eyeblossom", "poppy", "blue_orchid", "allium", "azure_bluet", "red_tulip", "orange_tulip",
    "white_tulip", "pink_tulip", "oxeye_daisy", "cornflower", "lily_of_the_valley", "wither_rose", "torchflower",
    "sunflower", "lilac", "peony", "rose_bush", "pitcher_plant", "flowering_azalea_leaves", "flowering_azalea",
    "mangrove_propagule", "cherry_leaves", "pink_petals", "chorus_flower", "spore_blossom",
];

/// The `<animal>_food` item tags. Horses, camels, llamas and tadpoles are in `feed_mount_or_tadpole`.
pub(super) fn is_food(mob: MobKind, item: &str, version: MinecraftVersion) -> bool {
    match mob {
        MobKind::Cow | MobKind::Mooshroom | MobKind::Sheep | MobKind::Goat => item == "wheat",
        MobKind::Pig => {
            item == "carrot" || (version >= MinecraftVersion::Java1_11 && matches!(item, "potato" | "beetroot"))
        }
        MobKind::Chicken => SEEDS.contains(&item),
        MobKind::Rabbit => matches!(item, "carrot" | "golden_carrot" | "dandelion"),
        MobKind::Wolf => {
            MEAT.contains(&item) || (version >= MinecraftVersion::Java1_21 && WOLF_FISH.contains(&item))
        }
        MobKind::Cat | MobKind::Ocelot => matches!(item, "cod" | "salmon"),
        MobKind::Fox => matches!(item, "sweet_berries" | "glow_berries"),
        MobKind::Bee => BEE_FLOWERS.contains(&item),
        MobKind::Strider => item == "warped_fungus",
        MobKind::Turtle => item == "seagrass",
        MobKind::Hoglin => item == "crimson_fungus",
        MobKind::Axolotl => item == "tropical_fish_bucket",
        MobKind::Frog => item == "slime_ball",
        MobKind::Armadillo => item == "spider_eye",
        MobKind::Sniffer => item == "torchflower_seeds",
        _ => false,
    }
}

/// Hunger points of what a tamed wolf or cat heals from.
fn nutrition(item: &str) -> f32 {
    match item {
        "cooked_beef" | "cooked_porkchop" => 8.0,
        "cooked_chicken" | "cooked_mutton" | "cooked_salmon" => 6.0,
        "cooked_rabbit" | "cooked_cod" => 5.0,
        "rotten_flesh" => 4.0,
        "beef" | "porkchop" | "rabbit" => 3.0,
        "chicken" | "mutton" | "cod" | "salmon" => 2.0,
        "rabbit_stew" => 10.0,
        _ => 1.0,
    }
}

/// `DyeColor.getMixedColor`: the dye two parents' colours craft into, if there is one. Mojang ids, `0` = white.
pub fn mixed_dye(a: u8, b: u8) -> Option<u8> {
    Some(match (a.min(b), a.max(b)) {
        (0, 11) => 3,   // white + blue = light blue
        (0, 13) => 5,   // white + green = lime
        (0, 14) => 6,   // white + red = pink
        (0, 15) => 7,   // white + black = gray
        (0, 7) => 8,    // white + gray = light gray
        (4, 14) => 1,   // yellow + red = orange
        (6, 10) => 2,   // pink + purple = magenta
        (11, 13) => 9,  // blue + green = cyan
        (11, 14) => 10, // blue + red = purple
        _ => return None,
    })
}

fn is_pet(mob: MobKind) -> bool {
    matches!(mob, MobKind::Wolf | MobKind::Cat)
}

/// Sits on command and follows its owner when tamed.
fn follows_owner(mob: MobKind) -> bool {
    is_pet(mob) || mob == MobKind::Parrot
}

fn is_tame(meta: &EntityMeta) -> bool {
    meta.tamed || meta.parrot_tamed
}

fn rolls(rng: &mut u64, one_in: u64) -> bool {
    splitmix64(rng) % one_in == 0
}

impl Simulator {
    /// Right-click an animal with food. `None` if it does not want the item.
    pub(super) fn feed_animal(&mut self, idx: usize, mob: MobKind, item: &str) -> Option<&'static str> {
        let version = self.rules.version;
        let id = self.entities[idx].id;
        let tamed = self.entity_meta.get(&id).is_some_and(|m| m.tamed);
        let pet = is_pet(mob);
        if !tamed && (pet || mob == MobKind::Ocelot) {
            let wants = if mob == MobKind::Wolf { item == "bone" } else { is_food(mob, item, version) };
            if !wants {
                return None;
            }
            // One in three tames a wolf or cat, or makes an ocelot trust you.
            if !rolls(&mut self.world_rng_state, 3) {
                return Some("fed");
            }
            self.entity_meta.entry(id).or_default().tamed = true;
            if let (MobKind::Wolf, EntityKind::Mob { health, max_health, .. }) = (mob, &mut self.entities[idx].kind) {
                *max_health = tame_wolf_health(version);
                *health = *max_health;
            }
            return Some("tamed");
        }
        // Breeding came after Beta 1.7.
        if version == MinecraftVersion::JavaBeta1_7 || !is_food(mob, item, version) {
            return None;
        }
        let EntityKind::Mob { health, max_health, baby, .. } = &mut self.entities[idx].kind else { return None };
        if pet && *health < *max_health {
            let double = mob == MobKind::Wolf && version >= MinecraftVersion::Java1_21;
            *health = (*health + nutrition(item) * if double { 2.0 } else { 1.0 }).min(*max_health);
            return Some("fed");
        }
        let baby = *baby;
        let meta = self.entity_meta.entry(id).or_default();
        if baby {
            // A tenth of the time that is left, in whole seconds.
            let left = BABY_GROW_GT.saturating_sub(meta.baby_grow_ticks);
            meta.baby_grow_ticks += left / 20 / 10 * 20;
            return Some("fed");
        }
        if meta.breed_cooldown > 0 || meta.in_love_ticks > 0 || meta.has_egg || meta.armadillo_rolled {
            return Some("noop");
        }
        meta.in_love_ticks = LOVE_GT;
        self.entity_meta_flags |= EM_HAS_LIVING;
        Some("in_love")
    }

    /// A tamed wolf, cat or parrot on dry ground that was told to sit, or whose owner is not in the world (`SitWhenOrderedToGoal`).
    pub(super) fn pet_sits(&self, ent: &Entity) -> bool {
        ent.on_ground
            && ent.mob_kind().is_some_and(follows_owner)
            && self.entity_meta.get(&ent.id).is_some_and(|m| is_tame(m) && (m.pet_sitting || m.owner_offline))
            && !get_block(&self.blocks, ent.block_pos()).is_water()
    }

    /// Tell a tamed wolf, cat or parrot to `sit` or `stand`, or let its owner leave (`owner_leaves`) or come back
    /// (`owner_returns`), which counts for all pets of the same owner. `Ok(Some(..))` says why it was ignored.
    pub fn pet_action(&mut self, entity_id: u32, action: &str) -> Result<Option<&'static str>, String> {
        let (_, mob) = self.mob_kind_of(entity_id)?;
        if !follows_owner(mob) {
            return Ok(Some("only wolves, cats and parrots are pets here"));
        }
        let Some(meta) = self.entity_meta.get_mut(&entity_id).filter(|m| is_tame(m)) else {
            return Ok(Some("tame it first"));
        };
        let away = match action {
            "sit" | "stand" if meta.owner_offline => return Ok(Some("only its owner can tell it that")),
            "sit" | "stand" => {
                meta.pet_sitting = action == "sit";
                meta.walk_target = None;
                return Ok(None);
            }
            "owner_leaves" => true,
            "owner_returns" => false,
            _ => return Err(format!("Unknown pet action '{}'", action)),
        };
        let owner = meta.owner.clone();
        let pets: Vec<u32> = self.entities.iter().filter(|e| e.alive && e.mob_kind().is_some_and(follows_owner)).map(|e| e.id).collect();
        for id in pets {
            if let Some(m) = self.entity_meta.get_mut(&id).filter(|m| is_tame(m) && m.owner == owner) {
                (m.owner_offline, m.walk_target) = (away, None);
            }
        }
        Ok(None)
    }

    /// `FollowOwnerGoal`: from 10 blocks away a pet walks to its owner until it is 2 blocks (cats: 5) away; parrots fly
    /// from 5 blocks away until they are 1 block away. From 12 blocks all teleport, and try again two ticks later if they
    /// find no room. The owner is the player of the environment. `walk_target` marks a pet on its way.
    fn follow_owner(&mut self, idx: usize, mob: MobKind) {
        const TELEPORT: f64 = 12.0;
        let Some(owner) = self.environment.player_pos else { return };
        let (id, pos, age) = (self.entities[idx].id, self.entities[idx].pos, self.entities[idx].age);
        let (start, stop) = match mob {
            MobKind::Cat => (10.0, 5.0),
            MobKind::Parrot => (5.0, 1.0),
            _ => (10.0, 2.0),
        };
        let held = self.entity_meta.get(&id).is_none_or(|m| m.leash_holder.is_some() || m.leash_knot.is_some() || m.vehicle.is_some());
        let walking = self.entity_meta.get(&id).is_some_and(|m| m.walk_target.is_some());
        let d2 = dist2(pos, owner);
        let near = if walking { d2 <= stop * stop } else { d2 < start * start };
        if held || near || self.pet_sits(&self.entities[idx]) {
            if walking {
                self.entity_meta.entry(id).or_default().walk_target = None;
            }
            return;
        }
        let home = Pos::new(owner[0].floor() as i32, owner[1].floor() as i32, owner[2].floor() as i32);
        self.entity_meta.entry(id).or_default().walk_target = Some(home);
        if d2 >= TELEPORT * TELEPORT && !(self.rules.version.pets_walk_from_afar() && self.pet_can_come_closer(idx, owner)) {
            if !walking || age % 2 == 0 {
                self.teleport_to_owner(idx, home, mob == MobKind::Parrot);
            }
            return;
        }
        if mob == MobKind::Parrot {
            self.fly_to_owner(idx, owner);
            return;
        }
        let speed = habits(mob).map_or(0.3, |h| h.speed);
        let (to, near) = Self::path_step(&self.entities[idx], owner, owner);
        self.stroll(idx, to, speed, near);
    }

    /// Is there room for the pet one step nearer to its owner, or is it a parrot? Stands in for the game's search for a path.
    fn pet_can_come_closer(&self, idx: usize, owner: [f64; 3]) -> bool {
        let ent = &self.entities[idx];
        if ent.mob_kind() == Some(MobKind::Parrot) {
            return true;
        }
        let feet = ent.block_pos();
        let height = |p: Pos| get_block(&self.blocks, p).collision_aabb_in(&self.blocks, p).map_or(0.0, |b| b.1[1]);
        let goal = [owner[0].floor() as i32, owner[2].floor() as i32];
        Dir::HORIZONTAL.iter().map(|&d| feet.offset(d)).any(|to| {
            let nearer = (to.x - goal[0]).abs() + (to.z - goal[1]).abs() < (feet.x - goal[0]).abs() + (feet.z - goal[1]).abs();
            let up = to.offset(Dir::Up);
            nearer && height(up) == 0.0 && (height(to) <= 1.0) && (1..=3).any(|n| height(to.add(0, 1 - n, 0)) > 0.0)
        })
    }

    /// Speeds up as in the 1.21.4 recordings: to 0.088 blocks per tick, a block above the ground, and down near the owner.
    fn fly_to_owner(&mut self, idx: usize, owner: [f64; 3]) {
        // 0.0877 up to 1.21.4, 0.0895 on 26.1.
        let top_speed = 0.0877 / 0.98 * self.walk_drag();
        let least = if self.rules.version.pets_walk_from_afar() { 0.007 } else { 0.029 };
        let ent = &mut self.entities[idx];
        let d = [owner[0] - ent.pos[0], owner[2] - ent.pos[2]];
        let flat = crate::detmath::hypot(d[0], d[1]);
        let speed = (crate::detmath::hypot(ent.vel[0], ent.vel[2]) + top_speed * 0.09).clamp(least, top_speed);
        if flat > 1e-6 {
            (ent.vel[0], ent.vel[2]) = (d[0] / flat * speed, d[1] / flat * speed);
        }
        let height = owner[1] + if flat > 2.0 { 1.0 } else { flat / 2.0 };
        ent.vel[1] = ((height - ent.pos[1]) * 0.1).clamp(-0.06, 0.06);
        ent.on_ground = false;
    }

    /// Ten random spots 2 to 3 blocks around the owner; the first with a floor and room for the pet is taken.
    /// Only a parrot lands on leaves.
    fn teleport_to_owner(&mut self, idx: usize, home: Pos, on_leaves: bool) {
        for _ in 0..10 {
            let mut roll = |spread: i32| (splitmix64(&mut self.world_rng_state) % (2 * spread + 1) as u64) as i32 - spread;
            let (dx, dz) = (roll(3), roll(3));
            if dx.abs() < 2 && dz.abs() < 2 {
                continue;
            }
            let feet = home.add(dx, roll(1), dz);
            let floor = get_block(&self.blocks, feet.offset(Dir::Down));
            if get_block(&self.blocks, feet).is_air() && (if floor.kind_name().ends_with("leaves") { on_leaves } else { floor.has_sturdy_top() }) {
                let ent = &mut self.entities[idx];
                ent.pos = [feet.x as f64 + 0.5, feet.y as f64, feet.z as f64 + 0.5];
                ent.vel = [0.0; 3];
                self.entity_meta.entry(self.entities[idx].id).or_default().walk_target = None;
                return;
            }
        }
    }

    /// Who may breed with whom, apart from both being in love.
    pub(super) fn may_pair(a: MobKind, b: MobKind) -> bool {
        a == b
            || matches!((a, b), (MobKind::Horse, MobKind::Donkey) | (MobKind::Donkey, MobKind::Horse))
            || (a == MobKind::Llama && b == MobKind::TraderLlama)
    }

    /// The baby of two animals other than mounts, or the egg or spawn that takes its place.
    pub(super) fn animal_birth(&mut self, mob: MobKind, a: u32, b: u32, pos: [f64; 3]) {
        match mob {
            MobKind::Turtle => {
                let meta = self.entity_meta.entry(a).or_default();
                meta.has_egg = true;
                let at = Pos::new(pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32);
                meta.home_pos.get_or_insert(at);
                return;
            }
            MobKind::Frog => {
                self.entity_meta.entry(a).or_default().frog_pregnant = true;
                return;
            }
            MobKind::Sniffer => {
                self.spawn_simple(pos, [0.0, 0.2, 0.0], EntityKind::Item { name: "sniffer_egg".into(), count: 1 });
                return;
            }
            _ => {}
        }
        let rng = &mut self.world_rng_state;
        let of = |id: u32| self.entity_meta.get(&id);
        let (ma, mb) = (of(a), of(b));
        let mut meta = EntityMeta::default();
        let mut hp = mob.max_health();
        match mob {
            MobKind::Sheep => {
                let (x, y) = (ma.map_or(0, |m| m.sheep_color), mb.map_or(0, |m| m.sheep_color));
                meta.sheep_color = mixed_dye(x, y).unwrap_or(if rolls(rng, 2) { x } else { y });
            }
            MobKind::Mooshroom => {
                let (x, y) = (ma.is_some_and(|m| m.mooshroom_brown), mb.is_some_and(|m| m.mooshroom_brown));
                meta.mooshroom_brown = if x == y && rolls(rng, 1024) { !x } else if rolls(rng, 2) { x } else { y };
            }
            MobKind::Rabbit => {
                let (x, y) = (ma.map_or(0, |m| m.rabbit_variant), mb.map_or(0, |m| m.rabbit_variant));
                // One in twenty has the coat wild rabbits have here.
                meta.rabbit_variant = if rolls(rng, 20) {
                    wild_rabbit_coat(&self.environment, rng)
                } else if rolls(rng, 2) {
                    y
                } else {
                    x
                };
            }
            MobKind::Axolotl => {
                let (x, y) = (ma.map_or(0, |m| m.axolotl_variant), mb.map_or(0, |m| m.axolotl_variant));
                meta.axolotl_variant = if rolls(rng, 1200) { 4 } else if rolls(rng, 2) { x } else { y };
            }
            MobKind::Goat => {
                let parent = if rolls(rng, 2) { ma } else { mb };
                meta.goat_screaming = parent.is_some_and(|m| m.goat_screaming) || rolls(rng, 50);
            }
            MobKind::Wolf | MobKind::Cat => {
                meta.tamed = ma.is_some_and(|m| m.tamed);
                meta.owner = ma.and_then(|m| m.owner.clone());
                meta.owner_offline = ma.is_some_and(|m| m.owner_offline);
                if mob == MobKind::Wolf && meta.tamed {
                    hp = tame_wolf_health(self.rules.version);
                }
            }
            _ => {}
        }
        // Recorded on 1.8.9, 1.12.2 and 1.16.5: a pup was born with the health of a wild one, and rabbits had more.
        let version = self.rules.version;
        if mob == MobKind::Rabbit && version <= MinecraftVersion::Java1_8 {
            hp = 10.0;
        }
        let id = self.spawn_baby(mob, pos, hp, meta);
        if mob == MobKind::Wolf && version.pets_walk_from_afar() {
            if let Some(EntityKind::Mob { health, .. }) = self.entities.iter_mut().find(|e| e.id == id).map(|e| &mut e.kind) {
                *health = mob.max_health();
            }
        }
    }

    pub(super) fn spawn_baby(&mut self, mob: MobKind, pos: [f64; 3], hp: f32, meta: EntityMeta) -> u32 {
        let kind = EntityKind::Mob {
            mob_type: mob,
            health: hp,
            max_health: hp,
            sheared: false,
            baby: true,
            ai_timer: 10,
            fall_distance: 0.0,
            hurt_cooldown: 0,
            on_fire: 0,
        };
        let id = self.spawn_simple(pos, [0.0; 3], kind);
        self.entity_meta.insert(id, meta);
        id
    }

    /// One tick of growing up. Turtles do theirs in `physics.rs`, where the scute drops.
    pub(super) fn grow_up(&mut self, idx: usize) {
        let id = self.entities[idx].id;
        let EntityKind::Mob { baby, mob_type, .. } = &mut self.entities[idx].kind else { return };
        if !*baby || *mob_type == MobKind::Turtle {
            return;
        }
        let meta = self.entity_meta.entry(id).or_default();
        meta.baby_grow_ticks += 1;
        if meta.baby_grow_ticks >= BABY_GROW_GT {
            meta.baby_grow_ticks = 0;
            meta.mate = None;
            *baby = false;
        }
    }

    pub(super) fn tick_animal(&mut self, idx: usize, mob: MobKind, changed: &mut Vec<Pos>, vibs: &mut Vec<(Pos, u8)>) {
        self.grow_up(idx);
        self.tick_breeding(idx, mob);
        let id = self.entities[idx].id;
        match self.entity_meta.get(&id) {
            Some(m) if m.no_ai => {}
            Some(m) if m.has_egg => self.tick_turtle_nest(idx, changed, vibs),
            Some(m) if m.frog_pregnant => self.tick_frog_spawn(idx, changed, vibs),
            Some(m) if is_tame(m) && m.mate.is_none() && follows_owner(mob) => self.follow_owner(idx, mob),
            _ => {}
        }
    }

    fn cell_of(&self, idx: usize) -> Pos {
        // A mob standing on a block can sit a rounding error below its surface.
        let [x, y, z] = self.entities[idx].pos;
        Pos::new(x.floor() as i32, (y + 1e-4).floor() as i32, z.floor() as i32)
    }

    /// Nearest cell within `range` blocks, one level up or down, that `ok` accepts.
    fn nearest_cell(&self, from: Pos, range: i32, ok: impl Fn(&Self, Pos) -> bool) -> Option<Pos> {
        let mut best: Option<(i32, Pos)> = None;
        for dy in [0, 1, -1] {
            for dz in -range..=range {
                for dx in -range..=range {
                    let d = dx * dx + dz * dz + 4 * dy * dy;
                    let p = from.add(dx, dy, dz);
                    if best.is_none_or(|(b, _)| d < b) && ok(self, p) {
                        best = Some((d, p));
                    }
                }
            }
        }
        best.map(|(_, p)| p)
    }

    /// A turtle with an egg goes back to its beach, digs for 200 ticks and leaves 1 to 4 eggs on the sand.
    fn tick_turtle_nest(&mut self, idx: usize, changed: &mut Vec<Pos>, vibs: &mut Vec<(Pos, u8)>) {
        const HOME_RANGE: f64 = 9.0;
        let id = self.entities[idx].id;
        let (pos, cell) = (self.entities[idx].pos, self.cell_of(idx));
        let meta = self.entity_meta.entry(id).or_default();
        let home = *meta.home_pos.get_or_insert(cell);
        let mut nest = meta.walk_target;
        if dist2(pos, home.center()) >= HOME_RANGE * HOME_RANGE {
            self.stroll(idx, home.center(), 0.25, 0.5);
            return;
        }
        let free_sand = |s: &Self, p: Pos| {
            get_block(&s.blocks, p).is_air() && is_turtle_sand(get_block(&s.blocks, p.offset(Dir::Down)))
        };
        if nest.is_none_or(|p| !free_sand(self, p)) {
            if (self.entities[idx].age + id as u64) % 20 != 1 {
                return;
            }
            nest = self.nearest_cell(cell, 16, free_sand);
            let meta = self.entity_meta.entry(id).or_default();
            (meta.walk_target, meta.lay_egg_ticks) = (nest, 0);
        }
        let Some(nest) = nest else { return };
        let spot = nest.center();
        let spot = [spot[0], nest.y as f64, spot[2]];
        let wet = get_block(&self.blocks, cell).is_water();
        if wet || dist2(pos, spot) >= 1.0 {
            self.stroll(idx, spot, 0.25, 0.1);
            return;
        }
        let meta = self.entity_meta.entry(id).or_default();
        meta.lay_egg_ticks += 1;
        if meta.lay_egg_ticks <= 200 {
            return;
        }
        (meta.has_egg, meta.lay_egg_ticks, meta.walk_target) = (false, 0, None);
        let eggs = 1 + splitmix64(&mut self.world_rng_state) % 4;
        let props = [("eggs".to_string(), eggs.to_string()), ("hatch".to_string(), "0".to_string())];
        self.place_block(nest, Block::custom("turtle_egg", props.into_iter().collect()), changed, vibs);
    }

    /// A pregnant frog walks to land beside water and lays frogspawn on the surface next to it.
    fn tick_frog_spawn(&mut self, idx: usize, changed: &mut Vec<Pos>, vibs: &mut Vec<(Pos, u8)>) {
        let id = self.entities[idx].id;
        let cell = self.cell_of(idx);
        // Water level with the floor, open above.
        let shore = |s: &Self, p: Pos| {
            [Dir::North, Dir::East, Dir::South, Dir::West].into_iter().map(|d| p.offset(d)).find(|&over| {
                get_block(&s.blocks, over).is_air()
                    && matches!(
                        get_block(&s.blocks, over.offset(Dir::Down)),
                        Block::Fluid { kind: FluidKind::Water, level: 0 }
                    )
            })
        };
        if self.entities[idx].on_ground {
            if let Some(over) = shore(self, cell) {
                let meta = self.entity_meta.entry(id).or_default();
                (meta.frog_pregnant, meta.walk_target) = (false, None);
                self.place_block(over, Block::custom("frogspawn", BTreeMap::new()), changed, vibs);
                self.schedule_hatch(over);
                return;
            }
        }
        if (self.entities[idx].age + id as u64) % 20 == 1 {
            let land = self.nearest_cell(cell, 8, |s, p| {
                get_block(&s.blocks, p).is_air()
                    && get_block(&s.blocks, p.offset(Dir::Down)).is_collidable()
                    && shore(s, p).is_some()
            });
            self.entity_meta.entry(id).or_default().walk_target = land;
        }
        if let Some(land) = self.entity_meta.get(&id).and_then(|m| m.walk_target) {
            self.stroll(idx, land.center(), 1.0, 0.1);
        }
    }

    fn place_block(&mut self, pos: Pos, blk: Block, changed: &mut Vec<Pos>, vibs: &mut Vec<(Pos, u8)>) {
        self.note_block_inserted(&blk);
        self.set_block_sync(pos, blk);
        changed.push(pos);
        vibs.push((pos, VIB_BLOCK_PLACE));
    }

    /// `onPlace` of frogspawn and sniffer eggs: ticks until it hatches, or cracks a third of the way.
    pub(super) fn hatch_delay(&mut self, pos: Pos) -> Option<u64> {
        let Some(Block::Custom { id, .. }) = self.blocks.get(&pos) else { return None };
        match id.as_str() {
            "frogspawn" => Some(3600 + splitmix64(&mut self.world_rng_state) % 8400),
            "sniffer_egg" => {
                let below = get_block(&self.blocks, pos.offset(Dir::Down)).kind_name();
                let third = if below == "moss_block" { 4000 } else { 8000 };
                Some(third + splitmix64(&mut self.world_rng_state) % 300)
            }
            _ => None,
        }
    }

    pub(super) fn schedule_hatch(&mut self, pos: Pos) {
        if let Some(delay) = self.hatch_delay(pos) {
            self.schedule_tick(pos, TickKind::EggHatch, delay, 0);
        }
    }

    /// The scheduled tick of frogspawn (2 to 5 tadpoles) and sniffer eggs (two cracks, then a snifflet).
    pub(super) fn hatch(&mut self, pos: Pos) {
        let Some(Block::Custom { id, props, .. }) = self.blocks.get(&pos) else { return };
        let (frog, stage) = match id.as_str() {
            "frogspawn" => (true, 2),
            "sniffer_egg" => (false, props.get("hatch").and_then(|s| s.parse().ok()).unwrap_or(0u8)),
            _ => return,
        };
        if stage < 2 {
            let mut props = props.clone();
            props.insert("hatch".into(), (stage + 1).to_string());
            self.set_block_sync(pos, Block::custom("sniffer_egg", props));
            self.schedule_hatch(pos);
        } else {
            self.remove_block_sync(pos);
            let c = pos.center();
            if frog {
                let unit = |rng: &mut u64| (splitmix64(rng) >> 11) as f64 / (1u64 << 53) as f64;
                for _ in 0..2 + splitmix64(&mut self.world_rng_state) % 4 {
                    let x = unit(&mut self.world_rng_state).clamp(0.2, 0.8);
                    let z = unit(&mut self.world_rng_state).clamp(0.2, 0.8);
                    let at = [pos.x as f64 + x, pos.y as f64 - 0.5, pos.z as f64 + z];
                    let id = self.next_entity_id;
                    self.next_entity_id += 1;
                    self.entities.push(Entity::new_mob(id, at, [0.0; 3], MobKind::Tadpole));
                }
                self.entity_presence_mask = compute_entity_presence_mask(&self.entities);
            } else {
                self.spawn_baby(MobKind::Sniffer, c, MobKind::Sniffer.max_health(), EntityMeta::default());
            }
        }
        self.light_cache_dirty = true;
        self.propagate_instant(&[pos], true);
        self.emit_vibration(pos, VIB_BLOCK_CHANGE);
    }

    // ---- Bats --------------------------------------------------------------------------------------------------

    /// `Bat.customServerAiStep` and the drag of `Bat.tick`. Runs after the move, so it sets up the next one.
    pub(super) fn tick_bat(&mut self, idx: usize) {
        const WAKE_RANGE: f64 = 4.0;
        let ent = &self.entities[idx];
        let (id, pos) = (ent.id, ent.pos);
        let hurt = matches!(ent.kind, EntityKind::Mob { hurt_cooldown, .. } if hurt_cooldown > 0);
        let cell = ent.block_pos();
        let roost = get_block(&self.blocks, cell.offset(Dir::Up)).is_conductor_in(self.rules);
        let drag = self.walk_drag();
        let (flying, target) = self.entity_meta.get(&id).map_or((false, None), |m| (m.bat_flying, m.walk_target));
        if !flying {
            let near = self.environment.player_pos.is_some_and(|p| dist2(p, pos) < WAKE_RANGE * WAKE_RANGE);
            if roost && !near && !hurt {
                let ent = &mut self.entities[idx];
                ent.vel = [0.0; 3];
                ent.pos[1] = pos[1].floor() + 1.0 - MobKind::Bat.height();
                ent.on_ground = false;
                return;
            }
            self.entity_meta.entry(id).or_default().bat_flying = true;
            return;
        }
        let min_y = self.rules.min_world_y;
        let rng = &mut self.world_rng_state;
        let mut roll = |n: u64| (splitmix64(rng) % n) as i32;
        let target = target.filter(|&t| get_block(&self.blocks, t).is_air() && t.y > min_y);
        let target = match target {
            Some(t) if roll(30) != 0 && dist2(t.center(), pos) >= 4.0 => t,
            _ => cell.add(roll(7) - roll(7), roll(6) - 2, roll(7) - roll(7)),
        };
        let lands = roost && roll(100) == 0;
        let want = [target.x as f64 + 0.5, target.y as f64 + 0.1, target.z as f64 + 0.5];
        let ent = &mut self.entities[idx];
        // Gravity after the move, and the bat's own brake on vertical speed.
        ent.vel[1] = (ent.vel[1] - 0.0784) * 0.6;
        for (axis, top) in [0.5_f64, 0.7, 0.5].into_iter().enumerate() {
            let d: f64 = want[axis] - pos[axis];
            let pull = if d == 0.0 { 0.0 } else { top.copysign(d) };
            ent.vel[axis] += (pull - ent.vel[axis]) * 0.1;
        }
        // It also flaps forward, the way it is moving.
        let flat = crate::detmath::hypot(ent.vel[0], ent.vel[2]);
        if flat > 1e-6 {
            let push = 0.02 * 0.5 * drag / flat;
            ent.vel[0] *= 1.0 + push;
            ent.vel[2] *= 1.0 + push;
        }
        let meta = self.entity_meta.entry(id).or_default();
        meta.walk_target = Some(target);
        if lands {
            meta.bat_flying = false;
        }
    }
}

/// Java raised a tamed wolf's health from 20 to 40 in 1.20.5.
fn tame_wolf_health(version: MinecraftVersion) -> f32 {
    if version >= MinecraftVersion::Java1_21 {
        40.0
    } else {
        20.0
    }
}

fn is_turtle_sand(b: &Block) -> bool {
    matches!(b.kind_name().as_str(), "sand" | "red_sand" | "suspicious_sand")
}

/// `Rabbit.getRandomRabbitVariant` for the biomes the engine knows.
fn wild_rabbit_coat(env: &WorldEnvironment, rng: &mut u64) -> u8 {
    let roll = splitmix64(rng) % 100;
    match env.biome {
        Biome::Desert => 4,
        Biome::SnowyPlains if roll < 80 => 1,
        Biome::SnowyPlains => 3,
        _ if roll < 50 => 0,
        _ if roll < 90 => 5,
        _ => 2,
    }
}
