"""Make the static Craneye Sans weights from the Zalando Sans variable font.

The SIL OFL lets a modified version ship as long as it does not use the font's Reserved Font
Name ("Zalando"), so each instance gets its own family name. Copyright and licence records are
kept. Run with fontTools 4.x:

    python3 tools/craneye-fonts/instance.py assets/fonts/zalando-sans/ZalandoSans[wdth,wght].ttf assets/fonts/craneye-sans
"""

import pathlib
import sys

from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

WEIGHTS = {600: "SemiBold", 700: "Bold"}
# Name records that carry the family or full name. Everything else in the name table that is
# not copyright (0), trademark (7), manufacturer/designer/URLs (8-12) or licence (13, 14) is
# dropped, so no record keeps the reserved name as a font name.
KEEP = {0, 7, 8, 9, 10, 11, 12, 13, 14}


def main(source: str, out_dir: str) -> None:
    out = pathlib.Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)
    for weight, style in WEIGHTS.items():
        font = instancer.instantiateVariableFont(TTFont(source), {"wght": weight, "wdth": 100}, updateFontNames=False)
        family = f"Craneye Sans {style}"
        postscript = f"CraneyeSans-{style}"
        name = font["name"]
        name.names = [r for r in name.names if r.nameID in KEEP]
        for name_id, value in {1: family, 2: "Regular", 3: f"1.800;CRNY;{postscript}", 4: family, 5: "Version 1.800", 6: postscript}.items():
            name.setName(value, name_id, 3, 1, 0x409)
        # STAT names the variable font's axes through records dropped above.
        if "STAT" in font:
            del font["STAT"]
        font["OS/2"].usWeightClass = weight
        font.save(out / f"{postscript}.ttf")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
