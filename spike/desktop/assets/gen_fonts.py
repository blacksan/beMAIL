"""Static Outfit weights from the variable font (needs fontTools).

GPUI's Linux text system draws a variable font at its default weight only.
"""
import pathlib
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

HERE = pathlib.Path(__file__).resolve().parent
SOURCE = HERE.parents[2] / "design" / "fonts" / "outfit_variable.ttf"

for weight, style in [(400, "Regular"), (500, "Medium"), (600, "SemiBold")]:
    font = instantiateVariableFont(TTFont(SOURCE), {"wght": weight})
    font["OS/2"].usWeightClass = weight
    names = font["name"]
    for record in list(names.names):
        if record.nameID in (1, 2, 4, 6, 16, 17):
            names.removeNames(nameID=record.nameID)
    for name_id, value in [(1, "Outfit"), (2, style), (4, f"Outfit {style}"), (6, f"Outfit-{style}")]:
        names.setName(value, name_id, 3, 1, 0x409)
    font.save(HERE / "fonts" / f"Outfit-{style}.ttf")
