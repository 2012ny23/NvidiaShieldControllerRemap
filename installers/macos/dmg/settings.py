# dmgbuild settings for the NvidiaShieldControllerRemap disk image (scripts/build-macos-dmg.sh).
# Run as: dmgbuild -s settings.py -D stage=<dir> -D art=<dir> "NvidiaShieldControllerRemap" out.dmg
# `defines` is provided by dmgbuild.
import os.path

stage = defines["stage"]  # noqa: F821 - holds the three items below
art = defines["art"]  # noqa: F821 - background.png, background@2x.png, VolumeIcon.icns

INSTALL = "Install NvidiaShieldControllerRemap.pkg"
README = "Read Me.html"
UNINSTALL = "Uninstall NvidiaShieldControllerRemap.app"

format = "UDZO"
filesystem = "HFS+"
files = [os.path.join(stage, name) for name in (INSTALL, README, UNINSTALL)]
symlinks = {}
# Not the .app: hiding its extension adds Finder info that breaks its code signature.
hide_extensions = [INSTALL, README]
icon = os.path.join(art, "VolumeIcon.icns")
background = os.path.join(art, "background.png")  # background@2x.png is picked up too

window_rect = ((200, 140), (660, 400))
default_view = "icon-view"
show_status_bar = False
show_tab_view = False
show_toolbar = False
show_pathbar = False
show_sidebar = False
show_icon_preview = False
arrange_by = None
label_pos = "bottom"
text_size = 13
icon_size = 80
icon_locations = {
    INSTALL: (150, 190),
    README: (330, 190),
    UNINSTALL: (510, 190),
}
