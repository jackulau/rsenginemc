//! Wandering trader offers. Java up to 1.21.4 is the `VillagerTrades` table (common x5, rare x1); Java
//! 1.21.9+ is the 26.1 `trade_set/wandering_trader` data (buying x2, uncommon x2, common x5).

use crate::physics::splitmix64;
use crate::versions::MinecraftVersion;

/// One line of a merchant's trade list.
#[derive(Debug, Clone, PartialEq)]
pub struct TradeOffer {
    pub buy: String,
    pub buy_count: u8,
    pub sell: String,
    pub sell_count: u8,
    pub uses: u8,
    pub max_uses: u8,
    /// Level the sold tool was enchanted at (`0` = plain item). The price already includes it.
    pub enchant_level: u8,
    pub price_multiplier: f32,
}

impl TradeOffer {
    pub fn sold_out(&self) -> bool {
        self.uses >= self.max_uses
    }
}

/// `(item, emeralds, items sold, max uses)`.
type Sale = (&'static str, u8, u8, u8);

/// Sold for the same price in every version since 1.14.
const SALES_1_14: &[Sale] = &[
    ("sea_pickle", 2, 1, 5),
    ("slime_ball", 4, 1, 5),
    ("glowstone", 2, 1, 5),
    ("nautilus_shell", 5, 1, 5),
    ("fern", 1, 1, 12),
    ("sugar_cane", 1, 1, 8),
    ("pumpkin", 1, 1, 4),
    ("kelp", 3, 1, 12),
    ("cactus", 3, 1, 8),
    ("dandelion", 1, 1, 12),
    ("poppy", 1, 1, 12),
    ("blue_orchid", 1, 1, 8),
    ("allium", 1, 1, 12),
    ("azure_bluet", 1, 1, 12),
    ("red_tulip", 1, 1, 12),
    ("orange_tulip", 1, 1, 12),
    ("white_tulip", 1, 1, 12),
    ("pink_tulip", 1, 1, 12),
    ("oxeye_daisy", 1, 1, 12),
    ("cornflower", 1, 1, 12),
    ("lily_of_the_valley", 1, 1, 7),
    ("wheat_seeds", 1, 1, 12),
    ("beetroot_seeds", 1, 1, 12),
    ("pumpkin_seeds", 1, 1, 12),
    ("melon_seeds", 1, 1, 12),
    ("acacia_sapling", 5, 1, 8),
    ("birch_sapling", 5, 1, 8),
    ("dark_oak_sapling", 5, 1, 8),
    ("jungle_sapling", 5, 1, 8),
    ("oak_sapling", 5, 1, 8),
    ("spruce_sapling", 5, 1, 8),
    ("red_dye", 1, 3, 12),
    ("white_dye", 1, 3, 12),
    ("blue_dye", 1, 3, 12),
    ("pink_dye", 1, 3, 12),
    ("black_dye", 1, 3, 12),
    ("green_dye", 1, 3, 12),
    ("light_gray_dye", 1, 3, 12),
    ("magenta_dye", 1, 3, 12),
    ("yellow_dye", 1, 3, 12),
    ("gray_dye", 1, 3, 12),
    ("purple_dye", 1, 3, 12),
    ("light_blue_dye", 1, 3, 12),
    ("lime_dye", 1, 3, 12),
    ("orange_dye", 1, 3, 12),
    ("brown_dye", 1, 3, 12),
    ("cyan_dye", 1, 3, 12),
    ("brain_coral_block", 3, 1, 8),
    ("bubble_coral_block", 3, 1, 8),
    ("fire_coral_block", 3, 1, 8),
    ("horn_coral_block", 3, 1, 8),
    ("tube_coral_block", 3, 1, 8),
    ("sand", 1, 8, 8),
    ("red_sand", 1, 4, 6),
];
/// Added by the time of 1.20.4.
const SALES_1_20: &[Sale] = &[
    ("cherry_sapling", 5, 1, 8),
    ("mangrove_propagule", 5, 1, 8),
    ("small_dripleaf", 1, 2, 5),
    ("pointed_dripstone", 1, 2, 5),
    ("rooted_dirt", 1, 2, 5),
    ("moss_block", 1, 2, 5),
];
/// Added in 1.21.4.
const SALES_1_21_4: &[Sale] = &[("open_eyeblossom", 1, 1, 7), ("pale_oak_sapling", 5, 1, 8), ("pale_moss_block", 1, 2, 5)];

const SALES_UNTIL_1_21_4: &[Sale] = &[("vine", 1, 1, 12), ("brown_mushroom", 1, 1, 12), ("red_mushroom", 1, 1, 12), ("lily_pad", 1, 2, 5)];
const RARE_UNTIL_1_21_4: &[Sale] = &[
    ("tropical_fish_bucket", 5, 1, 4),
    ("pufferfish_bucket", 5, 1, 4),
    ("packed_ice", 3, 1, 6),
    ("blue_ice", 6, 1, 6),
    ("gunpowder", 1, 1, 8),
    ("podzol", 3, 3, 6),
];

const COMMON_26_1: &[Sale] = &[
    ("tropical_fish_bucket", 3, 1, 4),
    ("pufferfish_bucket", 3, 1, 4),
    ("vine", 1, 3, 4),
    ("pale_hanging_moss", 1, 3, 4),
    ("brown_mushroom", 1, 3, 4),
    ("red_mushroom", 1, 3, 4),
    ("lily_pad", 1, 5, 2),
    ("wildflowers", 1, 1, 12),
    ("tall_dry_grass", 1, 1, 12),
    ("firefly_bush", 3, 1, 12),
    ("golden_dandelion", 2, 1, 12),
    ("name_tag", 1, 1, 5),
];
const UNCOMMON_26_1: &[Sale] = &[
    ("packed_ice", 1, 1, 6),
    ("blue_ice", 6, 1, 6),
    ("gunpowder", 1, 4, 2),
    ("podzol", 3, 3, 6),
    ("acacia_log", 1, 8, 4),
    ("birch_log", 1, 8, 4),
    ("dark_oak_log", 1, 8, 4),
    ("jungle_log", 1, 8, 4),
    ("oak_log", 1, 8, 4),
    ("spruce_log", 1, 8, 4),
    ("cherry_log", 1, 8, 4),
    ("mangrove_log", 1, 8, 4),
    ("pale_oak_log", 1, 8, 4),
    (ENCHANTED_PICKAXE, 1, 1, 1),
    ("long_invisibility_potion", 5, 1, 1),
];
/// `(item, count wanted, emeralds paid)`, two uses each.
const BUYING_26_1: &[(&str, u8, u8)] = &[
    ("water_bottle", 1, 1),
    ("water_bucket", 1, 2),
    ("milk_bucket", 1, 2),
    ("fermented_spider_eye", 1, 3),
    ("baked_potato", 4, 1),
    ("hay_block", 1, 1),
];
/// Enchanted at level 5..=19; each level adds an emerald to the price.
const ENCHANTED_PICKAXE: &str = "iron_pickaxe";

/// `n` different entries in random order.
fn draw<T: Copy>(mut pool: Vec<T>, n: usize, rng: &mut u64) -> Vec<T> {
    let mut out = Vec::with_capacity(n);
    while out.len() < n && !pool.is_empty() {
        out.push(pool.remove((splitmix64(rng) % pool.len() as u64) as usize));
    }
    out
}

fn sale((item, emeralds, count, max_uses): Sale, rng: &mut u64) -> TradeOffer {
    let enchant_level = if item == ENCHANTED_PICKAXE { 5 + (splitmix64(rng) % 15) as u8 } else { 0 };
    TradeOffer {
        buy: "emerald".into(),
        buy_count: emeralds + enchant_level,
        sell: item.into(),
        sell_count: count,
        uses: 0,
        max_uses,
        enchant_level,
        price_multiplier: if enchant_level > 0 { 0.2 } else { 0.05 },
    }
}

/// The common and rare pools of a version that still uses the old table. Bedrock follows the 1.21.4 table.
fn classic_common(version: MinecraftVersion) -> Vec<Sale> {
    let mut pool = [SALES_1_14, SALES_UNTIL_1_21_4].concat();
    if version >= MinecraftVersion::Java1_18 {
        pool.extend(SALES_1_20);
    }
    if version >= MinecraftVersion::Java1_21_4 {
        pool.extend(SALES_1_21_4);
        pool.push(("pale_hanging_moss", 1, 1, 12));
    }
    pool
}

/// Offers of a new wandering trader, or `None` in versions without one.
pub fn roll_trader_offers(version: MinecraftVersion, rng: &mut u64) -> Option<Vec<TradeOffer>> {
    if version < MinecraftVersion::Java1_13 {
        return None;
    }
    if version != MinecraftVersion::Java26_1 {
        let mut picks = draw(classic_common(version), 5, rng);
        picks.extend(draw(RARE_UNTIL_1_21_4.to_vec(), 1, rng));
        return Some(picks.into_iter().map(|s| sale(s, rng)).collect());
    }
    let mut offers: Vec<TradeOffer> = draw(BUYING_26_1.to_vec(), 2, rng)
        .into_iter()
        .map(|(item, wanted, emeralds)| TradeOffer {
            buy: item.into(),
            buy_count: wanted,
            sell: "emerald".into(),
            sell_count: emeralds,
            uses: 0,
            max_uses: 2,
            enchant_level: 0,
            price_multiplier: 0.05,
        })
        .collect();
    let common = [SALES_1_14, SALES_1_20, SALES_1_21_4, COMMON_26_1].concat();
    let mut picks = draw(UNCOMMON_26_1.to_vec(), 2, rng);
    picks.extend(draw(common, 5, rng));
    offers.extend(picks.into_iter().map(|s| sale(s, rng)));
    Some(offers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wave22_trader_tables_match_each_version() {
        use MinecraftVersion::*;
        for (version, common) in [(Java1_13, 58), (Java1_16, 58), (Java1_18, 64), (Java1_21, 64), (Java1_21_4, 68)] {
            assert_eq!(classic_common(version).len(), common, "{version:?}");
        }
        assert_eq!(SALES_1_14.len() + SALES_1_20.len() + SALES_1_21_4.len() + COMMON_26_1.len(), 75);
        assert_eq!((UNCOMMON_26_1.len(), BUYING_26_1.len()), (15, 6));
        let mut rng = 7;
        assert_eq!(roll_trader_offers(Java1_11, &mut rng), None, "no wandering traders before 1.14");
        for _ in 0..200 {
            let old = roll_trader_offers(Java1_21_4, &mut rng).unwrap();
            assert_eq!(old.len(), 6);
            assert!(old.iter().all(|o| o.buy == "emerald" && o.uses == 0));
            assert!(RARE_UNTIL_1_21_4.iter().any(|r| r.0 == old[5].sell), "the sixth offer is the rare one");
            let mut names: Vec<_> = old.iter().map(|o| o.sell.clone()).collect();
            names.sort();
            names.dedup();
            assert_eq!(names.len(), 6, "no offer repeats");

            let new = roll_trader_offers(Java26_1, &mut rng).unwrap();
            assert_eq!(new.len(), 9);
            assert!(new[..2].iter().all(|o| o.sell == "emerald" && o.max_uses == 2), "it buys two things first");
            for pick in new.iter().filter(|o| o.sell == ENCHANTED_PICKAXE) {
                assert!((5..=19).contains(&pick.enchant_level) && pick.buy_count == 1 + pick.enchant_level);
            }
        }
    }
}
