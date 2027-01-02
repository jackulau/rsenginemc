//! Anvil and grindstone results (`AnvilMenu.createResult` and `GrindstoneMenu.computeResult`, Java 1.21.4).

/// One enchantment's anvil and enchanting numbers.
struct EnchantRule {
    id: &'static str,
    /// Minimum enchanting cost at level 1, and the step for each further level.
    min_base: u32,
    min_step: u32,
    max_level: u8,
    anvil_cost: u32,
    /// Enchantments sharing a group letter exclude each other. Empty = no exclusions.
    groups: &'static str,
    fits: Fits,
}

/// Item classes an enchantment can sit on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fits {
    Durable,
    Vanishing,
    Equippable,
    Armor,
    Helmet,
    Leggings,
    Boots,
    Sword,
    /// Swords and spears.
    Melee,
    SharpWeapon,
    Weapon,
    FireAspect,
    Mining,
    MiningLoot,
    Bow,
    Crossbow,
    Trident,
    Mace,
    Spear,
    FishingRod,
}

const fn rule(
    id: &'static str,
    min_base: u32,
    min_step: u32,
    max_level: u8,
    anvil_cost: u32,
    groups: &'static str,
    fits: Fits,
) -> EnchantRule {
    EnchantRule { id, min_base, min_step, max_level, anvil_cost, groups, fits }
}

/// Exclusion groups: a=protections, b=boots, d=damage, i=infinity/mending, c=crossbow, m=mining, r/s=riptide.
static ENCHANTS: [EnchantRule; 43] = [
    rule("aqua_affinity", 1, 0, 1, 4, "", Fits::Helmet),
    rule("bane_of_arthropods", 5, 8, 5, 2, "d", Fits::Weapon),
    rule("binding_curse", 25, 0, 1, 8, "", Fits::Equippable),
    rule("blast_protection", 5, 8, 4, 4, "a", Fits::Armor),
    rule("breach", 15, 9, 4, 4, "d", Fits::Mace),
    rule("channeling", 25, 0, 1, 8, "r", Fits::Trident),
    rule("density", 5, 8, 5, 2, "d", Fits::Mace),
    rule("depth_strider", 10, 10, 3, 4, "b", Fits::Boots),
    rule("efficiency", 1, 10, 5, 1, "", Fits::Mining),
    rule("feather_falling", 5, 6, 4, 2, "", Fits::Boots),
    rule("fire_aspect", 10, 20, 2, 4, "", Fits::FireAspect),
    rule("fire_protection", 10, 8, 4, 2, "a", Fits::Armor),
    rule("flame", 20, 0, 1, 4, "", Fits::Bow),
    rule("fortune", 15, 9, 3, 4, "m", Fits::MiningLoot),
    rule("frost_walker", 10, 10, 2, 4, "b", Fits::Boots),
    rule("impaling", 1, 8, 5, 4, "d", Fits::Trident),
    rule("infinity", 20, 0, 1, 8, "i", Fits::Bow),
    rule("knockback", 5, 20, 2, 2, "", Fits::Melee),
    rule("looting", 15, 9, 3, 4, "", Fits::Melee),
    rule("loyalty", 12, 7, 3, 2, "s", Fits::Trident),
    rule("luck_of_the_sea", 15, 9, 3, 4, "", Fits::FishingRod),
    rule("lunge", 5, 8, 3, 2, "", Fits::Spear),
    rule("lure", 15, 9, 3, 4, "", Fits::FishingRod),
    rule("mending", 25, 25, 1, 4, "i", Fits::Durable),
    rule("multishot", 20, 0, 1, 4, "c", Fits::Crossbow),
    rule("piercing", 1, 10, 4, 1, "c", Fits::Crossbow),
    rule("power", 1, 10, 5, 1, "", Fits::Bow),
    rule("projectile_protection", 3, 6, 4, 2, "a", Fits::Armor),
    rule("protection", 1, 11, 4, 1, "a", Fits::Armor),
    rule("punch", 12, 20, 2, 4, "", Fits::Bow),
    rule("quick_charge", 12, 20, 3, 2, "", Fits::Crossbow),
    rule("respiration", 10, 10, 3, 4, "", Fits::Helmet),
    rule("riptide", 17, 7, 3, 4, "rs", Fits::Trident),
    rule("sharpness", 1, 11, 5, 1, "d", Fits::SharpWeapon),
    rule("silk_touch", 15, 0, 1, 8, "m", Fits::MiningLoot),
    rule("smite", 5, 8, 5, 2, "d", Fits::Weapon),
    rule("soul_speed", 10, 10, 3, 8, "", Fits::Boots),
    rule("sweeping_edge", 5, 9, 3, 4, "", Fits::Sword),
    rule("swift_sneak", 25, 25, 3, 8, "", Fits::Leggings),
    rule("thorns", 10, 20, 3, 8, "", Fits::Armor),
    rule("unbreaking", 5, 8, 3, 2, "", Fits::Durable),
    rule("vanishing_curse", 25, 0, 1, 8, "", Fits::Vanishing),
    rule("wind_burst", 15, 9, 3, 4, "", Fits::Mace),
];

fn enchant_rule(id: &str) -> Option<&'static EnchantRule> {
    ENCHANTS.binary_search_by(|r| r.id.cmp(id)).ok().map(|i| &ENCHANTS[i])
}

/// True for an enchantment id this table knows (no `minecraft:` prefix).
pub fn is_enchantment(id: &str) -> bool {
    enchant_rule(id).is_some()
}

pub fn is_curse(id: &str) -> bool {
    matches!(id, "binding_curse" | "vanishing_curse")
}

/// Enchanting-table minimum cost of one level, which the grindstone pays back as experience.
pub fn enchant_min_cost(id: &str, level: u8) -> u32 {
    enchant_rule(id).map_or(0, |r| r.min_base + r.min_step * (level.max(1) as u32 - 1))
}

pub(crate) fn max_level_of(id: &str) -> u8 {
    enchant_rule(id).map_or(0, |r| r.max_level)
}

/// Two different enchantments that can sit on one item.
pub(crate) fn compatible_ids(a: &str, b: &str) -> bool {
    matches!((enchant_rule(a), enchant_rule(b)), (Some(a), Some(b)) if compatible(a, b))
}

fn compatible(a: &EnchantRule, b: &EnchantRule) -> bool {
    a.id != b.id && !a.groups.chars().any(|g| b.groups.contains(g))
}

fn has_suffix(item: &str, suffixes: &[&str]) -> bool {
    suffixes.iter().any(|s| item.ends_with(s))
}

fn fits_item(fits: Fits, item: &str) -> bool {
    let sword = item.ends_with("_sword");
    let spear = item.ends_with("_spear");
    let melee = sword || spear;
    let axe = item.ends_with("_axe");
    let helmet = item.ends_with("_helmet");
    let boots = item.ends_with("_boots");
    let leggings = item.ends_with("_leggings");
    let armor = helmet || boots || leggings || item.ends_with("_chestplate");
    let digger = axe || has_suffix(item, &["_pickaxe", "_shovel", "_hoe"]);
    let head = has_suffix(item, &["_head", "_skull"]) || item == "carved_pumpkin";
    match fits {
        Fits::Durable => max_durability(item).is_some(),
        Fits::Vanishing => max_durability(item).is_some() || head || item == "compass",
        Fits::Equippable => armor || head || item == "elytra",
        Fits::Armor => armor,
        Fits::Helmet => helmet,
        Fits::Leggings => leggings,
        Fits::Boots => boots,
        Fits::Sword => sword,
        Fits::Melee => melee,
        Fits::SharpWeapon => melee || axe,
        Fits::Weapon => melee || axe || item == "mace",
        Fits::FireAspect => melee || item == "mace",
        Fits::Mining => digger || item == "shears",
        Fits::MiningLoot => digger,
        Fits::Bow => item == "bow",
        Fits::Crossbow => item == "crossbow",
        Fits::Trident => item == "trident",
        Fits::Mace => item == "mace",
        Fits::Spear => spear,
        Fits::FishingRod => item == "fishing_rod",
    }
}

/// Full durability of a damageable item.
pub fn max_durability(item: &str) -> Option<u32> {
    let fixed = match item {
        "bow" => 384,
        "crossbow" => 465,
        "trident" => 250,
        "fishing_rod" | "flint_and_steel" | "brush" | "wolf_armor" => 64,
        "shears" => 238,
        "shield" => 336,
        "elytra" => 432,
        "mace" => 500,
        "carrot_on_a_stick" => 25,
        "warped_fungus_on_a_stick" => 100,
        _ => 0,
    };
    if fixed > 0 {
        return Some(fixed);
    }
    let (tier, piece) = item.rsplit_once('_')?;
    let armor_part = match piece {
        "helmet" => 11,
        "chestplate" => 16,
        "leggings" => 15,
        "boots" => 13,
        _ => 0,
    };
    if armor_part > 0 {
        let per = match tier {
            "leather" => 5,
            "golden" => 7,
            "copper" => 11,
            "chainmail" | "iron" => 15,
            "turtle" => 25,
            "diamond" => 33,
            "netherite" => 37,
            _ => return None,
        };
        return Some(per * armor_part);
    }
    if matches!(piece, "sword" | "pickaxe" | "axe" | "shovel" | "hoe" | "spear") {
        return match tier {
            "wooden" => Some(59),
            "stone" => Some(131),
            "copper" => Some(190),
            "iron" => Some(250),
            "golden" => Some(32),
            "diamond" => Some(1561),
            "netherite" => Some(2031),
            _ => None,
        };
    }
    None
}

/// True if `material` repairs `item` on an anvil.
pub fn is_repair_material(item: &str, material: &str) -> bool {
    let planks = material.ends_with("_planks");
    match item {
        "shield" => return planks,
        "elytra" => return material == "phantom_membrane",
        "mace" => return material == "breeze_rod",
        "wolf_armor" => return material == "armadillo_scute",
        _ => {}
    }
    if max_durability(item).is_none() {
        return false;
    }
    match item.split('_').next().unwrap_or("") {
        "wooden" => planks,
        "stone" => matches!(material, "cobblestone" | "blackstone" | "cobbled_deepslate"),
        "iron" | "chainmail" => material == "iron_ingot",
        "golden" => material == "gold_ingot",
        "copper" => material == "copper_ingot",
        "diamond" => material == "diamond",
        "netherite" => material == "netherite_ingot",
        "leather" => material == "leather",
        "turtle" => material == "turtle_scute",
        _ => false,
    }
}

/// An item stack as the anvil and grindstone see it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WorkItem {
    pub item: String,
    pub count: u32,
    /// Uses taken, out of `max_durability` (`0` = the item has no durability).
    pub damage: u32,
    pub max_durability: u32,
    pub enchants: Vec<(String, u8)>,
    pub repair_cost: u32,
    pub name: Option<String>,
}

impl WorkItem {
    pub fn new(item: &str) -> Self {
        let item = item.strip_prefix("minecraft:").unwrap_or(item).to_ascii_lowercase();
        let max_durability = max_durability(&item).unwrap_or(0);
        Self { item, count: 1, max_durability, ..Self::default() }
    }

    /// Remaining durability, or `None` for an item without any.
    pub fn durability(&self) -> Option<u32> {
        (self.max_durability > 0).then(|| self.max_durability - self.damage.min(self.max_durability))
    }

    fn is_book(&self) -> bool {
        self.item == "enchanted_book"
    }

    fn level_of(&self, id: &str) -> u8 {
        self.enchants.iter().find(|(e, _)| e == id).map_or(0, |(_, l)| *l)
    }

    fn set_level(&mut self, id: &str, level: u8) {
        match self.enchants.iter_mut().find(|(e, _)| e == id) {
            Some((_, l)) => *l = level,
            None => self.enchants.push((id.to_string(), level)),
        }
    }
}

/// Repair cost after one more piece of work: `2c + 1`.
fn next_repair_cost(cost: u32) -> u32 {
    cost.saturating_mul(2).saturating_add(1)
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct AnvilResult {
    /// `None` when the two inputs do not combine, or when it is too expensive.
    pub result: Option<WorkItem>,
    /// Experience levels, `0` when there is nothing to do.
    pub cost: u32,
    pub too_expensive: bool,
    pub materials_used: u32,
}

/// Work out an anvil operation. `rename`: `Some("")` removes a custom name, `None` leaves the name alone.
pub fn anvil_result(
    left: &WorkItem,
    right: Option<&WorkItem>,
    rename: Option<&str>,
    creative: bool,
    bedrock: bool,
) -> AnvilResult {
    let mut out = left.clone();
    let mut op_cost: u32 = 0;
    let mut materials_used = 0;
    let prior = left.repair_cost.saturating_add(right.map_or(0, |r| r.repair_cost));

    if let Some(right) = right {
        let quarter = out.max_durability / 4;
        if out.max_durability > 0 && is_repair_material(&left.item, &right.item) {
            let mut step = out.damage.min(quarter);
            if step == 0 {
                return AnvilResult::default();
            }
            while step > 0 && materials_used < right.count {
                out.damage -= step;
                op_cost += 1;
                materials_used += 1;
                step = out.damage.min(quarter);
            }
        } else {
            let book = right.is_book();
            if !book && (left.item != right.item || out.max_durability == 0) {
                return AnvilResult::default();
            }
            if out.max_durability > 0 && !book {
                let kept = left.durability().unwrap_or(0)
                    + right.durability().unwrap_or(0)
                    + out.max_durability * 12 / 100;
                let damage = out.max_durability.saturating_sub(kept);
                if damage < out.damage {
                    out.damage = damage;
                    op_cost += 2;
                }
            }
            let (mut any_fit, mut any_refused) = (false, false);
            for (id, right_level) in &right.enchants {
                let Some(rule) = enchant_rule(id) else { continue };
                let have = out.level_of(id);
                let level = if have == *right_level { right_level + 1 } else { have.max(*right_level) };
                let mut ok = creative || left.is_book() || fits_item(rule.fits, &left.item);
                for (other, _) in &out.enchants {
                    if other != id && enchant_rule(other).is_some_and(|o| !compatible(rule, o)) {
                        ok = false;
                        if !bedrock {
                            op_cost += 1;
                        }
                    }
                }
                if !ok {
                    any_refused = true;
                    continue;
                }
                any_fit = true;
                let level = level.min(rule.max_level);
                out.set_level(id, level);
                let per_level = if book { (rule.anvil_cost / 2).max(1) } else { rule.anvil_cost };
                // Bedrock charges only for the levels gained.
                let charged = if bedrock { level.saturating_sub(have) } else { level };
                op_cost += per_level * charged as u32;
                if left.count > 1 {
                    op_cost = 40;
                }
            }
            if any_refused && !any_fit {
                return AnvilResult::default();
            }
        }
    }

    let mut rename_cost = 0;
    if let Some(name) = rename {
        let name = name.trim();
        if name.is_empty() {
            if out.name.take().is_some() {
                rename_cost = 1;
            }
        } else if out.name.as_deref() != Some(name) {
            out.name = Some(name.to_string());
            rename_cost = 1;
        }
    }
    op_cost += rename_cost;
    if op_cost == 0 {
        return AnvilResult::default();
    }
    let mut cost = prior.saturating_add(op_cost);
    let only_rename = rename_cost == op_cost;
    if only_rename && cost >= 40 {
        cost = 39;
    }
    if cost >= 40 && !creative {
        return AnvilResult { result: None, cost, too_expensive: true, materials_used: 0 };
    }
    let worn = left.repair_cost.max(right.map_or(0, |r| r.repair_cost));
    out.repair_cost = if only_rename { worn } else { next_repair_cost(worn) };
    AnvilResult { result: Some(out), cost, too_expensive: false, materials_used }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct GrindstoneResult {
    pub result: Option<WorkItem>,
    pub preserved_curses: Vec<(String, u8)>,
    pub stripped: Vec<(String, u8)>,
    /// Smallest experience award; the game adds `0..xp_base` on top.
    pub xp_base: u32,
}

/// Strip (one input) or combine (two inputs) items on a grindstone.
pub fn grindstone_result(left: &WorkItem, right: Option<&WorkItem>) -> GrindstoneResult {
    let none = GrindstoneResult::default();
    if left.count > 1 || right.is_some_and(|r| r.count > 1) {
        return none;
    }
    let mut out = left.clone();
    match right {
        None => {
            if left.enchants.is_empty() {
                return none;
            }
        }
        Some(right) => {
            if left.item != right.item {
                return none;
            }
            if left.max_durability > 0 {
                let max = left.max_durability.max(right.max_durability);
                let kept = left.durability().unwrap_or(0) + right.durability().unwrap_or(0) + max * 5 / 100;
                out.max_durability = max;
                out.damage = max.saturating_sub(kept);
            } else {
                // Two identical undamageable stacks are simply stacked; enchanted books never stack.
                if left.is_book() || left != right {
                    return none;
                }
                out.count = 2;
            }
            for (id, level) in &right.enchants {
                if is_curse(id) && out.level_of(id) == 0 {
                    out.set_level(id, *level);
                }
            }
        }
    }
    let stripped: Vec<(String, u8)> = left
        .enchants
        .iter()
        .chain(right.iter().flat_map(|r| r.enchants.iter()))
        .filter(|(id, _)| !is_curse(id))
        .cloned()
        .collect();
    let total: u32 = stripped.iter().map(|(id, l)| enchant_min_cost(id, *l)).sum();
    out.enchants.retain(|(id, _)| is_curse(id));
    if out.is_book() && out.enchants.is_empty() {
        out.item = "book".into();
    }
    out.repair_cost = out.enchants.iter().fold(0, |c, _| next_repair_cost(c));
    GrindstoneResult {
        preserved_curses: out.enchants.clone(),
        result: Some(out),
        stripped,
        xp_base: total.div_ceil(2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(item: &str, remaining: u32, enchants: &[(&str, u8)], repair_cost: u32) -> WorkItem {
        let mut w = WorkItem::new(item);
        w.damage = w.max_durability.saturating_sub(remaining);
        w.enchants = enchants.iter().map(|(e, l)| (e.to_string(), *l)).collect();
        w.repair_cost = repair_cost;
        w
    }

    #[test]
    fn enchant_table_is_sorted() {
        assert!(ENCHANTS.windows(2).all(|w| w[0].id < w[1].id));
    }

    #[test]
    fn anvil_repairs_merges_and_prices() {
        // Combining two worn swords: 100 + 100 + 12% of 1561, and Sharpness IV + IV = V at 1 per level.
        let a = tool("diamond_sword", 100, &[("sharpness", 4)], 0);
        let b = tool("diamond_sword", 100, &[("sharpness", 4)], 0);
        let r = anvil_result(&a, Some(&b), None, false, false);
        let w = r.result.unwrap();
        assert_eq!((r.cost, w.durability(), w.level_of("sharpness"), w.repair_cost), (7, Some(387), 5, 1));
        // Bedrock pays only for the one level gained.
        assert_eq!(anvil_result(&a, Some(&b), None, false, true).cost, 3);

        // Each diamond gives back a quarter, and unused ones stay.
        let mut gems = WorkItem::new("diamond");
        gems.count = 64;
        let r = anvil_result(&tool("diamond_pickaxe", 1, &[], 0), Some(&gems), None, false, false);
        assert_eq!((r.materials_used, r.cost), (4, 4));
        assert_eq!(r.result.unwrap().durability(), Some(1561));

        // A book costs half as much per level; an enchantment the item cannot hold gives nothing.
        let book = |e: &str, l| tool("enchanted_book", 0, &[(e, l)], 0);
        assert_eq!(anvil_result(&a, Some(&book("looting", 3)), None, false, false).cost, 6);
        assert_eq!(anvil_result(&a, Some(&book("power", 5)), None, false, false).result, None);
        // Smite does not go on a Sharpness sword.
        assert_eq!(anvil_result(&a, Some(&book("smite", 5)), None, false, false).result, None);
        assert_eq!(anvil_result(&WorkItem::new("stone"), Some(&WorkItem::new("dirt")), None, false, false).cost, 0);
    }

    #[test]
    fn anvil_prior_work_and_rename_cap() {
        let mut w = tool("iron_sword", 250, &[], 0);
        let mut seen = vec![];
        for level in 1..=6u8 {
            let book = tool("enchanted_book", 0, &[("unbreaking", level.min(3))], 0);
            w = anvil_result(&w, Some(&book), None, true, false).result.unwrap();
            seen.push(w.repair_cost);
        }
        assert_eq!(seen, [1, 3, 7, 15, 31, 63]);

        let worn = tool("iron_sword", 250, &[], 63);
        let book = tool("enchanted_book", 0, &[("sharpness", 1)], 0);
        let r = anvil_result(&worn, Some(&book), None, false, false);
        assert!(r.too_expensive && r.result.is_none() && r.cost == 64);
        assert!(anvil_result(&worn, Some(&book), None, true, false).result.is_some());
        // Renaming alone never costs more than 39 and leaves the penalty where it was.
        let r = anvil_result(&worn, None, Some("Excalibur"), false, false);
        assert_eq!((r.cost, r.too_expensive, r.result.unwrap().repair_cost), (39, false, 63));
        assert_eq!(anvil_result(&worn, None, None, false, false).result, None);
    }

    #[test]
    fn grindstone_strips_keeps_curses_and_repairs() {
        let a = tool("diamond_sword", 100, &[("sharpness", 5), ("vanishing_curse", 1)], 31);
        let b = tool("diamond_sword", 200, &[("looting", 3)], 7);
        let r = grindstone_result(&a, Some(&b));
        let w = r.result.unwrap();
        assert_eq!(w.durability(), Some(100 + 200 + 78));
        assert_eq!(w.enchants, [("vanishing_curse".to_string(), 1)]);
        assert_eq!(w.repair_cost, 1);
        // Sharpness V = 1 + 4*11 = 45, Looting III = 15 + 2*9 = 33 -> ceil(78 / 2).
        assert_eq!(r.xp_base, 39);

        let book = tool("enchanted_book", 0, &[("mending", 1)], 3);
        let r = grindstone_result(&book, None);
        let w = r.result.unwrap();
        assert_eq!((w.item.as_str(), w.repair_cost, r.xp_base), ("book", 0, 13));
        assert_eq!(grindstone_result(&tool("iron_axe", 10, &[], 0), None).result, None);
        assert_eq!(grindstone_result(&a, Some(&tool("iron_sword", 10, &[], 0))).result, None);
    }
}
