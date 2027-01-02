"""Where each engine entity field lives in Minecraft entity NBT. Data only.

`studio/entity_fields.js` holds the same literal for the browser and a test keeps the two equal, so use
only strings, numbers, lists and dicts here.

`fields`      every engine field (keys of engine/src/json.rs) by value type, for fields of entity metadata.
              A default value (0, "", false, or the one in `defaults`) means the field is absent.
`kind_fields` the same for fields that belong to one entity kind. Only those in `defaults` may be left out.
`game_tags`   tags the game itself saves (Java 1.21.4):
              [field, scope, tag, NBT type, a, b, lowest tag value, highest tag value, condition]
              with tag = a * field + b. `scope` names mobs, entity types or `groups`; "mob" is any mob and
              "*" any entity. A condition "baby" holds when that field is set (and sets it on import),
              "!baby" when it is not. "@name" is the brain memory minecraft:name; `ttl` types store the time
              to live of a memory that has no value of its own; a "unit" memory is there or not.
`effects`     [Java effect id ("" if Java has none), ticks field, amplifier field, Bedrock numeric id (0 if none)]
`aliases`     other keys that mean the same field: [field, alias, scope, 1 if importers set the alias too]
`names`       fields that may also be given by name, and the number each name stands for
`potions`     potions named differently from their status effect

What the game does not save, or cannot hold exactly, goes into a tag named after the field in PascalCase
(play_dead_ticks: PlayDeadTicks), which the game ignores. Names that would clash with a game tag, and all
`kind_fields`, get the prefix RSEngine.
"""

ENTITY_FIELDS = {
    "fields": {
        "int": [
            "allay_duplication_cooldown", "allay_note_timer", "allay_throw_cooldown", "air_lost", "absorption_ticks",
            "armadillo_unroll_timer", "arrow_piercing", "axolotl_dry_ticks", "axolotl_variant", "baby_grow_ticks",
            "barter_timer", "bee_angry_ticks", "bee_crops_grown", "bee_death_timer", "blaze_attack_step",
            "blaze_charge_ticks", "boat_bubble_ticks", "breed_cooldown", "camel_dash_cooldown", "camel_pose_ticks", "camel_rest_ticks",
            "cart_suction_cooldown", "copper_ox_timer", "copper_oxidation", "court_ticks", "creeper_swell", "cure_ticks",
            "cured_count", "dismount_cooldown", "dolphin_dry_ticks", "dolphins_grace_ticks", "door_break_ticks",
            "drink_timer", "drown_dmg_timer", "drown_ticks", "evoker_spell_cd", "evoker_vex_cd", "evoker_wololo_cd",
            "fatal_poison_ticks", "fire_resistance_ticks", "firework_life", "firework_lifetime", "fishing_bite_ticks",
            "fishing_hook_ticks", "fishing_luck", "fishing_lure", "fishing_wait_ticks", "freeze_ticks", "frog_variant",
            "frost_walker_level", "furnace_fuel", "glowing_ticks", "goat_ram_cd", "gold_armor_pieces",
            "guardian_beam_ticks", "helmet_durability", "horse_variant", "hunger_ticks", "in_love_ticks", "infested_ticks",
            "invisibility_ticks", "last_hurt_by_player_ticks", "last_restock_day", "last_slept_gt",
            "lay_egg_ticks", "leather_armor_pieces", "levitation_ticks", "llama_strength", "llama_variant", "max_trade_uses", "melee_cooldown", "mining_fatigue_ticks",
            "oozing_ticks", "piglin_angry_ticks", "play_dead_ticks", "poison_ticks", "portal_cooldown",
            "protection_points", "puffer_deflate_ticks", "puffer_inflate_ticks", "puffer_state",
            "rabbit_more_carrot_ticks", "rabbit_variant", "ravager_attack_cd", "ravager_roar_ticks",
            "ravager_stun_ticks", "regeneration_amp", "regeneration_ticks", "resin_cooldown", "resistance_amp",
            "resistance_ticks", "restocks_today", "scute_shed_timer", "sheep_color", "shield_disabled_ticks",
            "shield_raised_ticks", "shulker_peek", "silverfish_call_ticks", "slime_size", "slowness_ticks",
            "sniffer_cooldown", "sniffer_dig_ticks", "spit_cooldown", "stray_convert_ticks", "strength_amp", "strength_ticks",
            "swiftness_ticks", "tadpole_age", "temper", "total_trades", "trade_demand", "trade_uses", "trader_despawn_ticks",
            "trident_impaling", "trident_loyalty", "vex_life_ticks", "villager_food", "warden_anger",
            "warden_calm_ticks", "warden_sonic_cd", "warden_sonic_charge", "water_breathing_ticks", "weakness_amp",
            "weakness_ticks", "weaving_ticks", "wind_charged_ticks", "witch_drink_ticks", "wither_invuln_ticks",
            "wither_ticks", "zombified_piglin_anger", "zombify_ticks"
        ],
        "bool": [
            "allay_dancing", "armadillo_rolled", "arrow_is_spectral", "arrow_on_fire", "bat_flying", "bee_has_stung", "bee_pollen",
            "camel_sitting", "charged", "copper_waxed", "creeper_ignited", "drown_converting", "fireball_reflected",
            "fishing_open_water", "frog_pregnant", "goat_left_horn", "goat_right_horn", "goat_screaming", "has_chest", "has_egg",
            "hopper_disabled", "is_immune_to_zombification", "mooshroom_brown", "owner_offline", "parrot_dancing", "parrot_tamed", "pet_sitting",
            "saddled", "strider_shivering", "tamed", "trident_channeling", "trident_returned", "trident_returning",
            "underwater_tnt", "vindicator_johnny", "wither_skull_charged"
        ],
        "float": [
            "absorption_hp", "armor", "armor_toughness", "fall_distance", "horse_jump_strength", "horse_speed",
            "wind_burst_radius"
        ],
        "string": [
            "allay_held_item", "arrow_effect", "arrow_shooter_kind", "boots", "custom_name", "drinking_item",
            "enderman_held_block", "helmet", "horse_armor", "last_attacker_kind", "llama_carpet", "offhand_item", "owner",
            "parrot_mimic_kind", "potion_effect", "villager_profession", "witch_drinking_potion"
        ],
        "block_pos": [
            "allay_note_pos", "creaking_heart_pos", "door_break_pos", "home_pos", "leash_knot", "walk_target",
            "workstation_pos"
        ],
        "block_pos_list": ["sniffer_dug_history"],
        "point": ["goat_ram_target", "trident_owner_pos"],
        "height": ["wind_launch_y"],
        "floats": ["boat_thrust"],
        "entity": [
            "caravan_head", "caravan_tail", "fireball_source_id", "guardian_target", "hooked_entity", "leash_holder",
            "mate", "shulker_bullet_target", "spit_target", "warden_target"
        ],
        "entity_list": ["arrow_pierced_ids"],
        "stack": ["allay_carrying"],
        "inventory": ["mob_inventory", "shulker_contents"]
    },
    "kind_fields": {
        "int": [
            "age", "ai_timer", "count", "duration", "fuse", "hurt_cooldown", "life", "on_fire", "reapplication_delay",
            "value", "wait_time", "warmup"
        ],
        "bool": ["baby", "is_dragon_breath", "on_ground", "sheared", "show_bottom", "stuck"],
        "float": ["health", "max_health", "radius", "radius_on_use", "radius_per_tick"],
        "string": ["axis", "block", "effect", "item", "wood"],
        "block_pos": ["beam_target"],
        "entity": ["owner_id"],
        "inventory": ["inventory"]
    },
    "defaults": {
        "goat_left_horn": 1, "goat_right_horn": 1, "vex_life_ticks": -1, "wind_launch_y": -1e9,
        "age": 0, "ai_timer": -1, "hurt_cooldown": 0, "on_fire": 0, "baby": 0, "is_dragon_breath": 0,
        "on_ground": 0, "sheared": 0, "stuck": 0, "show_bottom": 1, "warmup": 0, "owner_id": 0
    },
    "prefixed": ["allay_held_item", "armor", "custom_name", "home_pos", "horse_armor", "offhand_item", "owner", "shulker_contents"],
    "groups": {
        "ageable": [
            "armadillo", "axolotl", "bee", "camel", "cat", "chicken", "cow", "dolphin", "donkey", "fox", "frog",
            "glow_squid", "goat", "hoglin", "horse", "llama", "mooshroom", "mule", "ocelot", "parrot", "pig", "rabbit",
            "sheep", "sniffer", "squid", "strider", "trader_llama", "turtle", "villager", "wolf"
        ],
        "animal": [
            "armadillo", "axolotl", "bee", "camel", "cat", "chicken", "cow", "donkey", "fox", "frog", "goat",
            "hoglin", "horse", "llama", "mooshroom", "mule", "ocelot", "parrot", "pig", "rabbit", "sheep",
            "sniffer", "strider", "trader_llama", "turtle", "wolf"
        ],
        "zombie_like": [
            "drowned", "husk", "piglin", "zoglin", "zombie", "zombie_villager", "zombified_piglin"
        ]
    },
    "game_tags": [
        ["on_ground", "*", "OnGround", "byte", 1, 0],
        ["fall_distance", "*", "FallDistance", "float", 1, 0],
        ["portal_cooldown", "*", "PortalCooldown", "int", 1, 0],
        ["age", "item xp_orb", "Age", "short", 1, 0],
        ["age", "area_effect_cloud", "Age", "int", 1, 0],
        ["age", "falling_block", "Time", "int", 1, 0],
        ["on_fire", "mob", "Fire", "short", 1, 0],
        ["hurt_cooldown", "mob", "HurtTime", "short", 1, 0, 0, 10],
        ["freeze_ticks", "mob", "TicksFrozen", "int", 1, 0],
        ["absorption_hp", "mob", "AbsorptionAmount", "float", 1, 0],
        ["baby", "zombie_like", "IsBaby", "byte", 1, 0],
        ["baby_grow_ticks", "ageable", "Age", "int", 1, -24000, -24000, -1, "baby"],
        ["breed_cooldown", "ageable", "Age", "int", 1, 0, 1, 2147483647, "!baby"],
        ["in_love_ticks", "animal", "InLove", "int", 1, 0],
        ["tadpole_age", "tadpole", "Age", "int", 1, 0],
        ["sheared", "sheep", "Sheared", "byte", 1, 0],
        ["sheared", "bogged", "sheared", "byte", 1, 0],
        ["drown_ticks", "zombie husk", "InWaterTime", "int", 1, 0, 0, 600, "!drown_converting"],
        ["drown_ticks", "zombie husk", "DrownedConversionTime", "int", -1, 300, 0, 300, "drown_converting"],
        ["stray_convert_ticks", "skeleton", "StrayConversionTime", "int", -1, 300, 0, 300],
        ["zombify_ticks", "piglin piglin_brute hoglin", "TimeInOverworld", "int", 1, 0],
        ["is_immune_to_zombification", "piglin piglin_brute hoglin", "IsImmuneToZombification", "byte", 1, 0],
        ["barter_timer", "piglin", "@admiring_item", "true ttl", 1, 0],
        ["cure_ticks", "zombie_villager", "ConversionTime", "int", 1, 0],
        ["workstation_pos", "villager", "@job_site", "pos", 1, 0],
        ["home_pos", "villager", "@home", "pos", 1, 0],
        ["last_slept_gt", "villager", "@last_slept", "long", 1, 0],
        ["villager_food", "villager", "FoodLevel", "byte", 1, 0],
        ["restocks_today", "villager", "RestocksToday", "int", 1, 0],
        ["last_restock_day", "villager", "LastRestock", "long", 24000, -22000, 1, 1e15],
        ["bee_pollen", "bee", "HasNectar", "byte", 1, 0],
        ["bee_has_stung", "bee", "HasStung", "byte", 1, 0],
        ["bee_crops_grown", "bee", "CropsGrownSincePollination", "int", 1, 0],
        ["bee_angry_ticks", "bee", "AngerTime", "int", 1, 0],
        ["zombified_piglin_anger", "zombified_piglin", "AngerTime", "int", 1, 0],
        ["ravager_attack_cd", "ravager", "AttackTick", "int", 1, 0],
        ["ravager_stun_ticks", "ravager", "StunTick", "int", 1, 0],
        ["ravager_roar_ticks", "ravager", "RoarTick", "int", 1, 0],
        ["goat_ram_cd", "goat", "@ram_cooldown_ticks", "int", 1, 0],
        ["scute_shed_timer", "armadillo", "scute_time", "int", 1, 0],
        ["dolphin_dry_ticks", "dolphin", "Moistness", "int", -1, 2400, 0, 2400],
        ["axolotl_dry_ticks", "axolotl", "Air", "short", -1, 6000, 0, 6000],
        ["play_dead_ticks", "axolotl", "@play_dead_ticks", "int", 1, 0],
        ["rabbit_more_carrot_ticks", "rabbit", "MoreCarrotTicks", "int", 1, 0],
        ["vex_life_ticks", "vex", "LifeTicks", "int", 1, 0],
        ["wither_invuln_ticks", "wither", "Invul", "int", 1, 0],
        ["warden_sonic_cd", "warden", "@sonic_boom_cooldown", "ttl", 1, 0],
        ["warden_calm_ticks", "warden", "@dig_cooldown", "ttl", -1, 1200, 1, 1200],
        ["sniffer_cooldown", "sniffer", "@sniff_cooldown", "ttl", 1, 0],
        ["sniffer_dug_history", "sniffer", "@sniffer_explored_positions", "pos list", 1, 0],
        ["allay_note_pos", "allay", "@liked_noteblock", "pos", 1, 0],
        ["allay_note_timer", "allay", "@liked_noteblock_cooldown_ticks", "int", 1, 0],
        ["allay_throw_cooldown", "allay", "@item_pickup_cooldown_ticks", "int", 1, 0],
        ["allay_duplication_cooldown", "allay", "DuplicationCooldown", "long", 1, 0],
        ["creaking_heart_pos", "creaking", "home_pos", "pos", 1, 0],
        ["saddled", "pig strider", "Saddle", "byte", 1, 0],
        ["trader_despawn_ticks", "wandering_trader trader_llama", "DespawnDelay", "int", 1, 0],
        ["temper", "horse donkey mule camel llama trader_llama", "Temper", "int", 1, 0],
        ["llama_strength", "llama trader_llama", "Strength", "int", 1, 0, 1, 5],
        ["llama_variant", "llama trader_llama", "Variant", "int", 1, 0, 0, 3],
        ["leash_knot", "mob", "leash", "pos", 1, 0],
        ["bat_flying", "bat", "BatFlags", "byte", -1, 1, 0, 1],
        ["has_egg", "turtle", "HasEgg", "byte", 1, 0],
        ["frog_pregnant", "frog", "@is_pregnant", "unit", 1, 0],
        ["tamed", "ocelot", "Trusting", "byte", 1, 0],
        ["pet_sitting", "wolf cat", "Sitting", "byte", 1, 0],
        ["vindicator_johnny", "vindicator", "Johnny", "byte", 1, 0],
        ["stuck", "arrow trident", "inGround", "byte", 1, 0],
        ["arrow_piercing", "arrow", "PierceLevel", "byte", 1, 0],
        ["firework_life", "firework_rocket", "Life", "int", 1, 0],
        ["firework_lifetime", "firework_rocket", "LifeTime", "int", 1, 0],
        ["wither_skull_charged", "wither_skull", "dangerous", "byte", 1, 0],
        ["beam_target", "end_crystal", "beam_target", "pos", 1, 0],
        ["warmup", "evoker_fangs", "Warmup", "int", 1, 0],
        ["furnace_fuel", "furnace_minecart", "Fuel", "short", 1, 0],
        ["hopper_disabled", "hopper_minecart", "Enabled", "byte", -1, 1, 0, 1]
    ],
    "effects": [
        ["speed", "swiftness_ticks", "", 1],
        ["slowness", "slowness_ticks", "", 2],
        ["mining_fatigue", "mining_fatigue_ticks", "", 4],
        ["strength", "strength_ticks", "strength_amp", 5],
        ["regeneration", "regeneration_ticks", "regeneration_amp", 10],
        ["resistance", "resistance_ticks", "resistance_amp", 11],
        ["fire_resistance", "fire_resistance_ticks", "", 12],
        ["water_breathing", "water_breathing_ticks", "", 13],
        ["invisibility", "invisibility_ticks", "", 14],
        ["hunger", "hunger_ticks", "", 17],
        ["weakness", "weakness_ticks", "weakness_amp", 18],
        ["poison", "poison_ticks", "", 19],
        ["wither", "wither_ticks", "", 20],
        ["absorption", "absorption_ticks", "", 22],
        ["levitation", "levitation_ticks", "", 24],
        ["", "fatal_poison_ticks", "", 25],
        ["wind_charged", "wind_charged_ticks", "", 32],
        ["weaving", "weaving_ticks", "", 33],
        ["oozing", "oozing_ticks", "", 34],
        ["infested", "infested_ticks", "", 35],
        ["glowing", "glowing_ticks", "", 0],
        ["dolphins_grace", "dolphins_grace_ticks", "", 0]
    ],
    "aliases": [
        ["allay_carrying", "items", "allay", 0],
        ["allay_held_item", "held_item", "mob", 0],
        ["axolotl_variant", "variant", "axolotl", 1],
        ["charged", "powered", "creeper", 1],
        ["copper_oxidation", "oxidation", "copper_golem", 1],
        ["cure_ticks", "conversion_time", "zombie_villager", 1],
        ["effect", "potion", "area_effect_cloud", 0],
        ["firework_life", "life", "firework_rocket", 1],
        ["firework_lifetime", "lifetime", "firework_rocket", 1],
        ["frog_variant", "variant", "frog", 1],
        ["furnace_fuel", "fuel", "furnace_minecart", 1],
        ["goat_left_horn", "has_left_horn", "goat", 1],
        ["goat_right_horn", "has_right_horn", "goat", 1],
        ["goat_screaming", "is_screaming_goat", "goat", 1],
        ["llama_strength", "strength", "llama trader_llama", 1],
        ["llama_variant", "variant", "llama trader_llama", 1],
        ["mooshroom_brown", "variant", "mooshroom", 1],
        ["mooshroom_brown", "mooshroom_type", "mooshroom", 0],
        ["potion_effect", "potion", "*", 0],
        ["puffer_state", "puff_state", "pufferfish", 1],
        ["rabbit_variant", "variant", "rabbit", 0],
        ["sheep_color", "color", "sheep", 1],
        ["slime_size", "size", "slime magma_cube", 1],
        ["trident_channeling", "channeling", "trident", 0],
        ["villager_profession", "profession", "zombie_villager", 1],
        ["villager_profession", "profession", "villager", 0],
        ["wither_skull_charged", "charged", "wither_skull", 1]
    ],
    "names": {
        "axolotl_variant": {"lucy": 0, "wild": 1, "gold": 2, "cyan": 3, "blue": 4},
        "copper_oxidation": {"unaffected": 0, "exposed": 1, "weathered": 2, "oxidized": 3},
        "frog_variant": {"temperate": 0, "cold": 1, "warm": 2},
        "llama_variant": {"creamy": 0, "white": 1, "brown": 2, "gray": 3},
        "mooshroom_brown": {"red": 0, "brown": 1},
        "parrot_variant": {"red_blue": 0, "blue": 1, "green": 2, "yellow_blue": 3, "gray": 4},
        "rabbit_variant": {
            "brown": 0, "white": 1, "black": 2, "white_splotched": 3, "gold": 4, "salt": 5, "evil": 99
        },
        "sheep_color": {
            "white": 0, "orange": 1, "magenta": 2, "light_blue": 3, "yellow": 4, "lime": 5, "pink": 6, "gray": 7,
            "light_gray": 8, "cyan": 9, "purple": 10, "blue": 11, "brown": 12, "green": 13, "red": 14, "black": 15
        }
    },
    "potions": {
        "harming": "instant_damage", "healing": "instant_health", "leaping": "jump_boost", "swiftness": "speed"
    }
}
