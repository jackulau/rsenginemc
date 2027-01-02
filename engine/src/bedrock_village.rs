//! Villages of Bedrock Edition: a box around the beds, bells and workstations that villagers have claimed.
//! Iron golems appear around the middle of that box, so whatever stretches it moves the golems.
//!
//! Not compared with the real game. The box, its middle, the zone around it and the golem volume follow measurements
//! of saved worlds (github.com/reedacartwright/village_bounding_boxes); the rest follows minecraft.wiki and the villager
//! file of Mojang's bedrock-samples. Three things are assumptions: a villager with no village joins the one that a block
//! it finds belongs to, every ten villagers allow one golem however it was made, and villagers do not walk here: they
//! work or sleep if a path exists.

use super::*;
use crate::world_logic::is_spawnable_surface;

/// Half the size of a village that nothing has stretched.
const HALF: [i32; 3] = [32, 12, 32];
/// A bed this far outside the box still joins the village instead of founding one.
const ZONE: i32 = 64;
/// Villagers further out than this may change to another village, and golems no longer count.
const LEAVE: i32 = 10;
/// Beyond this a villager forgets its village.
const FORGET: i32 = 32;
/// How far a villager notices beds, bells and workstations: sideways and up or down. Walls do not matter.
const LOOK: [i32; 3] = [16, 4, 16];
/// The golem volume reaches this far from the middle.
const SPAWN: [i32; 3] = [8, 6, 8];
/// A player this close to the box keeps the village going: 8 blocks for each chunk of a simulation distance of 4.
const ACTIVE: f64 = 32.0;
const GOLEM_CHANCE: u64 = 700;
const GOLEM_TRIES: u32 = 10;
const GOLEM_BEDS: usize = 20;
const VILLAGERS_PER_GOLEM: usize = 10;
const WORKED_WITHIN: u64 = 24_000;
/// A villager gives up a block after this many failed walks.
const MAX_FAILS: u8 = 3;
/// How many golem arrivals a village remembers.
const LOG: usize = 64;
const WALK_EVERY: u64 = 200;
const WALK_CELLS: usize = 1500;

const BED: usize = 0;
const BELL: usize = 1;
const JOB: usize = 2;
const KINDS: [&str; 3] = ["bed", "bell", "workstation"];

#[derive(Debug, Clone, PartialEq)]
pub struct Village {
    pub id: u32,
    pub min: [i32; 3],
    pub max: [i32; 3],
    /// Found by a villager but claimed by none: beds, bells, workstations.
    pub free: [Vec<Pos>; 3],
    pub golems_made: u32,
    /// Where the latest of them appeared.
    pub golem_log: Vec<Pos>,
}

impl Village {
    fn new(id: u32, bed: Pos) -> Self {
        let (min, max) = box_around(bed);
        Self { id, min, max, free: Default::default(), golems_made: 0, golem_log: Vec::new() }
    }

    /// Blocks outside the box, along the axis where it is furthest out. The edge belongs to the box on every side.
    fn outside(&self, p: [f64; 3]) -> f64 {
        (0..3).map(|a| (self.min[a] as f64 - p[a]).max(p[a] - self.max[a] as f64)).fold(0.0, f64::max)
    }

    /// The block around which golems appear.
    pub fn center(&self) -> Pos {
        let mid = |a: usize| (self.min[a] + self.max[a]).div_euclid(2);
        Pos::new(mid(0), mid(1), mid(2))
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Dweller {
    pub village: Option<u32>,
    /// Bed, bell, workstation.
    pub claimed: [Option<Pos>; 3],
    pub worked_at: Option<u64>,
    fails: [u8; 3],
    look_at: u64,
    walk_at: [u64; 3],
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Villages {
    pub villages: Vec<Village>,
    pub dwellers: BTreeMap<u32, Dweller>,
    /// Decides whose claims come first. The game keeps them in no defined order.
    order: u64,
    next_id: u32,
    blocks: [Vec<Pos>; 3],
    blocks_at: u64,
}

/// What a village looks like from outside, and why no golem comes.
#[derive(Debug, Clone)]
pub struct VillageReport {
    pub id: u32,
    pub min: [i32; 3],
    pub max: [i32; 3],
    pub center: Pos,
    pub villagers: usize,
    pub with_bed: usize,
    pub worked: usize,
    pub golems: usize,
    pub claimed: [Vec<Pos>; 3],
    pub free: [Vec<Pos>; 3],
    pub blocked_by: Vec<&'static str>,
    pub golems_made: u32,
    pub golem_log: Vec<Pos>,
}

fn box_around(p: Pos) -> ([i32; 3], [i32; 3]) {
    let at = [p.x, p.y, p.z];
    (std::array::from_fn(|a| at[a] - HALF[a]), std::array::from_fn(|a| at[a] + HALF[a]))
}

fn corner(p: Pos) -> [f64; 3] {
    [p.x as f64, p.y as f64, p.z as f64]
}

fn kind_of(block: &Block) -> Option<usize> {
    match block {
        Block::Custom { id, props, .. } if id.ends_with("_bed") && props.get("part").map(String::as_str) != Some("foot") => Some(BED),
        Block::Custom { id, .. } if id == "bell" => Some(BELL),
        block => workstation_profession(block).map(|_| JOB),
    }
}

/// Work on Bedrock: from sunrise to 8000 and again from 10000 to 11000.
fn working_hours(time: u32) -> bool {
    matches!(time % 24_000, 0..=7_999 | 10_000..=10_999)
}

fn sleeping_hours(time: u32) -> bool {
    matches!(time % 24_000, 12_000..=22_999)
}

impl Villages {
    fn village(&self, id: Option<u32>) -> Option<usize> {
        self.villages.iter().position(|v| Some(v.id) == id)
    }

    /// The village that a bed, bell or workstation at `p` would join.
    fn zone_of(&self, p: Pos) -> Option<usize> {
        let far = |v: &Village| v.outside(corner(p));
        (0..self.villages.len())
            .filter(|&i| far(&self.villages[i]) <= ZONE as f64)
            .min_by(|&a, &b| far(&self.villages[a]).total_cmp(&far(&self.villages[b])))
    }

    fn found(&mut self, bed: Pos) -> usize {
        self.next_id += 1;
        self.villages.push(Village::new(self.next_id, bed));
        self.villages.len() - 1
    }

    /// The box starts around the first claimed block and then grows just enough to hold all others.
    fn reshape(&mut self, id: u32) {
        let order = self.order;
        let mut owners: Vec<(u64, [Option<Pos>; 3])> =
            self.dwellers.iter().filter(|(_, d)| d.village == Some(id)).map(|(&e, d)| (splitmix64(&mut (order ^ e as u64)), d.claimed)).collect();
        owners.sort_unstable_by_key(|o| o.0);
        let mut all = owners.iter().flat_map(|o| o.1).flatten();
        let Some(first) = all.next() else { return };
        let (mut min, mut max) = box_around(first);
        for p in all {
            for (a, v) in [p.x, p.y, p.z].into_iter().enumerate() {
                min[a] = min[a].min(v);
                max[a] = max[a].max(v);
            }
        }
        if let Some(i) = self.village(Some(id)) {
            (self.villages[i].min, self.villages[i].max) = (min, max);
        }
    }

    fn release(&mut self, who: u32, slot: usize, keep: bool) {
        let Some(d) = self.dwellers.get_mut(&who) else { return };
        let (Some(p), Some(id)) = (d.claimed[slot].take(), d.village) else { return };
        d.fails[slot] = 0;
        if let (true, Some(i)) = (keep && slot != BELL, self.village(Some(id))) {
            self.villages[i].free[slot].push(p);
        }
        self.reshape(id);
    }

    fn leave(&mut self, who: u32) {
        for slot in 0..3 {
            self.release(who, slot, true);
        }
        if let Some(d) = self.dwellers.get_mut(&who) {
            d.village = None;
        }
    }
}

impl Simulator {
    /// One tick of every Bedrock village. Does nothing in a world without villagers.
    pub(super) fn tick_bedrock_villages(&mut self) {
        let mut vs = std::mem::take(&mut self.bedrock_villages);
        if vs.order == 0 {
            vs.order = splitmix64(&mut { self.world_rng_state }) | 1;
        }
        let gt = self.gt;
        let mut alive: Vec<(u32, [f64; 3], bool)> = self
            .entities
            .iter()
            .filter(|e| e.alive)
            .filter_map(|e| match e.kind {
                EntityKind::Mob { mob_type: MobKind::Villager, baby, .. } => Some((e.id, e.pos, baby)),
                _ => None,
            })
            .collect();
        alive.sort_unstable_by_key(|v| v.0);
        let gone: Vec<u32> = vs.dwellers.keys().copied().filter(|id| alive.binary_search_by_key(id, |v| v.0).is_err()).collect();
        for id in gone {
            vs.leave(id);
            vs.dwellers.remove(&id);
        }
        for &(id, ..) in &alive {
            vs.dwellers.entry(id).or_insert_with(|| Dweller {
                look_at: gt + splitmix64(&mut self.world_rng_state) % 100,
                claimed: self.entity_meta.get(&id).map_or([None; 3], |m| [m.home_pos, None, m.workstation_pos]),
                ..Dweller::default()
            });
        }
        for &(id, pos, baby) in &alive {
            // A villager looks around every 60 to 100 ticks.
            let d = vs.dwellers.get_mut(&id).unwrap();
            if gt < d.look_at {
                continue;
            }
            d.look_at = gt + 60 + splitmix64(&mut self.world_rng_state) % 41;
            self.villager_looks_around(&mut vs, id, pos, baby);
        }
        let lived_in: Vec<bool> = vs.villages.iter().map(|v| vs.dwellers.values().any(|d| d.village == Some(v.id) && d.claimed[BED].is_some())).collect();
        if lived_in.contains(&false) {
            let dead: Vec<u32> = vs.villages.iter().zip(&lived_in).filter(|(_, &l)| !l).map(|(v, _)| v.id).collect();
            for d in vs.dwellers.values_mut().filter(|d| d.village.is_some_and(|v| dead.contains(&v))) {
                (d.village, d.claimed) = (None, [None; 3]);
            }
            vs.villages.retain(|v| !dead.contains(&v.id));
        }
        for i in 0..vs.villages.len() {
            if splitmix64(&mut self.world_rng_state) % GOLEM_CHANCE == 0 {
                let village = vs.villages[i].clone();
                let active = self.environment.player_pos.is_none_or(|p| village.outside([p[0], p[1] + 1.62, p[2]]) <= ACTIVE);
                if active && self.village_report(&vs, &village).blocked_by.is_empty() {
                    if let Some(p) = self.spawn_village_golem(village.center()) {
                        let v = &mut vs.villages[i];
                        v.golems_made += 1;
                        if v.golem_log.len() == LOG {
                            v.golem_log.remove(0);
                        }
                        v.golem_log.push(p);
                    }
                }
            }
        }
        self.bedrock_villages = vs;
    }

    fn villager_looks_around(&mut self, vs: &mut Villages, id: u32, pos: [f64; 3], baby: bool) {
        let gt = self.gt;
        if vs.blocks_at == 0 || gt >= vs.blocks_at + 20 {
            vs.blocks = Default::default();
            for (&p, block) in &self.blocks {
                if let Some(kind) = kind_of(block) {
                    vs.blocks[kind].push(p);
                }
            }
            vs.blocks_at = gt.max(1);
            for v in &mut vs.villages {
                for (free, here) in v.free.iter_mut().zip(&vs.blocks) {
                    free.retain(|p| here.binary_search(p).is_ok());
                }
            }
        }
        let feet = Pos::new(pos[0].floor() as i32, (pos[1] + 1e-4).floor() as i32, pos[2].floor() as i32);

        // Blocks that are gone, or that it could not walk to three times.
        for slot in 0..3 {
            if let Some(p) = vs.dwellers[&id].claimed[slot] {
                if kind_of(get_block(&self.blocks, p)) != Some(slot) {
                    vs.release(id, slot, false);
                }
            }
        }

        // Its village: too far away, or a nearer one.
        if let Some(i) = vs.village(vs.dwellers[&id].village) {
            let out = vs.villages[i].outside(pos);
            let inside_other = vs.villages.iter().any(|v| v.outside(pos) == 0.0);
            if out > FORGET as f64 || (out > LEAVE as f64 && inside_other) {
                vs.leave(id);
            }
        }
        if vs.village(vs.dwellers[&id].village).is_none() {
            let [bed, _, job] = vs.dwellers[&id].claimed;
            let home = bed
                .map(|p| vs.zone_of(p).unwrap_or_else(|| vs.found(p)))
                .or_else(|| vs.villages.iter().position(|v| v.outside(pos) == 0.0))
                .or_else(|| job.and_then(|p| vs.zone_of(p)))
                .map(|i| vs.villages[i].id);
            vs.dwellers.get_mut(&id).unwrap().village = home;
            if let (Some(home), true) = (home, bed.or(job).is_some()) {
                vs.reshape(home);
            }
        }

        // What it sees goes on the list of the village around it. A bed out of reach of every village founds one.
        for slot in 0..3 {
            let near = |p: &&Pos| (p.x - feet.x).abs() <= LOOK[0] && (p.y - feet.y).abs() <= LOOK[1] && (p.z - feet.z).abs() <= LOOK[2];
            let seen: Vec<Pos> = vs.blocks[slot].iter().filter(near).copied().collect();
            for p in seen {
                let on_a_list = vs.villages.iter().find(|v| v.free[slot].contains(&p)).map(|v| v.id);
                let held = vs.dwellers.values().find(|d| d.claimed[slot] == Some(p)).map(|d| d.village);
                let home = held.unwrap_or(on_a_list).or_else(|| {
                    let i = vs.zone_of(p).or_else(|| (slot == BED && held.is_none()).then(|| vs.found(p)))?;
                    if held.is_none() {
                        vs.villages[i].free[slot].push(p);
                    }
                    Some(vs.villages[i].id)
                });
                let d = vs.dwellers.get_mut(&id).unwrap();
                d.village = d.village.or(home);
            }
        }

        // It takes the first free block on the list, wherever that is.
        let Some(home) = vs.village(vs.dwellers[&id].village) else {
            self.note_workstation(vs, id);
            return;
        };
        let (job, trades) = self.entity_meta.get(&id).map_or((None, 0), |m| (m.villager_profession.clone(), m.total_trades));
        let works = !baby && job.as_deref() != Some("nitwit");
        for slot in 0..3 {
            if vs.dwellers[&id].claimed[slot].is_some() || (slot == JOB && !works) {
                continue;
            }
            let free = &vs.villages[home].free[slot];
            let same = |p: &Pos| workstation_profession(get_block(&self.blocks, *p)) == job.as_deref();
            let pick = match slot {
                JOB if job.is_some() => free.iter().position(same).or(if trades == 0 && !free.is_empty() { Some(0) } else { None }),
                _ if free.is_empty() => None,
                _ => Some(0),
            };
            let Some(n) = pick else { continue };
            // Any number of villagers meet at one bell.
            let p = if slot == BELL { free[n] } else { vs.villages[home].free[slot].remove(n) };
            vs.dwellers.get_mut(&id).unwrap().claimed[slot] = Some(p);
            let village = vs.villages[home].id;
            vs.reshape(village);
        }

        // Work by day and sleep by night, as long as there is a way.
        let time = self.environment.time_of_day;
        for (slot, now) in [(JOB, works && working_hours(time)), (BED, sleeping_hours(time))] {
            let d = &vs.dwellers[&id];
            let (Some(p), true) = (d.claimed[slot], now && gt >= d.walk_at[slot]) else { continue };
            let way = self.villager_reaches(feet, p);
            let d = vs.dwellers.get_mut(&id).unwrap();
            d.walk_at[slot] = gt + WALK_EVERY;
            match way {
                Some(true) => {
                    d.fails[slot] = 0;
                    if slot == JOB {
                        d.worked_at = Some(gt);
                    }
                }
                Some(false) => {
                    d.fails[slot] += 1;
                    if d.fails[slot] >= MAX_FAILS {
                        vs.release(id, slot, true);
                    }
                }
                None => {} // it cannot take a step, so it never tries and never gives up
            }
        }
        self.note_workstation(vs, id);
    }

    /// Trading and restocking look at the workstation and profession in the entity data, and saved worlds keep both blocks.
    fn note_workstation(&mut self, vs: &Villages, id: u32) {
        let job = vs.dwellers[&id].claimed[JOB];
        let profession = job.and_then(|p| workstation_profession(get_block(&self.blocks, p)));
        let bed = vs.dwellers[&id].claimed[BED];
        if (bed, job) == (None, None) && !self.entity_meta.contains_key(&id) {
            return;
        }
        let m = self.entity_meta.entry(id).or_default();
        m.home_pos = bed;
        if job.is_none() && m.workstation_pos.is_none() {
            return;
        }
        m.workstation_pos = job;
        if m.total_trades == 0 && m.villager_profession.as_deref() != Some("nitwit") {
            m.villager_profession = profession.map(String::from);
        }
    }

    /// Can a villager get next to `target`? `None` if it cannot take a single step and does not stand there already.
    fn villager_reaches(&self, feet: Pos, target: Pos) -> Option<bool> {
        let height = |p: Pos| get_block(&self.blocks, p).collision_aabb_in(&self.blocks, p).map_or(0.0, |b| b.1[1]);
        let door = |p: Pos| matches!(get_block(&self.blocks, p), Block::Custom { id, .. } if id.ends_with("_door") && id != "iron_door");
        let clear = |p: Pos| door(p) || height(p) <= 0.6;
        let head = |p: Pos| door(p) || height(p) == 0.0;
        let wet = |p: Pos| matches!(get_block(&self.blocks, p), Block::Fluid { .. }) || self.waterlogged.contains(&p);
        let stand = |p: Pos| {
            let floor = height(p.offset(Dir::Down));
            clear(p) && head(p.offset(Dir::Up)) && !wet(p) && (height(p) > 0.0 || (0.9..=1.0).contains(&floor))
        };
        let there = |p: Pos| (p.x - target.x).abs() <= 1 && (p.z - target.z).abs() <= 1 && (p.y == target.y || p.y + 1 == target.y);
        if there(feet) {
            return Some(true);
        }
        if wet(feet) {
            return None;
        }
        let (mut seen, mut queue) = (BTreeSet::from([feet]), VecDeque::from([feet]));
        while let Some(at) = queue.pop_front() {
            for side in Dir::HORIZONTAL {
                let next = at.offset(side);
                let up = next.offset(Dir::Up);
                let to = if stand(next) {
                    Some(next)
                } else if stand(up) && head(at.add(0, 2, 0)) {
                    Some(up)
                } else if clear(next) && head(up) && !wet(next) {
                    (1..=3).map(|n| next.add(0, -n, 0)).take_while(|&p| clear(p)).find(|&p| stand(p))
                } else {
                    None
                };
                let Some(to) = to else { continue };
                if there(to) {
                    return Some(true);
                }
                if seen.len() < WALK_CELLS && seen.insert(to) {
                    queue.push_back(to);
                }
            }
        }
        (seen.len() > 1).then_some(false)
    }

    /// Ten columns at random, each from the top down, until the golem fits. It stands on the corner of a block.
    /// Water does not stop it: the platforms of most farms are covered with it.
    fn spawn_village_golem(&mut self, middle: Pos) -> Option<Pos> {
        for _ in 0..GOLEM_TRIES {
            let mut roll = |reach: i32| (splitmix64(&mut self.world_rng_state) % (2 * reach as u64 + 1)) as i32 - reach;
            let (dx, dz) = (roll(SPAWN[0]), roll(SPAWN[2]));
            let fits = |p: Pos| {
                is_spawnable_surface(get_block(&self.blocks, p.offset(Dir::Down)))
                    && (0..3).all(|y| {
                        [(0, 0), (-1, 0), (0, -1), (-1, -1)].iter().all(|&(x, z)| {
                            let q = p.add(x, y, z);
                            let block = get_block(&self.blocks, q);
                            !matches!(block, Block::Fluid { kind: FluidKind::Lava, .. }) && block.collision_aabb_in(&self.blocks, q).is_none()
                        })
                    })
            };
            let spot = (-SPAWN[1]..=SPAWN[1]).rev().map(|dy| middle.add(dx, dy, dz)).find(|&p| fits(p));
            if let Some(p) = spot {
                let id = self.next_entity_id;
                self.next_entity_id += 1;
                self.entities.push(Entity::new_mob(id, corner(p), [0.0; 3], MobKind::IronGolem));
                self.entity_presence_mask = compute_entity_presence_mask(&self.entities);
                return spot;
            }
        }
        None
    }

    fn village_report(&self, vs: &Villages, v: &Village) -> VillageReport {
        let own: Vec<&Dweller> = vs.dwellers.values().filter(|d| d.village == Some(v.id)).collect();
        let claimed: [Vec<Pos>; 3] = std::array::from_fn(|slot| {
            let mut all: Vec<Pos> = own.iter().filter_map(|d| d.claimed[slot]).collect();
            all.sort_unstable();
            all.dedup();
            all
        });
        let worked = own.iter().filter(|d| d.worked_at.is_some_and(|t| self.gt - t <= WORKED_WITHIN)).count();
        let golems = self
            .entities
            .iter()
            .filter(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::IronGolem, .. }) && v.outside(e.pos) <= LEAVE as f64)
            .count();
        let with_bed = claimed[BED].len();
        let blocked_by = [
            (own.len() < VILLAGERS_PER_GOLEM, "fewer than 10 villagers"),
            (with_bed + v.free[BED].len() < GOLEM_BEDS, "fewer than 20 beds"),
            (with_bed < own.len(), "a villager without a bed"),
            (worked * 4 < own.len() * 3, "fewer than 75% of the villagers worked in the last day"),
            (golems >= (own.len() / VILLAGERS_PER_GOLEM).max(1), "enough golems already"),
        ];
        VillageReport {
            id: v.id,
            min: v.min,
            max: v.max,
            center: v.center(),
            villagers: own.len(),
            with_bed,
            worked,
            golems,
            claimed,
            free: v.free.clone(),
            golems_made: v.golems_made,
            golem_log: v.golem_log.clone(),
            blocked_by: blocked_by.iter().filter(|b| b.0).map(|b| b.1).collect(),
        }
    }

    /// Every Bedrock village as it is now. Empty on Java.
    pub fn bedrock_village_reports(&self) -> Vec<VillageReport> {
        self.bedrock_villages.villages.iter().map(|v| self.village_report(&self.bedrock_villages, v)).collect()
    }
}

impl VillageReport {
    pub fn to_json(&self) -> crate::json::Json {
        use crate::json::{pos_to_json, Json};
        let num = |n: usize| Json::Num(n as f64);
        let corner = |p: [i32; 3]| pos_to_json(Pos::new(p[0], p[1], p[2]));
        let c = self.center;
        let mut o = Json::obj();
        o.insert("id", num(self.id as usize));
        o.insert("min", corner(self.min));
        o.insert("max", corner(self.max));
        o.insert("center", pos_to_json(c));
        o.insert("golems_from", pos_to_json(c.add(-SPAWN[0], -SPAWN[1], -SPAWN[2])));
        o.insert("golems_to", pos_to_json(c.add(SPAWN[0], SPAWN[1], SPAWN[2])));
        o.insert("villagers", num(self.villagers));
        o.insert("villagers_with_bed", num(self.with_bed));
        o.insert("villagers_worked", num(self.worked));
        o.insert("golems", num(self.golems));
        o.insert("golems_made", num(self.golems_made as usize));
        o.insert("golems_made_at", Json::Arr(self.golem_log.iter().map(|&p| pos_to_json(p)).collect()));
        for (name, lists) in [("claimed", &self.claimed), ("unclaimed", &self.free)] {
            let mut by_kind = Json::obj();
            for (kind, list) in KINDS.iter().zip(lists) {
                by_kind.insert(*kind, Json::Arr(list.iter().map(|&p| pos_to_json(p)).collect()));
            }
            o.insert(name, by_kind);
        }
        o.insert("no_golem_because", Json::Arr(self.blocked_by.iter().map(|&s| Json::Str(s.into())).collect()));
        o
    }
}
