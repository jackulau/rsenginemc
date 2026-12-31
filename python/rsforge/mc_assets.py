"""Official Minecraft 1.21.4 Asset Discovery, Full 1,097-Block Catalog Builder & Runtime Texture Server.

Zero third-party dependencies. Never writes or commits Mojang PNGs into git:
- At runtime (`python cli.py studio`), auto-discovers a local Minecraft client jar
  (`minecraft_bridge/server/client-1.21.4.jar` or the user's `.minecraft/versions/` install)
  and streams official 16x16 Mojang block/item/entity PNGs directly from the zip archive.
- Can also emit an MIT-clean metadata-only catalog (`studio/mc_catalog.json`) containing
  block IDs, categories, 3D shapes, face texture keys, tint flags, and representative RGB colors
  so Studio supports all 1,097 Minecraft 1.21.4 blocks even offline without a jar.
"""

from __future__ import annotations

import json
import os
import re
import struct
import threading
import zipfile
import zlib
from pathlib import Path
from typing import Any, Dict, List, Optional, Tuple


# --- Jar Discovery ---

def find_minecraft_client_jar(extra_roots: Optional[List[Path]] = None) -> Optional[Path]:
    """Locate a local Minecraft Java client jar (prefers 1.21.4, falls back to newest installed)."""
    env_jar = os.environ.get("RSFORGE_MC_JAR")
    if env_jar:
        p = Path(env_jar).expanduser()
        if p.is_file():
            return p

    repo_root = Path(__file__).resolve().parents[2]
    candidates: List[Path] = []

    # 1. Local bridge cache (gitignored)
    server_dir = repo_root / "minecraft_bridge" / "server"
    for name in ("client-1.21.4.jar", "client-1.21.5.jar", "client-1.21.3.jar", "client-1.21.1.jar", "client-1.21.jar"):
        p = server_dir / name
        if p.is_file():
            return p
    if server_dir.is_dir():
        candidates.extend(sorted(server_dir.glob("client-*.jar"), reverse=True))

    # 2. Standard Minecraft launcher installs (Windows / macOS / Linux)
    mc_roots: List[Path] = []
    if extra_roots:
        mc_roots.extend(extra_roots)
    appdata = os.environ.get("APPDATA")
    if appdata:
        mc_roots.append(Path(appdata) / ".minecraft" / "versions")
    home = Path.home()
    mc_roots.append(home / "Library" / "Application Support" / "minecraft" / "versions")
    mc_roots.append(home / ".minecraft" / "versions")

    for vdir in mc_roots:
        if not vdir.is_dir():
            continue
        for preferred in ("1.21.4", "1.21.5", "1.21.3", "1.21.1", "1.21"):
            p = vdir / preferred / f"{preferred}.jar"
            if p.is_file():
                return p
        for sub in sorted(vdir.iterdir(), reverse=True):
            if sub.is_dir():
                jar = sub / f"{sub.name}.jar"
                if jar.is_file():
                    candidates.append(jar)

    for c in candidates:
        try:
            with zipfile.ZipFile(c) as zf:
                if "assets/minecraft/textures/block/smooth_stone.png" in zf.namelist():
                    return c
        except Exception:
            continue
    return None


# --- Pure-Python PNG Average Color Extractor (zero external deps!) ---

def _paeth(a: int, b: int, c: int) -> int:
    p = a + b - c
    pa = abs(p - a)
    pb = abs(p - b)
    pc = abs(p - c)
    if pa <= pb and pa <= pc:
        return a
    if pb <= pc:
        return b
    return c


def extract_png_average_hex(png_bytes: bytes) -> str:
    """Compute representative #rrggbb color from frame 0 of a Mojang 16x16 (or animated Nx16) PNG."""
    if len(png_bytes) < 33 or png_bytes[:8] != b"\x89PNG\r\n\x1a\n":
        return "#8a8f98"
    pos = 8
    width = height = bit_depth = color_type = 0
    palette: List[Tuple[int, int, int]] = []
    trns: bytes = b""
    idat = bytearray()

    while pos + 8 <= len(png_bytes):
        length, ctype = struct.unpack(">I4s", png_bytes[pos : pos + 8])
        pos += 8
        chunk = png_bytes[pos : pos + length]
        pos += length + 4
        if ctype == b"IHDR" and len(chunk) >= 13:
            width, height, bit_depth, color_type = struct.unpack(">IIBB", chunk[:10])
        elif ctype == b"PLTE":
            palette = [(chunk[i], chunk[i + 1], chunk[i + 2]) for i in range(0, len(chunk) - 2, 3)]
        elif ctype == b"tRNS":
            trns = chunk
        elif ctype == b"IDAT":
            idat.extend(chunk)
        elif ctype == b"IEND":
            break

    if width <= 0 or height <= 0 or bit_depth not in (1, 2, 4, 8):
        return "#8a8f98"

    # Animated vertical texture strips: inspect frame 0 (top width x width square)
    sample_h = min(height, width) if height > width else height
    channels_map = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}
    channels = channels_map.get(color_type)
    if not channels:
        return "#8a8f98"

    bits_per_pixel = channels * bit_depth
    bpp = max(1, (bits_per_pixel + 7) // 8)
    stride = (width * bits_per_pixel + 7) // 8

    try:
        raw = zlib.decompress(bytes(idat))
    except Exception:
        return "#8a8f98"

    if len(raw) < sample_h * (stride + 1):
        return "#8a8f98"

    prev = bytearray(stride)
    r_sum = g_sum = b_sum = count = 0

    for y in range(sample_h):
        row_start = y * (stride + 1)
        ftype = raw[row_start]
        cur = bytearray(raw[row_start + 1 : row_start + 1 + stride])
        if ftype == 1:  # Sub
            for i in range(bpp, stride):
                cur[i] = (cur[i] + cur[i - bpp]) & 0xFF
        elif ftype == 2:  # Up
            for i in range(stride):
                cur[i] = (cur[i] + prev[i]) & 0xFF
        elif ftype == 3:  # Average
            for i in range(stride):
                a = cur[i - bpp] if i >= bpp else 0
                cur[i] = (cur[i] + ((a + prev[i]) >> 1)) & 0xFF
        elif ftype == 4:  # Paeth
            for i in range(stride):
                a = cur[i - bpp] if i >= bpp else 0
                b = prev[i]
                c = prev[i - bpp] if i >= bpp else 0
                cur[i] = (cur[i] + _paeth(a, b, c)) & 0xFF
        prev = cur

        for x in range(width):
            if bit_depth < 8:
                # Sub-byte indexed (color_type=3) or grayscale (color_type=0)
                bit_pos = x * bit_depth
                byte_val = cur[bit_pos >> 3]
                shift = 8 - bit_depth - (bit_pos & 7)
                mask = (1 << bit_depth) - 1
                sample = (byte_val >> shift) & mask
                if color_type == 3:
                    if sample >= len(palette):
                        continue
                    if sample < len(trns) and trns[sample] < 40:
                        continue
                    r, g, b = palette[sample]
                else:
                    v = (sample * 255) // mask
                    r = g = b = v
            else:
                o = x * bpp
                if color_type == 6:  # RGBA
                    r, g, b, a = cur[o], cur[o + 1], cur[o + 2], cur[o + 3]
                    if a < 40:
                        continue
                elif color_type == 2:  # RGB
                    r, g, b = cur[o], cur[o + 1], cur[o + 2]
                elif color_type == 3:  # Indexed
                    idx = cur[o]
                    if idx >= len(palette):
                        continue
                    if idx < len(trns) and trns[idx] < 40:
                        continue
                    r, g, b = palette[idx]
                elif color_type == 4:  # Gray + Alpha
                    v, a = cur[o], cur[o + 1]
                    if a < 40:
                        continue
                    r = g = b = v
                else:  # Gray
                    r = g = b = cur[o]
            r_sum += r
            g_sum += g
            b_sum += b
            count += 1

    if count == 0:
        return "#8a8f98"
    return f"#{r_sum // count:02x}{g_sum // count:02x}{b_sum // count:02x}"


# --- Block Classification & Model Texture Resolution ---

REDSTONE_IDS = {
    "redstone_wire", "redstone_torch", "redstone_wall_torch", "repeater", "comparator",
    "observer", "piston", "sticky_piston", "piston_head", "moving_piston",
    "redstone_lamp", "redstone_block", "target", "lever", "hopper", "dropper",
    "dispenser", "crafter", "lectern", "note_block", "daylight_detector",
    "sculk_sensor", "calibrated_sculk_sensor", "slime_block", "honey_block",
    "tnt", "tripwire", "tripwire_hook", "trapped_chest", "jukebox", "lightning_rod",
    "rail", "powered_rail", "detector_rail", "activator_rail", "iron_door", "iron_trapdoor",
    "heavy_weighted_pressure_plate", "light_weighted_pressure_plate",
}

FUNCTIONAL_IDS = {
    "crafting_table", "furnace", "blast_furnace", "smoker", "barrel", "chest",
    "ender_chest", "shulker_box", "anvil", "chipped_anvil", "damaged_anvil",
    "enchanting_table", "brewing_stand", "beacon", "bell", "bookshelf", "chiseled_bookshelf",
    "cartography_table", "fletching_table", "smithing_table", "loom", "grindstone",
    "stonecutter", "composter", "cauldron", "water_cauldron", "lava_cauldron", "powder_snow_cauldron",
    "campfire", "soul_campfire", "lantern", "soul_lantern", "torch", "soul_torch",
    "end_rod", "chain", "ladder", "scaffolding", "beehive", "bee_nest", "lodestone",
    "respawn_anchor", "conduit", "spawner", "trial_spawner", "vault", "decorated_pot",
    "command_block", "repeating_command_block", "chain_command_block", "structure_block", "jigsaw",
}

COLOR_PREFIXES = (
    "white_", "orange_", "magenta_", "light_blue_", "yellow_", "lime_", "pink_", "gray_",
    "light_gray_", "cyan_", "purple_", "blue_", "brown_", "green_", "red_", "black_",
)

NATURAL_HINTS = (
    "dirt", "grass", "podzol", "mycelium", "sand", "gravel", "clay", "mud", "moss",
    "leaves", "sapling", "log", "wood", "stem", "hyphae", "flower", "tulip", "orchid",
    "poppy", "dandelion", "daisy", "fern", "vine", "kelp", "seagrass", "coral", "mushroom",
    "wart", "azalea", "dripstone", "amethyst", "ore", "sculk", "snow", "ice", "water", "lava",
    "cactus", "sugar_cane", "bamboo", "pumpkin", "melon", "hay", "sponge", "netherrack",
    "nylium", "soul_soil", "basalt", "obsidian", "bedrock", "end_stone", "shroomlight",
    "glow_lichen", "berry", "wheat", "carrot", "potato", "beetroot", "cocoa", "lily_pad",
    "frogspawn", "mangrove_roots", "pitcher", "torchflower", "eyeblossom", "pale_hanging",
    "creaking", "resin", "calcite", "tuff", "magma", "bone_block", "honeycomb", "ochre", "verdant", "pearlescent",
)

GRASS_TINT_BLOCKS = {
    "grass_block", "short_grass", "tall_grass", "fern", "large_fern", "sugar_cane",
    "potted_fern", "bush",
}
FOLIAGE_TINT_BLOCKS = {
    "oak_leaves", "jungle_leaves", "acacia_leaves", "dark_oak_leaves", "mangrove_leaves",
    "vine", "lily_pad", "spruce_leaves", "birch_leaves",
}
WATER_TINT_BLOCKS = {"water", "bubble_column", "water_cauldron"}

SHULKER_COLORS = {
    "shulker_box": "#976997",
    "white_shulker_box": "#d9dfdf",
    "orange_shulker_box": "#ec6d0e",
    "magenta_shulker_box": "#b039a2",
    "light_blue_shulker_box": "#33a5d2",
    "yellow_shulker_box": "#f4c021",
    "lime_shulker_box": "#65af17",
    "pink_shulker_box": "#e57b9f",
    "gray_shulker_box": "#3a3e42",
    "light_gray_shulker_box": "#7d7d74",
    "cyan_shulker_box": "#167b89",
    "purple_shulker_box": "#6c21a0",
    "blue_shulker_box": "#2d2f90",
    "brown_shulker_box": "#6c4324",
    "green_shulker_box": "#50671d",
    "red_shulker_box": "#8f211e",
    "black_shulker_box": "#1b1b20",
}


def humanize_block_name(bid: str) -> str:
    return " ".join(w.capitalize() for w in bid.split("_"))


def classify_category(bid: str) -> str:
    if (
        bid in REDSTONE_IDS
        or "copper_bulb" in bid
        or bid.endswith("_button")
        or bid.endswith("_pressure_plate")
        or bid.endswith("_door")
        or bid.endswith("_trapdoor")
        or bid.endswith("_fence_gate")
        or bid.endswith("_rail")
        or "redstone" in bid
    ):
        return "redstone"
    if (
        bid in FUNCTIONAL_IDS
        or bid.endswith("_shulker_box")
        or bid.endswith("_bed")
        or bid.endswith("_candle")
        or bid.endswith("_sign")
        or bid.endswith("_banner")
        or bid.endswith("_head")
        or bid.endswith("_skull")
        or bid.startswith("potted_")
        or bid.endswith("_lantern")
        or bid.endswith("_torch")
    ):
        return "functional"
    if bid.startswith(COLOR_PREFIXES) or bid.endswith("_terracotta") or bid.endswith("_concrete") or bid.endswith("_concrete_powder") or bid.endswith("_wool") or bid.endswith("_carpet") or bid.endswith("_stained_glass") or bid.endswith("_stained_glass_pane"):
        return "colored"
    if any(h in bid for h in NATURAL_HINTS) and not any(
        b in bid for b in ("planks", "stairs", "slab", "fence", "wall", "bricks", "pillar", "chiseled", "polished", "smooth", "cut_", "mosaic")
    ):
        return "natural"
    return "building"


def classify_shape(bid: str, parent_chain: List[str]) -> str:
    if bid in ("redstone_wire",):
        return "dust"
    if bid in ("repeater", "comparator"):
        return "diode"
    if bid in ("piston", "sticky_piston"):
        return "piston"
    if bid in ("piston_head", "moving_piston"):
        return "piston_head"
    if bid == "lever":
        return "lever"
    if bid == "hopper":
        return "hopper"
    if bid == "lectern":
        return "lectern"
    if bid == "composter":
        return "composter"
    if bid in ("cauldron", "water_cauldron", "lava_cauldron", "powder_snow_cauldron"):
        return "cauldron"
    if bid in ("sculk_sensor", "calibrated_sculk_sensor"):
        return "sculk"
    if bid == "daylight_detector":
        return "daylight_detector"
    if bid == "beacon":
        return "beacon"
    if bid == "nether_portal":
        return "nether_portal"
    if bid in ("end_portal", "end_gateway"):
        return "end_portal"
    if bid == "decorated_pot":
        return "decorated_pot"
    if bid == "scaffolding":
        return "scaffolding"
    if bid in ("chest", "trapped_chest", "ender_chest"):
        return "chest"
    if bid == "shulker_box" or bid.endswith("_shulker_box"):
        return "shulker"
    if bid in ("water", "lava", "bubble_column"):
        return "fluid"
    if bid in ("anvil", "chipped_anvil", "damaged_anvil"):
        return "anvil"
    if bid.endswith("_slab"):
        return "slab"
    if bid.endswith("_stairs"):
        return "stairs"
    if bid.endswith("_fence"):
        return "fence"
    if bid.endswith("_wall"):
        return "wall"
    if bid.endswith("_pane") or bid == "iron_bars":
        return "pane"
    if bid.endswith("_carpet") or bid in ("moss_carpet", "pale_moss_carpet"):
        return "carpet"
    if bid == "snow":
        return "snow_layer"
    if bid.endswith("_button"):
        return "button"
    if bid.endswith("_pressure_plate"):
        return "plate"
    if bid.endswith("_door"):
        return "door"
    if bid.endswith("_trapdoor"):
        return "trapdoor"
    if bid.endswith("_fence_gate"):
        return "gate"
    if bid.endswith("_rail") or bid == "rail":
        return "rail"
    if bid.endswith("_torch") or bid == "torch":
        return "torch"
    if bid in ("lantern", "soul_lantern"):
        return "lantern"
    if bid == "chain":
        return "chain"
    if bid in ("end_rod", "lightning_rod", "bamboo"):
        return "rod"
    if bid in ("enchanting_table",):
        return "enchanting_table"
    if bid == "stonecutter":
        return "stonecutter"
    if bid == "end_portal_frame":
        return "end_portal_frame"
    if bid == "sculk_shrieker":
        return "sculk_shrieker"
    if bid in ("farmland", "dirt_path"):
        return "short_cube"
    if bid == "cactus":
        return "cactus"
    if bid == "brewing_stand":
        return "brewing_stand"
    if bid == "grindstone":
        return "grindstone"
    if bid == "bell":
        return "bell"
    if bid in ("heavy_core", "conduit"):
        return "skull"
    if bid in ("dragon_egg", "turtle_egg", "sea_pickle", "cocoa", "sniffer_egg"):
        return "egg"
    if bid in ("azalea", "flowering_azalea"):
        return "azalea"
    if bid in ("big_dripleaf", "big_dripleaf_stem"):
        return "big_dripleaf"
    if bid.endswith("_candle") or bid == "candle":
        return "candle"
    if bid.endswith("_bed"):
        return "bed"
    if bid.endswith("_sign") or bid.endswith("_banner"):
        return "sign"
    if bid.startswith("potted_") or bid == "flower_pot":
        return "pot"
    if bid.endswith("_head") or bid.endswith("_skull"):
        return "skull"
    if bid == "cake" or bid.endswith("_cake"):
        return "cake"
    if bid in ("campfire", "soul_campfire"):
        return "camp"
    if bid in ("tripwire", "tripwire_hook", "ladder", "vine", "glow_lichen", "sculk_vein", "lily_pad", "rail", "frogspawn", "resin_clump"):
        return "carpet"
    # Check parent chain for cross / tinted_cross / crop / coral / flower models!
    for p in parent_chain:
        if any(k in p for k in ("cross", "crop", "flower", "coral_fan", "coral_wall_fan", "stem_growth", "stem_fruit", "azalea", "pointing_dripstone", "pointed_dripstone")):
            return "cross"
    if any(bid.endswith(s) for s in ("_sapling", "_tulip", "_bush", "_fern", "_grass", "_coral", "_coral_fan", "_coral_wall_fan", "_fungus", "_roots", "_sprouts", "_vines", "_vines_plant")):
        return "cross"
    if bid in ("poppy", "dandelion", "blue_orchid", "allium", "azure_bluet", "oxeye_daisy", "cornflower", "lily_of_the_valley", "wither_rose", "torchflower", "open_eyeblossom", "closed_eyeblossom", "sunflower", "lilac", "peony", "pitcher_plant", "pitcher_crop", "dead_bush", "seagrass", "tall_seagrass", "kelp", "kelp_plant", "cobweb", "sugar_cane", "brown_mushroom", "red_mushroom", "crimson_fungus", "warped_fungus", "nether_sprouts", "sweet_berry_bush", "wheat", "carrots", "potatoes", "beetroots", "nether_wart", "crimson_roots", "warped_roots", "attached_melon_stem", "attached_pumpkin_stem", "mangrove_propagule", "pointed_dripstone", "spore_blossom", "small_dripleaf"):
        return "cross"
    return "cube"


def is_translucent_block(bid: str, shape: str) -> bool:
    if shape in ("cross", "pane", "torch", "lantern", "chain", "rod", "rail", "door", "trapdoor", "candle", "pot", "brewing_stand", "azalea", "big_dripleaf", "scaffolding", "beacon", "nether_portal"):
        return True
    if (
        "glass" in bid
        or bid.endswith("_leaves")
        or bid in ("ice", "frosted_ice", "slime_block", "honey_block", "water", "nether_portal", "spawner", "trial_spawner", "vault", "cobweb", "barrier", "beacon", "scaffolding", "copper_grate", "frogspawn", "resin_clump", "glow_lichen", "sculk_vein", "vine", "ladder", "lily_pad", "tripwire")
        or "copper_grate" in bid
    ):
        return True
    return False


def _strip_mc_block(tex: str) -> str:
    s = tex.strip()
    if s.startswith("minecraft:"):
        s = s[len("minecraft:"):]
    if s.startswith("block/"):
        s = s[len("block/"):]
    return s


def _pick_default_model_info(bs_data: Dict[str, Any], bid: str = "") -> Tuple[Optional[str], int]:
    if "variants" in bs_data and isinstance(bs_data["variants"], dict):
        variants = bs_data["variants"]
        # Prefer unlit/default/bottom/north/y-axis variants for clean preview defaults
        preferred_keys = [
            "",
            "axis=y",
            "lit=false",
            "lit=false,powered=false",
            "facing=north,lit=false",
            "facing=north,honey_level=0",
            "facing=north,ominous=false,vault_state=active",
            "facing=north,triggered=false",
            "orientation=north_up,triggered=false",
            "facing=up,open=false",
            "facing=north,open=false",
            "facing=north",
            "facing=north,half=bottom,shape=straight",
            "type=bottom",
            "type=top",
            "snowy=false",
            "hanging=false",
            "level=0",
            "age=0" if bid == "frosted_ice" else "age=7",
            "age=3",
            "age=0",
            "layers=1",
            "open=false",
        ]
        chosen = None
        for k in preferred_keys:
            if k in variants:
                chosen = variants[k]
                break
        if chosen is None and variants:
            # Prefer a facing=north unlit/unpowered variant when available
            for k, v in variants.items():
                if "facing=north" in k and "powered=true" not in k and "lit=true" not in k and "open=true" not in k:
                    chosen = v
                    break
            if chosen is None:
                for k, v in variants.items():
                    if "powered=true" not in k and "lit=true" not in k and "open=true" not in k:
                        chosen = v
                        break
            if chosen is None:
                chosen = next(iter(variants.values()))
        if isinstance(chosen, list) and chosen:
            chosen = chosen[0]
        if isinstance(chosen, dict) and "model" in chosen:
            return str(chosen["model"]), int(chosen.get("y", 0) or 0) % 360

    if "multipart" in bs_data and isinstance(bs_data["multipart"], list):
        for part in bs_data["multipart"]:
            app = part.get("apply")
            if isinstance(app, list) and app:
                app = app[0]
            if isinstance(app, dict) and "model" in app:
                return str(app["model"]), int(app.get("y", 0) or 0) % 360
    return None, 0


def _pick_default_model(bs_data: Dict[str, Any]) -> Optional[str]:
    m, _ = _pick_default_model_info(bs_data)
    return m


class MinecraftAssetProvider:
    """In-memory jar-backed Minecraft 1.21.4 official asset & catalog provider."""

    def __init__(self, jar_path: Optional[Path] = None):
        self.jar_path: Optional[Path] = jar_path or find_minecraft_client_jar()
        self._catalog: Optional[Dict[str, Any]] = None
        self._tex_names_block: set[str] = set()
        self._tex_names_item: set[str] = set()
        self._zip_lock = threading.Lock()
        self._zf: Optional[zipfile.ZipFile] = None
        self._png_cache: Dict[str, Optional[bytes]] = {}
        if self.jar_path and self.jar_path.is_file():
            try:
                self._zf = zipfile.ZipFile(self.jar_path)
                for n in self._zf.namelist():
                    if n.startswith("assets/minecraft/textures/block/") and n.endswith(".png"):
                        self._tex_names_block.add(n[len("assets/minecraft/textures/block/") : -4])
                    elif n.startswith("assets/minecraft/textures/item/") and n.endswith(".png"):
                        self._tex_names_item.add(n[len("assets/minecraft/textures/item/") : -4])
            except Exception:
                self.jar_path = None
                self._zf = None

    @property
    def available(self) -> bool:
        return self.jar_path is not None and self.jar_path.is_file()

    def info(self) -> Dict[str, Any]:
        cat = self.get_catalog() if self.available else None
        return {
            "available": self.available,
            "version": "1.21.4" if self.available else None,
            "jar_name": self.jar_path.name if self.jar_path else None,
            "block_textures": len(self._tex_names_block),
            "item_textures": len(self._tex_names_item),
            "block_count": len(cat["blocks"]) if cat else 0,
        }

    def read_texture_png(self, category: str, rel_name: str) -> Optional[bytes]:
        if not self.available or not self.jar_path:
            return None
        clean = rel_name.strip().lstrip("/").replace("\\", "/")
        if ".." in clean or not re.fullmatch(r"[a-z0-9_./-]+", clean):
            return None
        if not clean.endswith(".png"):
            clean += ".png"
        if category == "block":
            entry = f"assets/minecraft/textures/block/{clean}"
        elif category == "item":
            entry = f"assets/minecraft/textures/item/{clean}"
        elif category == "entity":
            entry = f"assets/minecraft/textures/entity/{clean}"
        else:
            return None
        if entry in self._png_cache:
            return self._png_cache[entry]
        try:
            with self._zip_lock:
                if self._zf is None:
                    self._zf = zipfile.ZipFile(self.jar_path)
                data = self._zf.read(entry)
            self._png_cache[entry] = data
            return data
        except KeyError:
            self._png_cache[entry] = None
            return None
        except Exception:
            return None

    def get_catalog(self) -> Dict[str, Any]:
        if self._catalog is not None:
            return self._catalog
        if not self.available or not self.jar_path:
            return {"version": "1.21.4", "count": 0, "blocks": []}
        self._catalog = build_catalog_from_jar(self.jar_path)
        return self._catalog


def build_catalog_from_jar(jar_path: Path) -> Dict[str, Any]:
    """Parse all 1,097 blockstates & 2,213 block models in Mojang's client jar into a compact catalog."""
    with zipfile.ZipFile(jar_path) as zf:
        names = set(zf.namelist())
        bs_files = sorted(
            n for n in names if n.startswith("assets/minecraft/blockstates/") and n.endswith(".json")
        )

        # Cache parsed model JSONs
        model_cache: Dict[str, Dict[str, Any]] = {}

        def load_model(model_ref: str) -> Dict[str, Any]:
            m = model_ref.strip()
            if m.startswith("minecraft:"):
                m = m[len("minecraft:"):]
            if m in model_cache:
                return model_cache[m]
            path = f"assets/minecraft/models/{m}.json"
            if path not in names:
                model_cache[m] = {}
                return {}
            try:
                data = json.loads(zf.read(path).decode("utf-8"))
            except Exception:
                data = {}
            model_cache[m] = data
            return data

        def resolve_model(model_ref: str) -> Tuple[Dict[str, str], List[str], Dict[str, str]]:
            textures: Dict[str, str] = {}
            parents: List[str] = []
            chain: List[Dict[str, Any]] = []
            cur = model_ref
            seen = set()
            while cur and cur not in seen:
                seen.add(cur)
                d = load_model(cur)
                if not d:
                    break
                chain.append(d)
                p = d.get("parent")
                if p:
                    parents.append(str(p))
                    cur = str(p)
                else:
                    break
            # Apply parent -> child so child overrides parent
            elements = None
            for d in reversed(chain):
                tmap = d.get("textures")
                if isinstance(tmap, dict):
                    for k, v in tmap.items():
                        textures[k] = str(v)
                if "elements" in d:
                    elements = d["elements"]

            def deref(val: str) -> str:
                for _ in range(8):
                    if val.startswith("#") and val[1:] in textures:
                        val = textures[val[1:]]
                    else:
                        break
                return "" if val.startswith("#") else _strip_mc_block(val)

            resolved: Dict[str, str] = {}
            for k, v in textures.items():
                dv = deref(v)
                if dv:
                    resolved[k] = dv

            elem_faces: Dict[str, str] = {}
            if isinstance(elements, list):
                for el in elements:
                    if isinstance(el, dict) and el.get("from") == [0, 0, 0] and el.get("to") == [16, 16, 16]:
                        fdict = el.get("faces")
                        if isinstance(fdict, dict):
                            for fn, fd in fdict.items():
                                if isinstance(fd, dict) and "texture" in fd:
                                    dv = deref(str(fd["texture"]))
                                    if dv:
                                        elem_faces[fn] = dv
                        break
            return resolved, parents, elem_faces

        # Average color cache per texture name
        color_cache: Dict[str, str] = {}

        def tex_color(tname: str) -> str:
            if not tname:
                return "#8a8f98"
            if tname in color_cache:
                return color_cache[tname]
            path = f"assets/minecraft/textures/block/{tname}.png"
            if path in names:
                hx = extract_png_average_hex(zf.read(path))
            else:
                hx = "#8a8f98"
            color_cache[tname] = hx
            return hx

        def tex_exists(tname: str) -> bool:
            return bool(tname) and f"assets/minecraft/textures/block/{tname}.png" in names

        blocks_out: List[Dict[str, Any]] = []

        for bs_path in bs_files:
            bid = bs_path[len("assets/minecraft/blockstates/") : -5]
            if bid in ("air", "cave_air", "void_air", "moving_piston", "piston_head", "light", "structure_void", "fire", "soul_fire", "bubble_column"):
                continue
            try:
                bs_data = json.loads(zf.read(bs_path).decode("utf-8"))
            except Exception:
                continue

            model_ref, _yrot = _pick_default_model_info(bs_data, bid)
            texs: Dict[str, str] = {}
            parents: List[str] = []
            elem_faces: Dict[str, str] = {}
            if model_ref:
                texs, parents, elem_faces = resolve_model(model_ref)

            shape = classify_shape(bid, parents)
            cat = classify_category(bid)
            trans = is_translucent_block(bid, shape)

            # Pick fallback primary texture if model only provides particle or special keys
            fallback = (
                texs.get("all")
                or texs.get("texture")
                or texs.get("cross")
                or texs.get("plant")
                or texs.get("crop")
                or texs.get("side")
                or texs.get("wall")
                or texs.get("pane")
                or texs.get("wool")
                or texs.get("pattern")
                or texs.get("top")
                or texs.get("front")
                or texs.get("north")
                or texs.get("particle")
                or (bid if tex_exists(bid) else "")
            )
            # Prefer exact full-cube element face assignments when available (fixes observer down, etc.)
            up = elem_faces.get("up") or texs.get("up") or texs.get("top") or texs.get("end") or texs.get("cap") or fallback
            down = elem_faces.get("down") or texs.get("down") or texs.get("bottom") or texs.get("end") or up or fallback
            side = texs.get("side") or texs.get("wall") or texs.get("north") or texs.get("front") or fallback
            front = texs.get("front") or texs.get("north") or side
            north = elem_faces.get("north") or texs.get("north") or front or side
            south = elem_faces.get("south") or texs.get("south") or side
            east = elem_faces.get("east") or texs.get("east") or side
            west = elem_faces.get("west") or texs.get("west") or side

            # Special visual overrides for crisp authentic textures
            if bid == "grass_block":
                up, down, north, south, east, west = "grass_block_top", "dirt", "grass_block_side", "grass_block_side", "grass_block_side", "grass_block_side"
            elif bid == "chiseled_bookshelf":
                # Multipart front face sits on north (-Z); sides are plain chiseled wood, top/bottom are concentric top
                up = down = "chiseled_bookshelf_top"
                east = west = south = "chiseled_bookshelf_side"
                north = "chiseled_bookshelf_empty"
            elif bid == "farmland":
                up = "farmland"
                down = east = west = south = north = "dirt"
            elif bid == "honey_block":
                up, down = "honey_block_top", "honey_block_bottom"
                east = west = south = north = "honey_block_side"
            elif bid == "piston":
                up, down = "piston_top", "piston_bottom"
                east = west = south = north = "piston_side"
            elif bid == "sticky_piston":
                up, down = "piston_top_sticky", "piston_bottom"
                east = west = south = north = "piston_side"
            elif bid == "water":
                up = down = north = south = east = west = "water_still"
            elif bid == "lava":
                up = down = north = south = east = west = "lava_still"
            elif bid == "barrier":
                up = down = north = south = east = west = ""
            elif bid.endswith("_wall_torch"):
                base_t = bid.replace("_wall_torch", "_torch")
                if tex_exists(base_t):
                    up = down = north = south = east = west = base_t
            elif bid == "wall_torch":
                up = down = north = south = east = west = "torch"
            elif bid == "redstone_wall_torch":
                up = down = north = south = east = west = "redstone_torch"

            # Verify resolved texture names exist in block textures (otherwise fallback to any valid one in texs)
            def valid_or(t: str, alt: str) -> str:
                if tex_exists(t):
                    return t
                if tex_exists(alt):
                    return alt
                for tv in texs.values():
                    if tex_exists(tv):
                        return tv
                return bid if tex_exists(bid) else ""

            up = valid_or(up, fallback)
            down = valid_or(down, up)
            east = valid_or(east, side)
            west = valid_or(west, side)
            south = valid_or(south, side)
            north = valid_or(north, front)

            # Compact face representation:
            # - string if all 6 identical
            # - [up, down, side] if 4 horizontal sides identical
            # - [east, west, up, down, south, north] otherwise
            if up == down == east == west == south == north:
                faces: Any = up
            elif east == west == south == north:
                faces = [up, down, east]
            else:
                faces = [east, west, up, down, south, north]

            # Representative color
            if bid in SHULKER_COLORS:
                color = SHULKER_COLORS[bid]
            elif bid in ("chest", "trapped_chest"):
                color = "#9b6d34"
            elif bid == "ender_chest":
                color = "#223438"
            elif bid == "water":
                color = "#3f76e4"
            else:
                primary_tex = up if bid in ("grass_block", "podzol", "mycelium") else (north or up)
                color = tex_color(primary_tex)
                # Apply authentic biome tint to fallback hex too
                if bid in GRASS_TINT_BLOCKS:
                    color = "#79c05a"
                elif bid in FOLIAGE_TINT_BLOCKS:
                    color = "#59ae30" if "birch" not in bid and "spruce" not in bid else ("#619961" if "spruce" in bid else "#80a755")

            entry: Dict[str, Any] = {
                "id": bid,
                "name": humanize_block_name(bid),
                "cat": cat,
                "shape": shape,
                "f": faces,
                "c": color,
            }
            if trans:
                entry["tr"] = 1
            if bid in GRASS_TINT_BLOCKS:
                entry["t"] = "grass"
            elif bid in FOLIAGE_TINT_BLOCKS:
                entry["t"] = "foliage"
            elif bid in WATER_TINT_BLOCKS:
                entry["t"] = "water"
            elif bid == "redstone_wire":
                entry["t"] = "redstone"

            blocks_out.append(entry)

    return {
        "version": "1.21.4",
        "count": len(blocks_out),
        "blocks": blocks_out,
    }


def write_static_catalog(out_path: Path, jar_path: Optional[Path] = None) -> Dict[str, Any]:
    """Generate MIT-clean metadata-only catalog JSON (NO Mojang image data) for offline Studio support."""
    provider = MinecraftAssetProvider(jar_path=jar_path)
    if not provider.available:
        raise FileNotFoundError("No local Minecraft 1.21.4 client jar found to build mc_catalog.json")
    cat = provider.get_catalog()
    out_path.write_text(json.dumps(cat, separators=(",", ":")), encoding="utf-8")
    return cat
