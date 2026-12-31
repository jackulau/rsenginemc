"""Top-level convenience CLI shim forwarding directly to `rsforge.cli:main`."""

from __future__ import annotations

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent
if str(ROOT / "python") not in sys.path:
    sys.path.insert(0, str(ROOT / "python"))

from rsforge.cli import main

if __name__ == "__main__":
    main()
