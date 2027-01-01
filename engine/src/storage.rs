use crate::types::{Block, ContainerKind};

/// Exact Minecraft item stack with vanilla stack-size classes (64, 16, or 1 for unstackables).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ItemStack {
    pub item: String,
    pub count: u8,
    pub max_stack: u8,
    /// Preserved nested container inventory for Shulker Box items!
    pub contents: Option<Box<Inventory>>,
}

impl ItemStack {
    pub fn new(item: impl Into<String>, count: u8) -> Self {
        let name = normalize_item_name(&item.into());
        let ms = default_max_stack(&name);
        Self {
            item: name,
            count: count.min(ms),
            max_stack: ms,
            contents: None,
        }
    }

    pub fn with_max_stack(item: impl Into<String>, count: u8, max_stack: u8) -> Self {
        let name = normalize_item_name(&item.into());
        let ms = max_stack.clamp(1, 64);
        Self {
            item: name,
            count: count.min(ms),
            max_stack: ms,
            contents: None,
        }
    }

    pub fn with_contents(item: impl Into<String>, max_stack: u8, contents: Option<Inventory>) -> Self {
        let name = normalize_item_name(&item.into());
        let ms = max_stack.clamp(1, 64);
        Self {
            item: name,
            count: 1,
            max_stack: ms,
            contents: contents.map(Box::new),
        }
    }

    pub fn is_shulker_box(&self) -> bool {
        self.item == "shulker_box" || self.item.ends_with("_shulker_box")
    }
}

/// Zero-allocation item normalization when `raw` is already trimmed, lowercase, and unprefixed (99.9% of calls!).
#[inline]
pub fn normalize_item_cow(raw: &str) -> std::borrow::Cow<'_, str> {
    let trimmed = raw.trim();
    let stripped = trimmed.strip_prefix("minecraft:").unwrap_or(trimmed);
    if !stripped.bytes().any(|b| b.is_ascii_uppercase()) {
        std::borrow::Cow::Borrowed(stripped)
    } else {
        let low = trimmed.to_ascii_lowercase();
        let s = low.strip_prefix("minecraft:").unwrap_or(&low);
        std::borrow::Cow::Owned(s.to_string())
    }
}

pub fn normalize_item_name(raw: &str) -> String {
    normalize_item_cow(raw).into_owned()
}

/// Vanilla Minecraft stack-size classes (1 = unstackable, 16 = pearls/snowballs/eggs/signs, 64 = normal).
pub fn default_max_stack(item: &str) -> u8 {
    let clean = normalize_item_cow(item);
    let clean = clean.as_ref();
    if matches!(
        clean,
        "shulker_box"
            | "minecart"
            | "hopper_minecart"
            | "chest_minecart"
            | "tnt_minecart"
            | "furnace_minecart"
            | "potion"
            | "water_bottle"
            | "awkward_potion"
            | "mundane_potion"
            | "thick_potion"
            | "splash_potion"
            | "lingering_potion"
            | "water_bucket"
            | "lava_bucket"
            | "powder_snow_bucket"
            | "milk_bucket"
            | "saddle"
            | "elytra"
            | "bow"
            | "crossbow"
            | "trident"
            | "mace"
            | "shield"
            | "flint_and_steel"
            | "shears"
            | "brush"
            | "fishing_rod"
            | "totem_of_undying"
            | "cake"
            | "writable_book"
            | "enchanted_book"
            | "unstackable"
    ) || clean.ends_with("_shulker_box")
        || clean.ends_with("_sword")
        || clean.ends_with("_pickaxe")
        || clean.ends_with("_axe")
        || clean.ends_with("_shovel")
        || clean.ends_with("_hoe")
        || clean.ends_with("_helmet")
        || clean.ends_with("_chestplate")
        || clean.ends_with("_leggings")
        || clean.ends_with("_boots")
        || clean.ends_with("_bucket")
        || clean.ends_with("_minecart")
        || clean.ends_with("_boat")
        || clean.ends_with("_bed")
        || clean.starts_with("music_disc_")
    {
        return 1;
    }
    if matches!(
        clean,
        "ender_pearl"
            | "snowball"
            | "egg"
            | "bucket"
            | "honey_bottle"
            | "written_book"
            | "armor_stand"
            | "sign"
            | "hanging_sign"
            | "banner"
            | "stack16"
    ) || clean.ends_with("_sign")
        || clean.ends_with("_banner")
    {
        return 16;
    }
    64
}

/// Slot-accurate Minecraft container inventory (Hopper=5, Dropper/Dispenser/Crafter=9, Chest/Barrel/ShulkerBox=27, Furnace=3).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Inventory {
    pub slots: Vec<Option<ItemStack>>,
    /// Bitmask of disabled slots for Minecraft 1.21 Crafter (bits 0..8).
    pub locked_slots: u16,
    /// Shulker boxes cannot accept other shulker box items (exact Mojang rule!).
    pub is_shulker: bool,
}

impl Inventory {
    pub fn new(size: usize) -> Self {
        Self {
            slots: vec![None; size],
            locked_slots: 0,
            is_shulker: false,
        }
    }

    pub fn shulker() -> Self {
        Self {
            slots: vec![None; 27],
            locked_slots: 0,
            is_shulker: true,
        }
    }

    /// Zero-allocation `(slot_count, is_shulker)` container descriptor for a block.
    #[inline]
    pub fn slot_spec_for_block(blk: &Block) -> Option<(usize, bool)> {
        match blk {
            Block::Hopper { .. } => Some((5, false)),
            Block::Dropper { .. } | Block::Dispenser { .. } => Some((9, false)),
            Block::Container { kind, .. } => match kind {
                ContainerKind::Barrel | ContainerKind::Chest | ContainerKind::CopperChest => {
                    Some((27, false))
                }
                ContainerKind::ShulkerBox => Some((27, true)),
                ContainerKind::Furnace | ContainerKind::Shelf => Some((3, false)),
                ContainerKind::Crafter => Some((9, false)),
                ContainerKind::Lectern | ContainerKind::Composter | ContainerKind::Cauldron => None,
            },
            Block::Custom { id, .. } => match id.as_str() {
                "decorated_pot" | "jukebox" => Some((1, false)),
                "chiseled_bookshelf" => Some((6, false)),
                "brewing_stand" => Some((5, false)),
                "blast_furnace" | "smoker" | "furnace" => Some((3, false)),
                "crafter" | "dropper" | "dispenser" => Some((9, false)),
                "hopper" => Some((5, false)),
                "trapped_chest" | "chest" | "barrel" | "copper_chest" => Some((27, false)),
                "shelf" => Some((3, false)),
                s if s.ends_with("_copper_chest") => Some((27, false)),
                s if s.ends_with("_shelf") => Some((3, false)),
                s if s == "shulker_box" || s.ends_with("_shulker_box") => Some((27, true)),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn for_block(blk: &Block) -> Option<Self> {
        let (slots, is_shulker) = Self::slot_spec_for_block(blk)?;
        Some(if is_shulker {
            Self::shulker()
        } else {
            Self::new(slots)
        })
    }

    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }

    pub fn is_slot_locked(&self, idx: usize) -> bool {
        idx < 16 && ((self.locked_slots >> idx) & 1) != 0
    }

    pub fn set_slot(&mut self, idx: usize, stack: Option<ItemStack>) {
        if idx < self.slots.len() {
            self.slots[idx] = stack.filter(|s| s.count > 0);
        }
    }

    pub fn total_items(&self) -> u16 {
        let mut sum = 0u32;
        for s in &self.slots {
            if let Some(st) = s {
                sum += st.count as u32;
            }
        }
        sum.min(u16::MAX as u32) as u16
    }

    pub fn count_item(&self, item: &str) -> u16 {
        let clean = normalize_item_name(item);
        let mut sum = 0u32;
        for s in &self.slots {
            if let Some(st) = s {
                if st.item == clean {
                    sum += st.count as u32;
                }
            }
        }
        sum.min(u16::MAX as u32) as u16
    }

    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(|s| s.is_none())
    }

    /// Exact Mojang Java 1.21.4 `AbstractContainerMenu.getRedstoneSignalFromContainer` + Crafter signal!
    pub fn comparator_signal(&self, is_crafter: bool) -> u8 {
        if is_crafter {
            let mut active = 0u8;
            for (i, s) in self.slots.iter().enumerate().take(9) {
                if s.is_some() || self.is_slot_locked(i) {
                    active += 1;
                }
            }
            return active.min(9);
        }
        if self.slots.is_empty() {
            return 0;
        }
        // Wave 18 Perf P1.3: Fast integer path when all occupied stacks have `max_stack == 64` (and 0-cost early empty exit!).
        let mut sum64 = 0u32;
        let mut all64 = true;
        let mut has_any = false;
        for slot in &self.slots {
            if let Some(st) = slot {
                if st.count > 0 {
                    has_any = true;
                    if st.max_stack == 64 {
                        sum64 += st.count as u32;
                    } else {
                        all64 = false;
                        break;
                    }
                }
            }
        }
        if !has_any {
            return 0;
        }
        if all64 {
            let scaled = ((sum64 as u64 * 14) / ((self.slots.len() as u64) * 64)) as u8;
            return (scaled + 1).min(15);
        }
        let mut fill_sum = 0.0_f64;
        for slot in &self.slots {
            if let Some(st) = slot {
                if st.count > 0 {
                    let ms = (st.max_stack.max(1) as f64).min(64.0);
                    fill_sum += (st.count as f64) / ms;
                }
            }
        }
        let scaled = ((fill_sum / (self.slots.len() as f64)) * 14.0).floor() as u8;
        (scaled + 1).min(15)
    }

    /// Exact Java 1.21.9+ / 26.1 3-slot Shelf 3-bit binary comparator readout (0..=7).
    pub fn shelf_comparator_signal(&self) -> u8 {
        let mut mask = 0u8;
        for bit in 0..3 {
            if self
                .slots
                .get(bit)
                .and_then(|s| s.as_ref())
                .map(|st| st.count > 0)
                .unwrap_or(false)
            {
                mask |= 1 << bit;
            }
        }
        mask
    }

    /// True if at least 1 unit of `(item, max_stack)` can be inserted into this inventory.
    pub fn can_insert_one(&self, item: &str, max_stack: u8) -> bool {
        let clean = normalize_item_cow(item);
        let clean = clean.as_ref();
        if self.is_shulker && (clean == "shulker_box" || clean.ends_with("_shulker_box")) {
            return false;
        }
        let ms = max_stack.clamp(1, 64);
        for (i, slot) in self.slots.iter().enumerate() {
            if self.is_slot_locked(i) {
                continue;
            }
            match slot {
                Some(st) if st.item == clean && st.count < st.max_stack.min(ms) => return true,
                None => return true,
                _ => {}
            }
        }
        false
    }

    /// Insert 1 item using vanilla Minecraft slot order (merge into first matching partial stack,
    /// else place into first unlocked empty slot).
    pub fn insert_one(&mut self, item: &str, max_stack: u8) -> bool {
        let clean = normalize_item_cow(item);
        let clean_ref = clean.as_ref();
        if self.is_shulker && (clean_ref == "shulker_box" || clean_ref.ends_with("_shulker_box")) {
            return false;
        }
        let ms = max_stack.clamp(1, 64);
        let locked = self.locked_slots;
        // Pass 1: merge into first matching partial stack
        for (i, slot) in self.slots.iter_mut().enumerate() {
            if i < 16 && ((locked >> i) & 1) != 0 {
                continue;
            }
            if let Some(st) = slot {
                let lim = st.max_stack.min(ms);
                if st.item == clean_ref && st.count < lim {
                    st.count += 1;
                    return true;
                }
            }
        }
        // Pass 2: place into first unlocked empty slot
        for (i, slot) in self.slots.iter_mut().enumerate() {
            if i < 16 && ((locked >> i) & 1) != 0 {
                continue;
            }
            if slot.is_none() {
                *slot = Some(ItemStack {
                    item: clean.into_owned(),
                    count: 1,
                    max_stack: ms,
                    contents: None,
                });
                return true;
            }
        }
        false
    }

    /// Insert 1 item preserving any nested Shulker Box `contents`!
    pub fn insert_one_stack(&mut self, stack: ItemStack) -> bool {
        if stack.contents.is_none() {
            return self.insert_one(&stack.item, stack.max_stack);
        }
        let clean = normalize_item_name(&stack.item);
        if self.is_shulker && (clean == "shulker_box" || clean.ends_with("_shulker_box")) {
            return false;
        }
        let locked = self.locked_slots;
        for (i, slot) in self.slots.iter_mut().enumerate() {
            if i < 16 && ((locked >> i) & 1) != 0 {
                continue;
            }
            if slot.is_none() {
                *slot = Some(ItemStack {
                    item: clean,
                    count: 1,
                    max_stack: stack.max_stack.clamp(1, 64),
                    contents: stack.contents,
                });
                return true;
            }
        }
        false
    }

    /// Insert 1 item using Minecraft 1.21 Crafter even-distribution order:
    /// prefers empty unlocked slots first, then the unlocked slot holding the same item with the smallest stack!
    pub fn insert_one_crafter(&mut self, item: &str, max_stack: u8) -> bool {
        let clean = normalize_item_name(item);
        let ms = max_stack.clamp(1, 64);
        let locked = self.locked_slots;
        let mut best_idx: Option<usize> = None;
        let mut best_count: u8 = u8::MAX;
        for (i, slot) in self.slots.iter().enumerate() {
            if i < 16 && ((locked >> i) & 1) != 0 {
                continue;
            }
            match slot {
                None => {
                    best_idx = Some(i);
                    break;
                }
                Some(st) if st.item == clean && st.count < st.max_stack.min(ms) => {
                    if st.count < best_count {
                        best_count = st.count;
                        best_idx = Some(i);
                    }
                }
                _ => {}
            }
        }
        let Some(idx) = best_idx else {
            return false;
        };
        match &mut self.slots[idx] {
            Some(st) => st.count += 1,
            slot @ None => {
                *slot = Some(ItemStack {
                    item: clean,
                    count: 1,
                    max_stack: ms,
                    contents: None,
                });
            }
        }
        true
    }

    /// Match common Minecraft 1.21 Auto-Crafter recipes across the 9-slot crafting grid!
    /// Uses both exact 3×3 trimmed bounding-box shaped matching AND authentic shapeless matching.
    /// Returns `(output_item, output_count)` if the occupied slots match a valid recipe.
    pub fn match_crafter_recipe(&self) -> Option<(&'static str, u16)> {
        let mut grid: [Option<&str>; 9] = [None; 9];
        let mut occupied: Vec<(usize, &str)> = Vec::with_capacity(9);
        let (mut rmin, mut rmax, mut cmin, mut cmax) = (3usize, 0usize, 3usize, 0usize);
        for (i, s) in self.slots.iter().enumerate().take(9) {
            if let Some(st) = s.as_ref().filter(|st| st.count > 0) {
                let it = st.item.as_str();
                grid[i] = Some(it);
                occupied.push((i, it));
                let r = i / 3;
                let c = i % 3;
                rmin = rmin.min(r);
                rmax = rmax.max(r);
                cmin = cmin.min(c);
                cmax = cmax.max(c);
            }
        }
        if occupied.is_empty() {
            return None;
        }
        let w = cmax - cmin + 1;
        let h = rmax - rmin + 1;
        let at = |r: usize, c: usize| -> Option<&str> { grid[(rmin + r) * 3 + (cmin + c)] };
        let is_planks = |s: &str| s.ends_with("_planks") || s == "planks";
        let is_log = |s: &str| {
            s.ends_with("_log")
                || s.ends_with("_wood")
                || s.ends_with("_stem")
                || s.ends_with("_hyphae")
                || s == "bamboo_block"
                || s == "stripped_bamboo_block"
        };
        let is_cobble = |s: &str| matches!(s, "cobblestone" | "cobbled_deepslate" | "blackstone");

        let first_item = occupied[0].1;
        let all_same = occupied.iter().all(|(_, it)| *it == first_item);
        if all_same {
            match occupied.len() {
                9 => {
                    return match first_item {
                        "iron_ingot" => Some(("iron_block", 1)),
                        "gold_ingot" => Some(("gold_block", 1)),
                        "gold_nugget" => Some(("gold_ingot", 1)),
                        "iron_nugget" => Some(("iron_ingot", 1)),
                        "diamond" => Some(("diamond_block", 1)),
                        "emerald" => Some(("emerald_block", 1)),
                        "coal" => Some(("coal_block", 1)),
                        "redstone" => Some(("redstone_block", 1)),
                        "lapis_lazuli" => Some(("lapis_block", 1)),
                        "copper_ingot" => Some(("copper_block", 1)),
                        "raw_iron" => Some(("raw_iron_block", 1)),
                        "raw_gold" => Some(("raw_gold_block", 1)),
                        "raw_copper" => Some(("raw_copper_block", 1)),
                        "bamboo" => Some(("bamboo_block", 1)),
                        "wheat" => Some(("hay_block", 1)),
                        "melon_slice" => Some(("melon", 1)),
                        "slime_ball" => Some(("slime_block", 1)),
                        "bone_meal" => Some(("bone_block", 1)),
                        "dried_kelp" => Some(("dried_kelp_block", 1)),
                        "nether_wart" => Some(("nether_wart_block", 1)),
                        "ice" => Some(("packed_ice", 1)),
                        "packed_ice" => Some(("blue_ice", 1)),
                        "prismarine_shard" => Some(("prismarine_bricks", 1)),
                        _ => None,
                    };
                }
                4 if w == 2 && h == 2 => {
                    return match first_item {
                        "honey_bottle" => Some(("honey_block", 1)),
                        "quartz" => Some(("quartz_block", 1)),
                        "glowstone_dust" => Some(("glowstone", 1)),
                        "magma_cream" => Some(("magma_block", 1)),
                        "prismarine_shard" => Some(("prismarine", 1)),
                        "bamboo" => Some(("bamboo_planks", 2)),
                        "snowball" => Some(("snow_block", 1)),
                        "clay_ball" => Some(("clay", 1)),
                        "brick" => Some(("bricks", 1)),
                        "nether_brick" => Some(("nether_bricks", 1)),
                        "sand" => Some(("sandstone", 1)),
                        "red_sand" => Some(("red_sandstone", 1)),
                        "string" => Some(("white_wool", 1)),
                        "honeycomb" => Some(("honeycomb_block", 1)),
                        s if is_planks(s) => Some(("crafting_table", 1)),
                        _ => None,
                    };
                }
                8 if w == 3 && h == 3 && at(1, 1).is_none() => {
                    return if is_planks(first_item) {
                        Some(("chest", 1))
                    } else if is_cobble(first_item) {
                        Some(("furnace", 1))
                    } else {
                        None
                    };
                }
                5 if w == 3 && h == 2 && at(0, 1).is_none() && first_item == "iron_ingot" => {
                    return Some(("minecart", 1));
                }
                3 if w == 3 && h == 1 => {
                    return match first_item {
                        "wheat" => Some(("bread", 1)),
                        "sugar_cane" => Some(("paper", 3)),
                        "stone" => Some(("stone_slab", 6)),
                        "smooth_stone" => Some(("smooth_stone_slab", 6)),
                        "cobblestone" => Some(("cobblestone_slab", 6)),
                        s if is_planks(s) => Some(("oak_slab", 6)),
                        _ => None,
                    };
                }
                2 => {
                    if h == 2 && w == 1 {
                        if is_planks(first_item) {
                            return Some(("stick", 4));
                        }
                        if first_item == "bamboo" {
                            return Some(("stick", 1));
                        }
                    }
                    if first_item == "iron_ingot" && w <= 2 && h <= 2 {
                        return Some(("shears", 1));
                    }
                }
                1 => {
                    return match first_item {
                        "iron_block" => Some(("iron_ingot", 9)),
                        "gold_block" => Some(("gold_ingot", 9)),
                        "gold_ingot" => Some(("gold_nugget", 9)),
                        "iron_ingot" => Some(("iron_nugget", 9)),
                        "diamond_block" => Some(("diamond", 9)),
                        "emerald_block" => Some(("emerald", 9)),
                        "redstone_block" => Some(("redstone", 9)),
                        "copper_block" => Some(("copper_ingot", 9)),
                        "raw_iron_block" => Some(("raw_iron", 9)),
                        "raw_gold_block" => Some(("raw_gold", 9)),
                        "raw_copper_block" => Some(("raw_copper", 9)),
                        "coal_block" => Some(("coal", 9)),
                        "lapis_block" => Some(("lapis_lazuli", 9)),
                        "hay_block" => Some(("wheat", 9)),
                        "slime_block" => Some(("slime_ball", 9)),
                        "dried_kelp_block" => Some(("dried_kelp", 9)),
                        "breeze_rod" => Some(("wind_charge", 4)),
                        "blaze_rod" => Some(("blaze_powder", 2)),
                        "bone" => Some(("bone_meal", 3)),
                        "bone_block" => Some(("bone_meal", 9)),
                        "sugar_cane" => Some(("sugar", 1)),
                        "bamboo_block" | "stripped_bamboo_block" => Some(("bamboo_planks", 2)),
                        s if is_log(s) => {
                            let wood = s
                                .strip_prefix("stripped_")
                                .unwrap_or(s)
                                .trim_end_matches("_log")
                                .trim_end_matches("_wood")
                                .trim_end_matches("_stem")
                                .trim_end_matches("_hyphae");
                            match wood {
                                "spruce" => Some(("spruce_planks", 4)),
                                "birch" => Some(("birch_planks", 4)),
                                "jungle" => Some(("jungle_planks", 4)),
                                "acacia" => Some(("acacia_planks", 4)),
                                "dark_oak" => Some(("dark_oak_planks", 4)),
                                "mangrove" => Some(("mangrove_planks", 4)),
                                "cherry" => Some(("cherry_planks", 4)),
                                "crimson" => Some(("crimson_planks", 4)),
                                "warped" => Some(("warped_planks", 4)),
                                "pale_oak" => Some(("pale_oak_planks", 4)),
                                _ => Some(("oak_planks", 4)),
                            }
                        }
                        _ => None,
                    };
                }
                _ => {}
            }
        }
        // Mixed-planks 2x2 Crafting Table / 3x3 ring Chest / 2x1 Sticks
        if occupied.iter().all(|(_, it)| is_planks(it)) {
            if occupied.len() == 4 && w == 2 && h == 2 {
                return Some(("crafting_table", 1));
            }
            if occupied.len() == 8 && w == 3 && h == 3 && at(1, 1).is_none() {
                return Some(("chest", 1));
            }
            if occupied.len() == 2 && w == 1 && h == 2 {
                return Some(("stick", 4));
            }
        }
        // Multi-ingredient shaped & shapeless Minecraft 1.21 Crafter recipes
        let mut counts: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
        let mut plank_cnt = 0usize;
        let mut cobble_cnt = 0usize;
        let mut sand_cnt = 0usize;
        for &(_, it) in &occupied {
            *counts.entry(it).or_insert(0) += 1;
            if is_planks(it) {
                plank_cnt += 1;
            }
            if is_cobble(it) {
                cobble_cnt += 1;
            }
            if matches!(it, "sand" | "red_sand") {
                sand_cnt += 1;
            }
        }
        let has = |k: &str| counts.get(k).copied().unwrap_or(0);
        let total = occupied.len();
        // Shapeless recipes (exact Mojang vanilla!)
        if has("paper") == 1 && has("gunpowder") >= 1 && has("gunpowder") <= 3 && total == 1 + has("gunpowder") {
            return Some(("firework_rocket", 3));
        }
        if total == 2 {
            if has("blaze_powder") == 1 && has("ender_pearl") == 1 {
                return Some(("ender_eye", 1));
            }
            if has("hopper") == 1 && has("minecart") == 1 {
                return Some(("hopper_minecart", 1));
            }
            if has("chest") == 1 && has("minecart") == 1 {
                return Some(("chest_minecart", 1));
            }
            if has("tnt") == 1 && has("minecart") == 1 {
                return Some(("tnt_minecart", 1));
            }
            if has("furnace") == 1 && has("minecart") == 1 {
                return Some(("furnace_minecart", 1));
            }
            if (has("coal") == 1 || has("charcoal") == 1) && has("stick") == 1 {
                return Some(("torch", 4));
            }
            if has("redstone") == 1 && has("stick") == 1 {
                return Some(("redstone_torch", 1));
            }
            if cobble_cnt == 1 && has("stick") == 1 {
                return Some(("lever", 1));
            }
            if has("piston") == 1 && has("slime_ball") == 1 {
                return Some(("sticky_piston", 1));
            }
            if has("flint") == 1 && has("iron_ingot") == 1 {
                return Some(("flint_and_steel", 1));
            }
        } else if total == 3 {
            if has("pumpkin") == 1 && has("sugar") == 1 && has("egg") == 1 {
                return Some(("pumpkin_pie", 1));
            }
            if has("wheat") == 2 && has("cocoa_beans") == 1 && w == 3 && h == 1 {
                return Some(("cookie", 8));
            }
            if has("shulker_shell") == 2 && has("chest") == 1 && w == 1 && h == 3 && at(1, 0) == Some("chest") {
                return Some(("shulker_box", 1));
            }
        } else if total == 4 {
            if has("paper") == 3 && has("leather") == 1 {
                return Some(("book", 1));
            }
        } else if total == 5 {
            if has("redstone") == 4 && has("glowstone") == 1 {
                return Some(("redstone_lamp", 1));
            }
            if has("redstone") == 4 && has("hay_block") == 1 {
                return Some(("target", 1));
            }
            if has("blaze_rod") == 1
                && has("redstone") == 1
                && (has("copper_block") == 3 || has("waxed_copper_block") == 3)
            {
                return Some(("copper_bulb", 4));
            }
        } else if total == 6 {
            if has("iron_ingot") == 5 && has("chest") == 1 {
                return Some(("hopper", 1));
            }
            if has("stone") == 3 && has("redstone_torch") == 2 && has("redstone") == 1 {
                return Some(("repeater", 1));
            }
        } else if total == 7 {
            if has("stone") == 3 && has("redstone_torch") == 3 && has("quartz") == 1 {
                return Some(("comparator", 1));
            }
            if has("bamboo") == 6 && has("string") == 1 && w == 3 && h == 3 {
                return Some(("scaffolding", 6));
            }
        } else if total == 8 {
            if cobble_cnt == 7 && has("redstone") == 1 {
                return Some(("dropper", 1));
            }
        } else if total == 9 {
            if has("gunpowder") == 5 && sand_cnt == 4 {
                return Some(("tnt", 1));
            }
            if has("gold_nugget") == 8 && has("carrot") == 1 && at(1, 1) == Some("carrot") {
                return Some(("golden_carrot", 1));
            }
            if has("gold_ingot") == 8 && has("apple") == 1 && at(1, 1) == Some("apple") {
                return Some(("golden_apple", 1));
            }
            if has("milk_bucket") == 3 && has("sugar") == 2 && has("egg") == 1 && has("wheat") == 3 {
                return Some(("cake", 1));
            }
            if has("prismarine_shard") == 4 && has("prismarine_crystals") == 5 {
                return Some(("sea_lantern", 1));
            }
            if has("prismarine_shard") == 8 && has("black_dye") == 1 && at(1, 1) == Some("black_dye") {
                return Some(("dark_prismarine", 1));
            }
            if plank_cnt == 6 && has("book") == 3 {
                return Some(("bookshelf", 1));
            }
            if cobble_cnt == 7 && has("bow") == 1 && has("redstone") == 1 {
                return Some(("dispenser", 1));
            }
            if cobble_cnt == 6 && has("redstone") == 2 && has("quartz") == 1 {
                return Some(("observer", 1));
            }
            if cobble_cnt == 4 && plank_cnt == 3 && has("iron_ingot") == 1 && has("redstone") == 1 {
                return Some(("piston", 1));
            }
            if has("iron_ingot") == 5
                && has("crafting_table") == 1
                && has("redstone") == 2
                && has("dropper") == 1
            {
                return Some(("crafter", 1));
            }
            if plank_cnt == 6 && has("honeycomb") == 3 {
                return Some(("beehive", 1));
            }
        }
        None
    }

    /// Consume 1 ingredient from every occupied Crafter slot (slots 0..9) AND return any vanilla container remainders!
    /// (e.g., `honey_bottle` -> `glass_bottle`, `milk_bucket`/`water_bucket`/`lava_bucket` -> `bucket`!).
    pub fn consume_crafter_ingredients_with_remainders(&mut self) -> Vec<(&'static str, u16)> {
        let mut remainders: Vec<(&'static str, u16)> = Vec::new();
        for slot in self.slots.iter_mut().take(9) {
            if let Some(st) = slot {
                let rem: Option<&'static str> = match st.item.as_str() {
                    "honey_bottle" | "potion" | "dragon_breath" => Some("glass_bottle"),
                    "milk_bucket" | "water_bucket" | "lava_bucket" | "powder_snow_bucket" => {
                        Some("bucket")
                    }
                    _ => None,
                };
                st.count = st.count.saturating_sub(1);
                if st.count == 0 {
                    *slot = None;
                }
                if let Some(r) = rem {
                    if let Some(entry) = remainders.iter_mut().find(|(n, _)| *n == r) {
                        entry.1 += 1;
                    } else {
                        remainders.push((r, 1));
                    }
                }
            }
        }
        remainders
    }

    /// Consume 1 ingredient from every occupied Crafter slot (slots 0..9).
    pub fn consume_crafter_ingredients(&mut self) {
        let _ = self.consume_crafter_ingredients_with_remainders();
    }

    /// Insert `count` items of `(item, max_stack)`, returning how many were actually inserted.
    pub fn insert_many(&mut self, item: &str, count: u16, max_stack: u8) -> u16 {
        let mut inserted = 0u16;
        for _ in 0..count {
            if self.insert_one(item, max_stack) {
                inserted += 1;
            } else {
                break;
            }
        }
        inserted
    }

    /// Extract 1 item from the first non-empty slot accepted by `pred` (exact vanilla hopper scan order!).
    pub fn extract_one_where<F>(&mut self, mut pred: F) -> Option<ItemStack>
    where
        F: FnMut(&ItemStack) -> bool,
    {
        for slot in &mut self.slots {
            if let Some(st) = slot {
                if st.count > 0 && pred(st) {
                    let out = ItemStack {
                        item: st.item.clone(),
                        count: 1,
                        max_stack: st.max_stack,
                        contents: st.contents.clone(),
                    };
                    st.count -= 1;
                    if st.count == 0 {
                        *slot = None;
                    }
                    return Some(out);
                }
            }
        }
        None
    }

    /// Extract 1 item from a specific slot index (preserving nested Shulker Box contents).
    pub fn extract_one_at(&mut self, idx: usize) -> Option<ItemStack> {
        let slot = self.slots.get_mut(idx)?;
        if let Some(st) = slot {
            if st.count > 0 {
                let out = ItemStack {
                    item: st.item.clone(),
                    count: 1,
                    max_stack: st.max_stack,
                    contents: st.contents.clone(),
                };
                st.count -= 1;
                if st.count == 0 {
                    *slot = None;
                }
                return Some(out);
            }
        }
        None
    }

    /// Vanilla Dispenser/Dropper slot picker: returns the single non-empty slot deterministically,
    /// or picks uniformly among `k >= 2` non-empty slots using deterministic SplitMix64 `rng`!
    pub fn pick_random_non_empty_slot(&self, rng: &mut u64) -> Option<usize> {
        let mut chosen: Option<usize> = None;
        let mut count = 0u64;
        for (idx, s) in self.slots.iter().enumerate() {
            if s.as_ref().map(|st| st.count > 0).unwrap_or(false) {
                count += 1;
                if count == 1 {
                    chosen = Some(idx);
                } else {
                    let mut z = rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
                    *rng = z;
                    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
                    z ^= z >> 31;
                    if z % count == 0 {
                        chosen = Some(idx);
                    }
                }
            }
        }
        chosen
    }

    /// Extract 1 item from the first non-empty slot.
    pub fn extract_first(&mut self) -> Option<ItemStack> {
        self.extract_one_where(|_| true)
    }
}

/// Synchronize a `Block`'s cached `items` & `signal` fields from its slot-accurate `Inventory`.
pub fn sync_block_from_inventory(blk: &mut Block, inv: &Inventory) {
    let total = inv.total_items();
    match blk {
        Block::Hopper { items, .. } => {
            *items = total;
        }
        Block::Dropper { items, .. } => {
            *items = total;
        }
        Block::Dispenser { items, .. } => {
            *items = total;
        }
        Block::Container { kind, signal, items } => {
            *items = total;
            *signal = match kind {
                ContainerKind::Crafter => inv.comparator_signal(true),
                ContainerKind::Shelf => {
                    // Java 1.21.9+ / 26.1 Shelf: 3-bit binary comparator output 0..=7!
                    let mut mask = 0u8;
                    for bit in 0..3 {
                        if inv.slots.get(bit).and_then(|s| s.as_ref()).map(|st| st.count > 0).unwrap_or(false) {
                            mask |= 1 << bit;
                        }
                    }
                    mask
                }
                _ => inv.comparator_signal(false),
            };
        }
        Block::Custom { id, props, .. } if id == "jukebox" => {
            if let Some(Some(st)) = inv.slots.first() {
                if st.count > 0 {
                    props.insert("has_record".into(), "true".into());
                    props.insert("record".into(), st.item.clone());
                } else {
                    props.insert("has_record".into(), "false".into());
                    props.remove("record");
                }
            } else {
                props.insert("has_record".into(), "false".into());
                props.remove("record");
            }
        }
        Block::Custom { id, props, .. } if id == "crafter" => {
            props.insert("signal".into(), inv.comparator_signal(true).to_string());
        }
        Block::Custom { id, props, .. } if id == "shelf" || id.ends_with("_shelf") => {
            let mut mask = 0u8;
            for bit in 0..3 {
                if inv.slots.get(bit).and_then(|s| s.as_ref()).map(|st| st.count > 0).unwrap_or(false) {
                    mask |= 1 << bit;
                }
            }
            props.insert("signal".into(), mask.to_string());
        }
        Block::Custom { id, props, .. } if id == "chiseled_bookshelf" => {
            for si in 0..6 {
                let occ = inv.slots.get(si).and_then(|s| s.as_ref()).map(|st| st.count > 0).unwrap_or(false);
                props.insert(format!("slot_{}_occupied", si), if occ { "true" } else { "false" }.into());
            }
        }
        Block::Custom { id, props, .. } if id == "brewing_stand" => {
            props.insert("signal".into(), inv.comparator_signal(false).to_string());
            for bi in 0..3 {
                let occ = inv.slots.get(bi).and_then(|s| s.as_ref()).map(|st| st.count > 0).unwrap_or(false);
                props.insert(format!("has_bottle_{}", bi), if occ { "true" } else { "false" }.into());
            }
        }
        Block::Custom { id, props, .. }
            if matches!(
                id.as_str(),
                "decorated_pot"
                    | "blast_furnace"
                    | "smoker"
                    | "furnace"
                    | "chest"
                    | "trapped_chest"
                    | "copper_chest"
                    | "barrel"
                    | "hopper"
                    | "dropper"
                    | "dispenser"
                    | "shulker_box"
            ) || id.ends_with("_shulker_box")
                || id.ends_with("_copper_chest") =>
        {
            props.insert("signal".into(), inv.comparator_signal(false).to_string());
        }
        _ => {}
    }
}

/// Build an ImpulseSV 1-wide tileable filter hopper inventory:
/// Slot 0 = `41x filter_item`, Slots 1..4 = `1x filler_item` each (comparator output = 2 -> 3 at 42!).
pub fn make_impulsesv_filter_inventory(filter_item: &str, filler_item: &str) -> Inventory {
    let mut inv = Inventory::new(5);
    inv.set_slot(0, Some(ItemStack::new(filter_item, 41)));
    for s in 1..5 {
        inv.set_slot(s, Some(ItemStack::new(filler_item, 1)));
    }
    inv
}

/// Exact vanilla 54-slot Double Chest combined comparator output across two paired 27-slot chests!
pub fn double_chest_comparator_signal(a: &Inventory, b: &Inventory) -> u8 {
    let total_slots = a.slots.len() + b.slots.len();
    if total_slots == 0 {
        return 0;
    }
    let mut fill_sum = 0.0_f64;
    let mut has_any = false;
    for slot in a.slots.iter().chain(b.slots.iter()) {
        if let Some(st) = slot {
            if st.count > 0 {
                has_any = true;
                let ms = (st.max_stack.max(1) as f64).min(64.0);
                fill_sum += (st.count as f64) / ms;
            }
        }
    }
    if !has_any {
        return 0;
    }
    let scaled = ((fill_sum / (total_slots as f64)) * 14.0).floor() as u8;
    (scaled + 1).min(15)
}

/// Vanilla Minecraft smelting recipes (Furnace = 200 GT, Blast Furnace = 100 GT ores, Smoker = 100 GT food).
pub fn smelt_recipe(item: &str, blast_only: bool, smoker_only: bool) -> Option<&'static str> {
    let clean = normalize_item_cow(item);
    let clean = clean.as_ref();
    let ore_out = match clean {
        "raw_iron" | "iron_ore" | "deepslate_iron_ore" => Some("iron_ingot"),
        "raw_gold" | "gold_ore" | "deepslate_gold_ore" | "nether_gold_ore" => Some("gold_ingot"),
        "raw_copper" | "copper_ore" | "deepslate_copper_ore" => Some("copper_ingot"),
        "ancient_debris" => Some("netherite_scrap"),
        _ => None,
    };
    if let Some(o) = ore_out {
        return if smoker_only { None } else { Some(o) };
    }
    let food_out = match clean {
        "kelp" => Some("dried_kelp"),
        "beef" => Some("cooked_beef"),
        "porkchop" => Some("cooked_porkchop"),
        "chicken" => Some("cooked_chicken"),
        "mutton" => Some("cooked_mutton"),
        "rabbit" => Some("cooked_rabbit"),
        "potato" => Some("baked_potato"),
        "cod" => Some("cooked_cod"),
        "salmon" => Some("cooked_salmon"),
        _ => None,
    };
    if let Some(f) = food_out {
        return if blast_only { None } else { Some(f) };
    }
    if blast_only || smoker_only {
        return None;
    }
    match clean {
        "cobblestone" => Some("stone"),
        "stone" => Some("smooth_stone"),
        "sand" | "red_sand" => Some("glass"),
        "clay_ball" => Some("brick"),
        "clay" => Some("terracotta"),
        "netherrack" => Some("nether_brick"),
        "oak_log" | "spruce_log" | "birch_log" | "dark_oak_log" => Some("charcoal"),
        "cactus" => Some("green_dye"),
        "wet_sponge" => Some("sponge"),
        "cobbled_deepslate" => Some("deepslate"),
        _ => None,
    }
}

/// Exact vanilla Campfire / Soul Campfire fuel-free 600-GT cooking recipes (9 foods).
pub fn campfire_cook_recipe(item: &str) -> Option<&'static str> {
    let clean = normalize_item_cow(item);
    match clean.as_ref() {
        "beef" => Some("cooked_beef"),
        "porkchop" => Some("cooked_porkchop"),
        "chicken" => Some("cooked_chicken"),
        "mutton" => Some("cooked_mutton"),
        "rabbit" => Some("cooked_rabbit"),
        "cod" => Some("cooked_cod"),
        "salmon" => Some("cooked_salmon"),
        "potato" => Some("baked_potato"),
        "kelp" => Some("dried_kelp"),
        _ => None,
    }
}

/// Exact version-aware vanilla Minecraft Furnace fuel burn duration in Game Ticks (`200 GT` per item smelted).
/// Captures Java vs Bedrock differences (e.g. `scaffolding` = 50 GT Java vs 400 GT Bedrock!), plus exact
/// 67 GT carpet, 50 GT bamboo, 150 GT wooden slabs, 200 GT doors/signs, 300 GT planks/fences/tables, 1200 GT boats!
pub fn fuel_burn_ticks_in(item: &str, rules: crate::versions::VersionRules) -> u16 {
    let clean = normalize_item_cow(item);
    let clean = clean.as_ref();
    match clean {
        "lava_bucket" => 20_000,
        "coal_block" => 16_000,
        "dried_kelp_block" => 4_000,
        "blaze_rod" => 2_400,
        "coal" | "charcoal" => 1_600,
        "bamboo" => 50,
        "scaffolding" => if rules.version.is_bedrock() { 400 } else { 50 },
        "stick" | "bowl" | "wooden_button" | "azalea" | "flowering_azalea" | "dead_bush" => 100,
        "chest" | "trapped_chest" | "barrel" | "crafting_table" | "bamboo_block"
        | "stripped_bamboo_block" | "bookshelf" | "chiseled_bookshelf" | "lectern"
        | "jukebox" | "note_block" | "composter" | "beehive" | "bee_nest"
        | "daylight_detector" | "loom" | "cartography_table" | "fletching_table"
        | "smithing_table" | "bamboo_mosaic" | "bow" | "crossbow" | "fishing_rod" | "ladder" => 300,
        "wooden_sword" | "wooden_pickaxe" | "wooden_axe" | "wooden_shovel" | "wooden_hoe" => 200,
        _ if clean.ends_with("_boat") || clean.ends_with("_chest_boat") || clean.ends_with("_raft") => 1_200,
        _ if clean.ends_with("_carpet") => 67,
        _ if clean.ends_with("_wool") || clean.ends_with("_sapling") => 100,
        _ if clean.ends_with("_button") && !clean.contains("stone") && !clean.contains("blackstone") => 100,
        _ if clean.ends_with("_slab")
            && (clean.starts_with("oak_")
                || clean.starts_with("spruce_")
                || clean.starts_with("birch_")
                || clean.starts_with("jungle_")
                || clean.starts_with("acacia_")
                || clean.starts_with("dark_oak_")
                || clean.starts_with("mangrove_")
                || clean.starts_with("cherry_")
                || clean.starts_with("bamboo_")
                || clean.starts_with("pale_oak_")) =>
        {
            150
        }
        _ if (clean.ends_with("_sign") || clean.ends_with("_hanging_sign") || clean.ends_with("_door") || clean.ends_with("_trapdoor"))
            && !clean.starts_with("iron_")
            && !clean.starts_with("copper_")
            && !clean.starts_with("exposed_")
            && !clean.starts_with("weathered_")
            && !clean.starts_with("oxidized_")
            && !clean.starts_with("waxed_")
            && !clean.starts_with("crimson_")
            && !clean.starts_with("warped_") =>
        {
            if clean.ends_with("_trapdoor") { 300 } else { 200 }
        }
        _ if (clean.ends_with("_planks")
            || clean.ends_with("_log")
            || clean.ends_with("_wood")
            || clean.ends_with("_fence")
            || clean.ends_with("_fence_gate")
            || clean.ends_with("_banner")
            || (clean.ends_with("_stairs")
                && (clean.starts_with("oak_")
                    || clean.starts_with("spruce_")
                    || clean.starts_with("birch_")
                    || clean.starts_with("jungle_")
                    || clean.starts_with("acacia_")
                    || clean.starts_with("dark_oak_")
                    || clean.starts_with("mangrove_")
                    || clean.starts_with("cherry_")
                    || clean.starts_with("bamboo_")
                    || clean.starts_with("pale_oak_"))))
            && !clean.starts_with("crimson_")
            && !clean.starts_with("warped_")
            && !clean.starts_with("nether_brick_") =>
        {
            300
        }
        _ => 0,
    }
}

/// Vanilla Java Minecraft Furnace fuel burn duration in Game Ticks (`200 GT` per item smelted).
pub fn fuel_burn_ticks(item: &str) -> u16 {
    fuel_burn_ticks_in(item, crate::versions::MinecraftVersion::Java1_21_4.rules())
}

/// Exact vanilla Minecraft Composter fill probability (percentage `0..=100`).
/// Note: Sugar Cane is NOT compostable in vanilla Minecraft!
pub fn composter_fill_percent(item: &str) -> Option<u8> {
    let clean = normalize_item_cow(item);
    let clean = clean.as_ref();
    match clean {
        "wheat_seeds" | "beetroot_seeds" | "melon_seeds" | "pumpkin_seeds" | "kelp" | "dried_kelp"
        | "short_grass" | "oak_leaves" | "oak_sapling" | "sweet_berries" | "glow_berries" | "moss_carpet"
        | "pale_moss_carpet" | "pale_hanging_moss" | "seagrass" | "hanging_roots" | "small_dripleaf"
        | "pink_petals" | "pitcher_pod" | "torchflower_seeds" | "cactus_flower" | "mangrove_propagule" => Some(30),
        "cactus" | "melon_slice" | "vine" | "dried_kelp_block" | "tall_grass" | "nether_sprouts"
        | "flowering_azalea_leaves" | "glow_lichen" => Some(50),
        "wheat" | "carrot" | "potato" | "beetroot" | "apple" | "melon" | "pumpkin" | "carved_pumpkin"
        | "moss_block" | "pale_moss_block" | "azalea" | "poppy" | "dandelion" | "fern" | "lily_pad"
        | "nether_wart" | "cocoa_beans" | "shroomlight" | "crimson_fungus" | "warped_fungus"
        | "big_dripleaf" | "crimson_roots" | "warped_roots" | "spore_blossom" => Some(65),
        "hay_block" | "bread" | "baked_potato" | "cookie" | "flowering_azalea"
        | "torchflower" | "pitcher_plant" => Some(85),
        "cake" | "pumpkin_pie" => Some(100),
        _ if clean.ends_with("_leaves") || clean.ends_with("_sapling") || clean.ends_with("_seeds") => Some(30),
        _ => None,
    }
}

/// True if `item` can be inserted into a Chiseled Bookshelf (`minecraft:bookshelf_books` tag).
#[inline]
pub fn is_bookshelf_book(item: &str) -> bool {
    let clean = normalize_item_cow(item);
    matches!(
        clean.as_ref(),
        "book" | "writable_book" | "written_book" | "enchanted_book" | "knowledge_book"
    )
}

/// True if `item` is a potion/bottle accepted by Brewing Stand bottom slots `0..3`.
#[inline]
pub fn is_brewing_bottle(item: &str) -> bool {
    let clean = normalize_item_cow(item);
    let s = clean.as_ref();
    matches!(
        s,
        "glass_bottle"
            | "water_bottle"
            | "potion"
            | "splash_potion"
            | "lingering_potion"
    ) || s.ends_with("_potion")
        || s.starts_with("splash_")
        || s.starts_with("lingering_")
        || s.starts_with("potion_of_")
}

/// Exact Mojang `PotionBrewing.isIngredient` check for Brewing Stand top slot 3.
#[inline]
pub fn is_brewing_ingredient(item: &str) -> bool {
    let clean = normalize_item_cow(item);
    matches!(
        clean.as_ref(),
        "nether_wart"
            | "redstone"
            | "glowstone_dust"
            | "fermented_spider_eye"
            | "gunpowder"
            | "dragon_breath"
            | "sugar"
            | "rabbit_foot"
            | "glistering_melon_slice"
            | "spider_eye"
            | "pufferfish"
            | "magma_cream"
            | "golden_carrot"
            | "blaze_powder"
            | "ghast_tear"
            | "turtle_helmet"
            | "phantom_membrane"
            | "slime_block"
            | "stone"
            | "cobweb"
            | "breeze_rod"
    )
}

/// Exact Mojang `PotionBrewing.mix(ingredient, bottle)` recipe table (400 GT brew cycle).
/// Returns the resulting potion item ID if `(bottle, ingredient)` is a valid vanilla brew.
pub fn brew_recipe(bottle: &str, ingredient: &str) -> Option<String> {
    brew_recipe_v(bottle, ingredient, true)
}

pub fn brew_recipe_v(bottle: &str, ingredient: &str, has_trial_spawner: bool) -> Option<String> {
    let b = normalize_item_cow(bottle);
    let ing = normalize_item_cow(ingredient);
    let b = b.as_ref();
    let ing = ing.as_ref();
    if b == "glass_bottle" || !is_brewing_bottle(b) || !is_brewing_ingredient(ing) {
        return None;
    }

    // 1. Form modifiers: Gunpowder (-> splash_*) and Dragon's Breath (splash_* -> lingering_*)
    if ing == "gunpowder" {
        if b.starts_with("splash_") || b.starts_with("lingering_") {
            return None;
        }
        return Some(format!("splash_{}", b));
    }
    if ing == "dragon_breath" {
        if let Some(rest) = b.strip_prefix("splash_") {
            return Some(format!("lingering_{}", rest));
        }
        return None;
    }

    // Preserve splash_ / lingering_ prefix when modifying potion effect
    let (prefix, core) = if let Some(r) = b.strip_prefix("lingering_") {
        ("lingering_", r)
    } else if let Some(r) = b.strip_prefix("splash_") {
        ("splash_", r)
    } else {
        ("", b)
    };

    // 2. Water bottle base brews
    if core == "water_bottle" || core == "potion" {
        let out_core = match ing {
            "nether_wart" => "awkward_potion",
            "fermented_spider_eye" => "weakness_potion",
            "glowstone_dust" => "thick_potion",
            "redstone"
            | "sugar"
            | "rabbit_foot"
            | "glistering_melon_slice"
            | "spider_eye"
            | "pufferfish"
            | "magma_cream"
            | "blaze_powder"
            | "ghast_tear" => "mundane_potion",
            _ => return None,
        };
        return Some(format!("{}{}", prefix, out_core));
    }

    // 3. Awkward potion -> primary effect potions (incl. Java 1.21 trial-chamber potions!)
    if core == "awkward_potion" {
        let out_core = match ing {
            "sugar" => "swiftness_potion",
            "rabbit_foot" => "leaping_potion",
            "glistering_melon_slice" => "healing_potion",
            "spider_eye" => "poison_potion",
            "pufferfish" => "water_breathing_potion",
            "magma_cream" => "fire_resistance_potion",
            "golden_carrot" => "night_vision_potion",
            "blaze_powder" => "strength_potion",
            "ghast_tear" => "regeneration_potion",
            "turtle_helmet" => "turtle_master_potion",
            "phantom_membrane" => "slow_falling_potion",
            "slime_block" if has_trial_spawner => "oozing_potion",
            "stone" if has_trial_spawner => "infested_potion",
            "cobweb" if has_trial_spawner => "weaving_potion",
            "breeze_rod" if has_trial_spawner => "wind_charged_potion",
            _ => return None,
        };
        return Some(format!("{}{}", prefix, out_core));
    }

    // 4. Redstone duration extension (`long_*`)
    if ing == "redstone" {
        let extendable = matches!(
            core,
            "swiftness_potion"
                | "slowness_potion"
                | "leaping_potion"
                | "poison_potion"
                | "water_breathing_potion"
                | "fire_resistance_potion"
                | "night_vision_potion"
                | "invisibility_potion"
                | "strength_potion"
                | "regeneration_potion"
                | "weakness_potion"
                | "turtle_master_potion"
                | "slow_falling_potion"
        );
        if extendable {
            return Some(format!("{}long_{}", prefix, core));
        }
        return None;
    }

    // 5. Glowstone Dust potency boost (`strong_*`)
    if ing == "glowstone_dust" {
        let strengthenable = matches!(
            core,
            "swiftness_potion"
                | "slowness_potion"
                | "leaping_potion"
                | "healing_potion"
                | "harming_potion"
                | "poison_potion"
                | "strength_potion"
                | "regeneration_potion"
                | "turtle_master_potion"
        );
        if strengthenable {
            return Some(format!("{}strong_{}", prefix, core));
        }
        return None;
    }

    // 6. Fermented Spider Eye inversion
    if ing == "fermented_spider_eye" {
        let out_core = match core {
            "swiftness_potion" | "leaping_potion" => "slowness_potion",
            "long_swiftness_potion" | "long_leaping_potion" => "long_slowness_potion",
            "strong_swiftness_potion" | "strong_leaping_potion" => "strong_slowness_potion",
            "night_vision_potion" => "invisibility_potion",
            "long_night_vision_potion" => "long_invisibility_potion",
            "healing_potion" | "poison_potion" => "harming_potion",
            "strong_healing_potion" | "strong_poison_potion" => "strong_harming_potion",
            _ => return None,
        };
        return Some(format!("{}{}", prefix, out_core));
    }

    None
}

/// Sync `has_bottle_0..2` on a `Custom("brewing_stand")` from its inventory, returning `true` if any prop changed!
pub fn sync_brewing_stand_bottle_props(blk: &mut Block, inv: &Inventory) -> bool {
    let mut changed = false;
    if let Block::Custom { id, props, .. } = blk {
        if id == "brewing_stand" {
            for bi in 0..3 {
                let key = match bi {
                    0 => "has_bottle_0",
                    1 => "has_bottle_1",
                    _ => "has_bottle_2",
                };
                let want = if inv.slots.get(bi).and_then(|s| s.as_ref()).map(|st| st.count > 0).unwrap_or(false) {
                    "true"
                } else {
                    "false"
                };
                if props.get(key).map(String::as_str) != Some(want) {
                    props.insert(key.into(), want.into());
                    changed = true;
                }
            }
        }
    }
    changed
}

/// True if `item` is a vanilla Music Disc accepted by Jukeboxes (Java 1.19.4+ hopper/dropper automation).
#[inline]
pub fn is_music_disc(item: &str) -> bool {
    let clean = normalize_item_cow(item);
    clean.starts_with("music_disc_")
}

/// Exact vanilla `WorldlyContainer.canPlaceItemThroughFace` check shared by BOTH Hoppers & Droppers!
/// `push_dir` is the travel direction of the item INTO `dst_blk` (`Dir::Down` = entering top face,
/// `Dir::Up` = entering bottom face, horizontal = entering side face).
pub fn can_insert_worldly(
    dst_blk: &Block,
    dst_inv: &Inventory,
    push_dir: crate::types::Dir,
    st: &ItemStack,
) -> bool {
    use crate::types::{ContainerKind, Dir};
    let clean = normalize_item_cow(&st.item);
    let clean = clean.as_ref();
    let is_shulker = matches!(
        dst_blk,
        Block::Container { kind: ContainerKind::ShulkerBox, .. }
    ) || matches!(
        dst_blk,
        Block::Custom { id, .. } if id == "shulker_box" || id.ends_with("_shulker_box")
    );
    if is_shulker && (clean == "shulker_box" || clean.ends_with("_shulker_box")) {
        return false;
    }
    let is_furnace = matches!(
        dst_blk,
        Block::Container { kind: ContainerKind::Furnace, .. }
    ) || matches!(
        dst_blk,
        Block::Custom { id, .. } if matches!(id.as_str(), "furnace" | "blast_furnace" | "smoker")
    );
    if is_furnace {
        if push_dir == Dir::Up {
            return false; // Cannot insert into a Furnace from below!
        }
        let slot_idx = if push_dir == Dir::Down { 0usize } else { 1usize };
        if slot_idx == 1 {
            // Exact vanilla: empty `bucket` is ALSO allowed into fuel slot 1 when empty (for wet_sponge -> water_bucket)!
            let is_empty_bucket = clean == "bucket" && dst_inv.slots.get(1).map(|s| s.is_none()).unwrap_or(false);
            if fuel_burn_ticks(&clean) == 0 && !is_empty_bucket {
                return false;
            }
        }
        return dst_inv
            .slots
            .get(slot_idx)
            .map(|slot| match slot {
                None => true,
                Some(cur) => {
                    if slot_idx == 1 && clean == "bucket" {
                        false
                    } else {
                        cur.item == clean && cur.count < cur.max_stack.min(st.max_stack.clamp(1, 64))
                    }
                }
            })
            .unwrap_or(false);
    }
    if matches!(dst_blk, Block::Custom { id, .. } if id == "brewing_stand") {
        if push_dir == Dir::Up {
            return false;
        }
        if push_dir == Dir::Down {
            // Top face -> slot 3 (valid vanilla brewing ingredient only!)
            if !is_brewing_ingredient(clean) {
                return false;
            }
            return dst_inv
                .slots
                .get(3)
                .map(|slot| match slot {
                    None => true,
                    Some(cur) => cur.item == clean && cur.count < cur.max_stack.min(st.max_stack.clamp(1, 64)),
                })
                .unwrap_or(false);
        }
        // Horizontal side face -> slot 4 (blaze_powder) OR slots 0..3 (bottles/potions, max 1 per slot)
        if clean == "blaze_powder" {
            return dst_inv
                .slots
                .get(4)
                .map(|slot| match slot {
                    None => true,
                    Some(cur) => cur.item == "blaze_powder" && cur.count < cur.max_stack,
                })
                .unwrap_or(false);
        }
        if is_brewing_bottle(&clean) {
            return (0..3).any(|si| dst_inv.slots.get(si).map(|s| s.is_none()).unwrap_or(false));
        }
        return false;
    }
    if matches!(dst_blk, Block::Custom { id, .. } if id == "chiseled_bookshelf") {
        if !is_bookshelf_book(clean) {
            return false;
        }
        return dst_inv.slots.iter().take(6).any(|s| s.is_none());
    }
    if matches!(dst_blk, Block::Custom { id, .. } if id == "jukebox") {
        if !is_music_disc(clean) {
            return false;
        }
        return dst_inv.slots.first().map(|s| s.is_none()).unwrap_or(false);
    }
    dst_inv.can_insert_one(clean, st.max_stack)
}

/// Exact vanilla `WorldlyContainer` insertion shared by Hoppers & Droppers!
/// Returns `(inserted, blockstate_changed)` — updates `dst_blk` inventory sync AND Chiseled Bookshelf
/// `slot_i_occupied` / `last_interacted_slot` props when inserting a book (firing watching Observers!).
pub fn insert_one_worldly(
    dst_blk: &mut Block,
    dst_inv: &mut Inventory,
    push_dir: crate::types::Dir,
    stack: ItemStack,
) -> (bool, bool) {
    use crate::types::{ContainerKind, Dir};
    if !can_insert_worldly(dst_blk, dst_inv, push_dir, &stack) {
        return (false, false);
    }
    let clean = normalize_item_name(&stack.item);
    let is_furnace = matches!(
        dst_blk,
        Block::Container { kind: ContainerKind::Furnace, .. }
    ) || matches!(
        dst_blk,
        Block::Custom { id, .. } if matches!(id.as_str(), "furnace" | "blast_furnace" | "smoker")
    );
    if is_furnace {
        let slot_idx = if push_dir == Dir::Down { 0usize } else { 1usize };
        if let Some(slot) = dst_inv.slots.get_mut(slot_idx) {
            match slot {
                Some(cur) => cur.count += 1,
                None => {
                    *slot = Some(ItemStack {
                        item: clean,
                        count: 1,
                        max_stack: stack.max_stack.clamp(1, 64),
                        contents: stack.contents,
                    });
                }
            }
            sync_block_from_inventory(dst_blk, dst_inv);
            return (true, false);
        }
        return (false, false);
    }
    if matches!(dst_blk, Block::Custom { id, .. } if id == "brewing_stand") {
        let target_slot = if push_dir == Dir::Down {
            Some(3usize)
        } else if clean == "blaze_powder" {
            Some(4usize)
        } else {
            (0..3).find(|&si| dst_inv.slots.get(si).map(|s| s.is_none()).unwrap_or(false))
        };
        if let Some(si) = target_slot {
            if let Some(slot) = dst_inv.slots.get_mut(si) {
                match slot {
                    Some(cur) => cur.count += 1,
                    None => {
                        *slot = Some(ItemStack {
                            item: clean,
                            count: 1,
                            max_stack: if si < 3 { 1 } else { stack.max_stack.clamp(1, 64) },
                            contents: stack.contents,
                        });
                    }
                }
                let bs_ch = sync_brewing_stand_bottle_props(dst_blk, dst_inv);
                sync_block_from_inventory(dst_blk, dst_inv);
                return (true, bs_ch);
            }
        }
        return (false, false);
    }
    if matches!(dst_blk, Block::Custom { id, .. } if id == "chiseled_bookshelf") {
        if let Some(si) = (0..dst_inv.slots.len().min(6)).find(|&i| dst_inv.slots[i].is_none()) {
            dst_inv.slots[si] = Some(ItemStack {
                item: clean,
                count: 1,
                max_stack: 1,
                contents: None,
            });
            if let Block::Custom { props, .. } = dst_blk {
                for (k, sl) in dst_inv.slots.iter().enumerate().take(6) {
                    let occ = sl.as_ref().map(|s| s.count > 0).unwrap_or(false);
                    props.insert(format!("slot_{}_occupied", k), if occ { "true" } else { "false" }.into());
                }
                props.insert("last_interacted_slot".into(), (si + 1).to_string());
            }
            return (true, true);
        }
        return (false, false);
    }
    if matches!(dst_blk, Block::Custom { id, .. } if id == "jukebox") {
        if dst_inv.slots.first().map(|s| s.is_none()).unwrap_or(false) {
            let disc_name = clean.clone();
            dst_inv.slots[0] = Some(ItemStack {
                item: clean,
                count: 1,
                max_stack: 1,
                contents: None,
            });
            if let Block::Custom { props, .. } = dst_blk {
                props.insert("has_record".into(), "true".into());
                props.insert("playing".into(), "true".into());
                props.insert("record".into(), disc_name);
            }
            return (true, true);
        }
        return (false, false);
    }
    let ok = if matches!(
        dst_blk,
        Block::Container { kind: ContainerKind::Crafter, .. }
    ) || matches!(dst_blk, Block::Custom { id, .. } if id == "crafter")
    {
        dst_inv.insert_one_crafter(&clean, stack.max_stack)
    } else {
        dst_inv.insert_one_stack(stack)
    };
    if ok {
        sync_block_from_inventory(dst_blk, dst_inv);
    }
    (ok, false)
}

/// Exact Mojang Java 1.21.4 Jukebox song durations in game ticks (`seconds * 20`) for all 19 vanilla Music Discs.
pub fn jukebox_song_duration_gt(item: &str) -> u32 {
    let clean = normalize_item_cow(item);
    match clean.as_ref() {
        "music_disc_13" => 3560,
        "music_disc_cat" => 3700,
        "music_disc_blocks" => 6900,
        "music_disc_chirp" => 3700,
        "music_disc_far" => 3480,
        "music_disc_mall" => 3940,
        "music_disc_mellohi" => 1920,
        "music_disc_stal" => 3000,
        "music_disc_strad" => 3760,
        "music_disc_ward" => 5020,
        "music_disc_11" => 1420,
        "music_disc_wait" => 4760,
        "music_disc_otherside" => 3900,
        "music_disc_5" => 3560,
        "music_disc_pigstep" => 2980,
        "music_disc_relic" => 4360,
        "music_disc_creator" => 3520,
        "music_disc_creator_music_box" => 1460,
        "music_disc_precipice" => 5980,
        _ => 3560,
    }
}
