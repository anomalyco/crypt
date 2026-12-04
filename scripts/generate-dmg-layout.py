# /// script
# dependencies = ["ds-store==1.3.1", "mac-alias==2.2.2"]
# ///
"""Regenerate the checked-in Finder layout with: uv run scripts/generate-dmg-layout.py"""

from pathlib import Path

from ds_store import DSStore


layout = Path(__file__).resolve().parents[1] / ".github/release/macos-dmg-layout.dsstore"
with DSStore.open(str(layout), "w+") as store:
    root = store["."]
    root["vSrn"] = ("long", 1)
    root["icvl"] = ("type", b"icnv")
    root["bwsp"] = {
        "WindowBounds": "{{200, 120}, {540, 380}}",
        "ShowToolbar": False,
        "ShowSidebar": False,
        "ContainerShowSidebar": False,
        "ShowStatusBar": False,
        "ShowPathbar": False,
        "ShowTabView": False,
        "PreviewPaneVisibility": False,
    }
    # Finder falls back to its default icon size for incomplete icon-view settings.
    root["icvp"] = {
        "viewOptionsVersion": 1,
        "arrangeBy": "none",
        "backgroundType": 0,
        "backgroundColorRed": 1.0,
        "backgroundColorGreen": 1.0,
        "backgroundColorBlue": 1.0,
        "gridOffsetX": 0.0,
        "gridOffsetY": 0.0,
        "gridSpacing": 100.0,
        "scrollPositionX": 0.0,
        "scrollPositionY": 0.0,
        "iconSize": 112.0,
        "textSize": 14.0,
        "labelOnBottom": True,
        "showIconPreview": True,
        "showItemInfo": False,
    }
    store["Crypt.app"]["Iloc"] = (138, 164)
    store["Applications"]["Iloc"] = (402, 164)
