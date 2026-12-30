use crate::types::{Block, ContainerKind};

/// Exact Minecraft item stack with vanilla stack-size classes (64, 16, or 1 for unstackables).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ItemStack {
    pub item: String,
    pub count: u8,
    pub max_stack: u8,
}

impl ItemStack {
    pub fn new(item: impl Into<String>, count: u8) -> Self {
        let name = normalize_item_name(&item.into());
        let ms = default_max_stack(&name);
        Self {
            item: name,
            count: count.min(ms),
            max_stack: ms,
        }
    }

    pub fn with_max_stack(item: impl Into<String>, count: u8, max_stack: u8) -> Self {
        let name = normalize_item_name(&item.into());
        let ms = max_stack.clamp(1, 64);
        Self {
            item: name,
            count: count.min(ms),
            max_stack: ms,
        }
    }

    pub fn is_shulker_box(&self) -> bool {
        self.item == "shulker_box" || self.item.ends_with("_shulker_box")
    }
}

pub fn normalize_item_name(raw: &str) -> String {
    let low = raw.trim().to_ascii_lowercase();
    low.strip_prefix("minecraft:").unwrap_or(&low).to_string()
}

/// Vanilla Minecraft stack-size classes (1 = unstackable, 16 = pearls/snowballs/eggs/signs, 64 = normal).
pub fn default_max_stack(item: &str) -> u8 {
    let clean = normalize_item_name(item);
    if matches!(
        clean.as_str(),
        "shulker_box"
            | "minecart"
            | "hopper_minecart"
            | "chest_minecart"
            | "tnt_minecart"
            | "furnace_minecart"
            | "potion"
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
            | "shield"
            | "flint_and_steel"
            | "shears"
            | "fishing_rod"
            | "totem_of_undying"
            | "cake"
            | "writable_book"
            | "written_book"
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
    {
        return 1;
    }
    if matches!(
        clean.as_str(),
        "ender_pearl"
            | "snowball"
            | "egg"
            | "bucket"
            | "honey_bottle"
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

    pub fn for_block(blk: &Block) -> Option<Self> {
        match blk {
            Block::Hopper { .. } => Some(Self::new(5)),
            Block::Dropper { .. } | Block::Dispenser { .. } => Some(Self::new(9)),
            Block::Container { kind, .. } => match kind {
                ContainerKind::Barrel | ContainerKind::Chest | ContainerKind::CopperChest => {
                    Some(Self::new(27))
                }
                ContainerKind::ShulkerBox => Some(Self::shulker()),
                ContainerKind::Furnace | ContainerKind::Shelf => Some(Self::new(3)),
                ContainerKind::Crafter => Some(Self::new(9)),
                ContainerKind::Lectern | ContainerKind::Composter | ContainerKind::Cauldron => None,
            },
            Block::Custom { id, .. } => match id.as_str() {
                "decorated_pot" => Some(Self::new(1)),
                "chiseled_bookshelf" => Some(Self::new(6)),
                "brewing_stand" => Some(Self::new(5)),
                "blast_furnace" | "smoker" => Some(Self::new(3)),
                "trapped_chest" => Some(Self::new(27)),
                _ => None,
            },
            _ => None,
        }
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
        let mut fill_sum = 0.0_f64;
        let mut has_any = false;
        for slot in &self.slots {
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
        let clean = normalize_item_name(item);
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
        let clean = normalize_item_name(item);
        if self.is_shulker && (clean == "shulker_box" || clean.ends_with("_shulker_box")) {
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
                if st.item == clean && st.count < lim {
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
                    item: clean,
                    count: 1,
                    max_stack: ms,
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
                });
            }
        }
        true
    }

    /// Match common Minecraft 1.21 Auto-Crafter recipes across the 9-slot crafting grid!
    /// Returns `(output_item, output_count)` if the occupied slots match a valid recipe.
    pub fn match_crafter_recipe(&self) -> Option<(&'static str, u16)> {
        let occupied: Vec<(usize, &str)> = self
            .slots
            .iter()
            .enumerate()
            .take(9)
            .filter_map(|(i, s)| s.as_ref().filter(|st| st.count > 0).map(|st| (i, st.item.as_str())))
            .collect();
        if occupied.is_empty() {
            return None;
        }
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
                        "bamboo" => Some(("bamboo_block", 1)),
                        "wheat" => Some(("hay_block", 1)),
                        "melon_slice" => Some(("melon", 1)),
                        "slime_ball" => Some(("slime_block", 1)),
                        "bone_meal" => Some(("bone_block", 1)),
                        "dried_kelp" => Some(("dried_kelp_block", 1)),
                        _ => None,
                    };
                }
                4 => {
                    return match first_item {
                        "quartz" => Some(("quartz_block", 1)),
                        "glowstone_dust" => Some(("glowstone", 1)),
                        "oak_planks" => Some(("crafting_table", 1)),
                        "bamboo" => Some(("bamboo_planks", 2)),
                        "snowball" => Some(("snow_block", 1)),
                        "clay_ball" => Some(("clay", 1)),
                        "brick" => Some(("bricks", 1)),
                        "string" => Some(("white_wool", 1)),
                        _ => None,
                    };
                }
                3 => {
                    return match first_item {
                        "wheat" => Some(("bread", 1)),
                        "sugar_cane" => Some(("paper", 3)),
                        _ => None,
                    };
                }
                2 => {
                    return match first_item {
                        "oak_planks" | "bamboo_planks" => Some(("stick", 4)),
                        "bamboo" => Some(("stick", 1)),
                        _ => None,
                    };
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
                        "bone" => Some(("bone_meal", 3)),
                        "bone_block" => Some(("bone_meal", 9)),
                        "oak_log" => Some(("oak_planks", 4)),
                        "bamboo_block" => Some(("bamboo_planks", 2)),
                        "sugar_cane" => Some(("sugar", 1)),
                        _ => None,
                    };
                }
                _ => {}
            }
        }
        None
    }

    /// Consume 1 ingredient from every occupied Crafter slot (slots 0..9).
    pub fn consume_crafter_ingredients(&mut self) {
        for slot in self.slots.iter_mut().take(9) {
            if let Some(st) = slot {
                st.count = st.count.saturating_sub(1);
                if st.count == 0 {
                    *slot = None;
                }
            }
        }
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
