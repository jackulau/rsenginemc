//! Enchanting table offers: what each of the three slots costs and gives, for a given enchantment seed.
//! Java `EnchantmentMenu` and `EnchantmentHelper`, with the game's own random number generator.

use crate::item_work::{compatible_ids, enchant_min_cost, max_level_of};
use crate::versions::MinecraftVersion;

/// Java's `java.util.Random`, which `LegacyRandomSource` shares.
#[derive(Debug, Clone)]
pub struct JavaRandom(u64);

impl JavaRandom {
    const MASK: u64 = (1 << 48) - 1;

    pub fn new(seed: i64) -> Self {
        Self((seed as u64 ^ 0x5_DEEC_E66D) & Self::MASK)
    }

    fn next(&mut self, bits: u32) -> i32 {
        self.0 = self.0.wrapping_mul(0x5_DEEC_E66D).wrapping_add(0xB) & Self::MASK;
        (self.0 >> (48 - bits)) as i32
    }

    /// Uniform in `0..bound`; `bound` must be positive.
    pub fn next_int(&mut self, bound: i32) -> i32 {
        if bound & (bound - 1) == 0 {
            return ((bound as i64 * self.next(31) as i64) >> 31) as i32;
        }
        loop {
            let bits = self.next(31);
            let value = bits % bound;
            if bits.wrapping_sub(value).wrapping_add(bound - 1) >= 0 {
                return value;
            }
        }
    }

    pub fn next_float(&mut self) -> f32 {
        self.next(24) as f32 * 5.960_464_5E-8
    }
}

/// Item classes the table enchants (`primary_items`); a book takes them all.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Primary {
    Armor,
    Helmet,
    Chestplate,
    Boots,
    Sword,
    Digger,
    Any,
    Bow,
    FishingRod,
    Trident,
    Crossbow,
    Mace,
    Spear,
}

struct TableEnchant {
    id: &'static str,
    weight: i32,
    /// Highest power at level 1, and the step for each further level.
    max_base: i32,
    max_step: i32,
    on: Primary,
}

const fn row(id: &'static str, weight: i32, max_base: i32, max_step: i32, on: Primary) -> TableEnchant {
    TableEnchant { id, weight, max_base, max_step, on }
}

/// In the order of the `in_enchanting_table` tag, which decides what a roll lands on.
static TABLE: [TableEnchant; 36] = [
    row("protection", 10, 12, 11, Primary::Armor),
    row("fire_protection", 5, 18, 8, Primary::Armor),
    row("feather_falling", 5, 11, 6, Primary::Boots),
    row("blast_protection", 2, 13, 8, Primary::Armor),
    row("projectile_protection", 5, 9, 6, Primary::Armor),
    row("respiration", 2, 40, 10, Primary::Helmet),
    row("aqua_affinity", 2, 41, 0, Primary::Helmet),
    row("thorns", 1, 60, 20, Primary::Chestplate),
    row("depth_strider", 2, 25, 10, Primary::Boots),
    row("sharpness", 10, 21, 11, Primary::Sword),
    row("smite", 5, 25, 8, Primary::Sword),
    row("bane_of_arthropods", 5, 25, 8, Primary::Sword),
    row("knockback", 5, 55, 20, Primary::Sword),
    row("fire_aspect", 2, 60, 20, Primary::Sword),
    row("looting", 2, 65, 9, Primary::Sword),
    row("sweeping_edge", 2, 20, 9, Primary::Sword),
    row("efficiency", 10, 51, 10, Primary::Digger),
    row("silk_touch", 1, 65, 0, Primary::Digger),
    row("unbreaking", 5, 55, 8, Primary::Any),
    row("fortune", 2, 65, 9, Primary::Digger),
    row("power", 10, 16, 10, Primary::Bow),
    row("punch", 2, 37, 20, Primary::Bow),
    row("flame", 2, 50, 0, Primary::Bow),
    row("infinity", 1, 50, 0, Primary::Bow),
    row("luck_of_the_sea", 2, 65, 9, Primary::FishingRod),
    row("lure", 2, 65, 9, Primary::FishingRod),
    row("loyalty", 5, 50, 0, Primary::Trident),
    row("impaling", 2, 21, 8, Primary::Trident),
    row("riptide", 2, 50, 0, Primary::Trident),
    row("channeling", 1, 50, 0, Primary::Trident),
    row("multishot", 2, 50, 0, Primary::Crossbow),
    row("quick_charge", 5, 50, 0, Primary::Crossbow),
    row("piercing", 10, 50, 0, Primary::Crossbow),
    row("density", 5, 25, 8, Primary::Mace),
    row("breach", 2, 65, 9, Primary::Mace),
    row("lunge", 5, 25, 8, Primary::Spear),
];

/// First version group that has the enchantment.
fn since(id: &str) -> MinecraftVersion {
    match id {
        "depth_strider" | "luck_of_the_sea" | "lure" => MinecraftVersion::Java1_8,
        "sweeping_edge" => MinecraftVersion::Java1_11,
        "loyalty" | "impaling" | "riptide" | "channeling" | "multishot" | "quick_charge" | "piercing" => {
            MinecraftVersion::Java1_13
        }
        "density" | "breach" => MinecraftVersion::Java1_21,
        "lunge" => MinecraftVersion::Java26_1,
        _ => MinecraftVersion::Java1_5,
    }
}

/// The number of an enchantment before 1.13.
fn old_number(id: &str) -> u32 {
    const ARMOR: [&str; 9] = [
        "protection", "fire_protection", "feather_falling", "blast_protection", "projectile_protection", "respiration",
        "aqua_affinity", "thorns", "depth_strider",
    ];
    const SWORD: [&str; 7] = ["sharpness", "smite", "bane_of_arthropods", "knockback", "fire_aspect", "looting", "sweeping_edge"];
    const DIGGER: [&str; 4] = ["efficiency", "silk_touch", "unbreaking", "fortune"];
    const BOW: [&str; 4] = ["power", "punch", "flame", "infinity"];
    const ROD: [&str; 2] = ["luck_of_the_sea", "lure"];
    [(0, &ARMOR[..]), (16, &SWORD), (32, &DIGGER), (48, &BOW), (61, &ROD)]
        .iter()
        .find_map(|(first, ids)| ids.iter().position(|&i| i == id).map(|n| first + n as u32))
        .unwrap_or(u32::MAX)
}

/// `enchantable` component: how well an item takes enchantments. `None` = the table refuses it.
pub fn enchantability(item: &str, version: MinecraftVersion) -> Option<i32> {
    match item {
        "book" | "bow" | "fishing_rod" => return Some(1),
        "trident" | "crossbow" => return (version >= MinecraftVersion::Java1_13).then_some(1),
        "mace" => return (version >= MinecraftVersion::Java1_21).then_some(15),
        _ => {}
    }
    let (tier, piece) = item.rsplit_once('_')?;
    let armor = matches!(piece, "helmet" | "chestplate" | "leggings" | "boots");
    let spear = piece == "spear" && version >= MinecraftVersion::Java26_1;
    if !armor && !spear && !matches!(piece, "sword" | "pickaxe" | "axe" | "shovel" | "hoe") {
        return None;
    }
    let value = match (tier, armor) {
        ("wooden", false) => 15,
        ("stone", false) => 5,
        ("iron", false) => 14,
        ("golden", false) => 22,
        ("leather", true) => 15,
        ("chainmail", true) => 12,
        ("iron", true) => 9,
        ("golden", true) => 25,
        ("turtle", true) if piece == "helmet" && version >= MinecraftVersion::Java1_13 => 9,
        ("diamond", _) => 10,
        ("netherite", _) if version >= MinecraftVersion::Java1_16 => 15,
        ("copper", _) if version >= MinecraftVersion::Java26_1 => if armor { 8 } else { 13 },
        _ => return None,
    };
    Some(value)
}

fn takes(on: Primary, item: &str, version: MinecraftVersion) -> bool {
    let piece = item.rsplit('_').next().unwrap_or(item);
    match on {
        Primary::Any => true,
        Primary::Armor => matches!(piece, "helmet" | "chestplate" | "leggings" | "boots"),
        Primary::Helmet => piece == "helmet",
        Primary::Chestplate => piece == "chestplate",
        Primary::Boots => piece == "boots",
        // Spears take what swords take, except the sweep.
        Primary::Sword => piece == "sword" || piece == "spear",
        Primary::Spear => piece == "spear",
        // Hoes became diggers in 1.16.
        Primary::Digger => {
            matches!(piece, "pickaxe" | "axe" | "shovel") || (piece == "hoe" && version >= MinecraftVersion::Java1_16)
        }
        Primary::Bow => item == "bow",
        Primary::FishingRod => item == "fishing_rod",
        Primary::Trident => item == "trident",
        Primary::Crossbow => item == "crossbow",
        Primary::Mace => item == "mace",
    }
}

/// One of the three slots.
#[derive(Debug, Clone, PartialEq)]
pub struct EnchantOffer {
    pub slot: u8,
    /// Experience level the player needs.
    pub level: i32,
    /// Lapis used and levels spent.
    pub lapis: u8,
    pub levels_spent: i32,
    /// The enchantment the table shows before you pick.
    pub clue: Option<(&'static str, u8)>,
    /// Everything the item gets.
    pub enchants: Vec<(&'static str, u8)>,
}

/// `EnchantmentHelper.getEnchantmentCost`: the level a slot asks for, `0` = the slot stays empty.
fn slot_cost(rng: &mut JavaRandom, slot: i32, shelves: i32) -> i32 {
    let shelves = shelves.clamp(0, 15);
    let base = rng.next_int(8) + 1 + (shelves >> 1) + rng.next_int(shelves + 1);
    let cost = match slot {
        0 => (base / 3).max(1),
        1 => base * 2 / 3 + 1,
        _ => base.max(shelves * 2),
    };
    if cost < slot + 1 { 0 } else { cost }
}

fn pick(rng: &mut JavaRandom, list: &[(&'static str, u8, i32)]) -> Option<(&'static str, u8)> {
    let total: i32 = list.iter().map(|e| e.2).sum();
    if total == 0 {
        return None;
    }
    let mut left = rng.next_int(total);
    for &(id, level, weight) in list {
        left -= weight;
        if left < 0 {
            return Some((id, level));
        }
    }
    None
}

/// `EnchantmentHelper.selectEnchantment`.
fn roll_enchants(
    rng: &mut JavaRandom,
    item: &str,
    value: i32,
    level: i32,
    version: MinecraftVersion,
) -> Vec<(&'static str, u8)> {
    let bound = value / 4 + 1;
    let level = level + 1 + rng.next_int(bound) + rng.next_int(bound);
    let spread = (rng.next_float() + rng.next_float() - 1.0) * 0.15;
    let exact = level as f32 + level as f32 * spread;
    let mut power = ((exact as f64 + 0.5).floor() as i32).max(1);
    let mut open: Vec<(&'static str, u8, i32)> = TABLE
        .iter()
        .filter(|e| version >= since(e.id) && (item == "book" || (takes(e.on, item, version) && !(e.id == "sweeping_edge" && item.ends_with("_spear")))))
        .filter_map(|e| {
            // Protections reached further up before 1.9.
            let wider = match e.id {
                "protection" | "projectile_protection" if version <= MinecraftVersion::Java1_8 => 9,
                "fire_protection" | "feather_falling" | "blast_protection" if version <= MinecraftVersion::Java1_8 => 4,
                _ => 0,
            };
            (1..=max_level_of(e.id))
                .rev()
                .find(|&l| {
                    power >= enchant_min_cost(e.id, l) as i32 && power <= e.max_base + wider + e.max_step * (l as i32 - 1)
                })
                .map(|l| (e.id, l, e.weight))
        })
        .collect();
    if version <= MinecraftVersion::Java1_8 {
        // A hash map by number: 16 buckets, doubled when it is three quarters full, lower numbers first in each.
        let buckets = if open.len() > 24 { 64 } else if open.len() > 12 { 32 } else { 16 };
        open.sort_by_key(|e| (old_number(e.0) % buckets, old_number(e.0)));
    }
    let mut out: Vec<(&'static str, u8)> = Vec::new();
    out.extend(pick(rng, &open));
    while !out.is_empty() && rng.next_int(50) <= power {
        let last = out[out.len() - 1].0;
        open.retain(|e| compatible_ids(e.0, last));
        match pick(rng, &open) {
            Some(next) => out.push(next),
            // Before 1.9 the game kept rolling with nothing left to add, which moves the clue.
            None if version <= MinecraftVersion::Java1_8 => {}
            None => break,
        }
        power /= 2;
    }
    if item == "book" && out.len() > 1 {
        out.remove(rng.next_int(out.len() as i32) as usize);
    }
    out
}

/// True when the roll itself matches the game: Java 1.8 and later. Before that the player had no fixed seed,
/// and Bedrock's generator is another one; there the costs and odds hold but not each single result.
pub fn rolls_match_game(version: MinecraftVersion) -> bool {
    (MinecraftVersion::Java1_8..=MinecraftVersion::Java26_1).contains(&version)
}

/// The three offers for `item` with a player's enchantment seed (`XpSeed`) and a number of powering bookshelves.
pub fn enchanting_offers(
    item: &str,
    xp_seed: i32,
    bookshelves: u32,
    version: MinecraftVersion,
) -> Result<Vec<EnchantOffer>, String> {
    let item = item.strip_prefix("minecraft:").unwrap_or(item).to_ascii_lowercase();
    if version == MinecraftVersion::JavaBeta1_7 {
        return Err("this version has no enchanting table".into());
    }
    let value = enchantability(&item, version).ok_or_else(|| format!("'{}' cannot be enchanted at a table", item))?;
    let mut rng = JavaRandom::new(xp_seed as i64);
    let costs = [0, 1, 2].map(|slot| slot_cost(&mut rng, slot, bookshelves.min(15) as i32));
    Ok(costs
        .into_iter()
        .enumerate()
        .map(|(slot, level)| {
            let mut offer =
                EnchantOffer { slot: slot as u8, level, lapis: 0, levels_spent: 0, clue: None, enchants: Vec::new() };
            if level == 0 {
                return offer;
            }
            let mut rng = JavaRandom::new(xp_seed.wrapping_add(slot as i32) as i64);
            offer.enchants = roll_enchants(&mut rng, &item, value, level, version);
            if !offer.enchants.is_empty() {
                offer.clue = Some(offer.enchants[rng.next_int(offer.enchants.len() as i32) as usize]);
            }
            // Since 1.8 a slot takes 1, 2 or 3 levels and as much lapis; before that, every level it asked for.
            (offer.lapis, offer.levels_spent) =
                if version == MinecraftVersion::Java1_5 { (0, level) } else { (slot as u8 + 1, slot as i32 + 1) };
            offer
        })
        .collect())
}
