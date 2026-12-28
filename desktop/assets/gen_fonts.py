"""Static Outfit faces from the variable font (needs fontTools).

GPUI's Linux text system draws a variable font at its default weight only. Outfit has no
italic, so the italic faces here are the upright ones slanted; the compose editor needs them.
"""
import pathlib

from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

HERE = pathlib.Path(__file__).resolve().parent
SOURCE = HERE.parents[1] / "design" / "fonts" / "outfit_variable.ttf"
SLANT = 0.19  # about 11 degrees

FACES = [(400, "Regular", False), (500, "Medium", False), (600, "SemiBold", False),
         (700, "Bold", False), (400, "Italic", True), (700, "BoldItalic", True)]

for weight, style, italic in FACES:
    font = instantiateVariableFont(TTFont(SOURCE), {"wght": weight})
    font["OS/2"].usWeightClass = weight
    if italic:
        glyphs = font.getGlyphSet()
        slanted = {}
        for name in font.getGlyphOrder():
            recording = DecomposingRecordingPen(glyphs)
            glyphs[name].draw(recording)
            pen = TTGlyphPen(None)
            recording.replay(TransformPen(pen, (1, 0, SLANT, 1, -60, 0)))
            slanted[name] = pen.glyph()
        for name, glyph in slanted.items():
            font["glyf"][name] = glyph
            glyph.recalcBounds(font["glyf"])
            advance, _ = font["hmtx"][name]
            font["hmtx"][name] = (advance, getattr(glyph, "xMin", 0))
        font["post"].italicAngle = -11.0
    selection = font["OS/2"].fsSelection & ~0b1100001
    selection |= (1 if italic else 0) | (32 if weight == 700 else 0) | (64 if weight == 400 and not italic else 0)
    font["OS/2"].fsSelection = selection
    font["head"].macStyle = (1 if weight == 700 else 0) | (2 if italic else 0)
    names = font["name"]
    for record in list(names.names):
        if record.nameID in (1, 2, 4, 6, 16, 17):
            names.removeNames(nameID=record.nameID)
    full = "Bold Italic" if style == "BoldItalic" else style
    for name_id, value in [(1, "Outfit"), (2, full), (4, f"Outfit {full}"), (6, f"Outfit-{style}")]:
        names.setName(value, name_id, 3, 1, 0x409)
    font.save(HERE / "fonts" / f"Outfit-{style}.ttf")
