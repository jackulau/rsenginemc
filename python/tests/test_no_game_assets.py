"""The repository must not contain, link to or stream Minecraft's own art."""

import re
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

# Pictures and video made from this project's own renders. Add a file here only after looking at it.
OWN_MEDIA = {
    "media/demo_studio_showcase.gif",
    "media/demo_studio_showcase.mp4",
    "media/mujoco_cartpole.png",
    "media/mujoco_minecraft_xor.png",
    "media/studio_block_browser.png",
    "media/studio_build_to_code.png",
    "media/studio_causal_trace.png",
    "media/studio_compactor_versions.png",
    "media/studio_impulsesv_sorter.png",
    "media/studio_minecraft_gatehouse.png",
}
MEDIA = re.compile(r"\.(png|jpe?g|gif|webp|bmp|ico|tga|mp4|webm|mov|ogg|mp3|wav|ttf|otf|woff2?|jar|zip|mcpack|mcworld|mca)$", re.I)
TEXT = re.compile(r"\.(js|mjs|html|css|py|rs|json|md|yml|toml)$")
# Hosts that serve game files, and pictures pasted into source as text.
FORBIDDEN = re.compile(
    r"mcasset\.|minecraft-assets@|InventivetalentDev|resources\.download\.minecraft\.net|textures\.minecraft\.net"
    r"|data:(?:image|audio|font)/[a-z0-9.+-]+;base64,[A-Za-z0-9+/]{200}",
    re.I,
)


class TestNoGameAssets(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        out = subprocess.run(["git", "ls-files"], cwd=ROOT, capture_output=True, text=True, check=True).stdout
        cls.files = [f for f in out.splitlines() if (ROOT / f).is_file()]

    def test_only_our_own_media_is_tracked(self) -> None:
        self.assertEqual([f for f in self.files if MEDIA.search(f) and f not in OWN_MEDIA], [])

    def test_no_source_links_to_or_embeds_game_art(self) -> None:
        me = Path(__file__).resolve()
        hits = []
        for f in self.files:
            path = ROOT / f
            if TEXT.search(f) and path.resolve() != me:
                m = FORBIDDEN.search(path.read_text(encoding="utf-8"))
                if m:
                    hits.append((f, m.group(0)[:60]))
        self.assertEqual(hits, [])

    def test_studio_draws_its_own_textures(self) -> None:
        src = (ROOT / "studio" / "textures.js").read_text(encoding="utf-8")
        self.assertIn("from './pixelart.js'", src)
        self.assertEqual(re.findall(r"https?://[^\s'\"`)]+", src), [])
        self.assertEqual(re.findall(r"fetch\(([^)]*)\)", src), ["'./mc_catalog.json'"])


if __name__ == "__main__":
    unittest.main()
