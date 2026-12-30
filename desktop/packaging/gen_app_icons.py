"""App icons from the mark in design/mock_gen.py. Needs rsvg-convert and Pillow."""
import ast
import io
import pathlib
import subprocess

from PIL import Image

HERE = pathlib.Path(__file__).resolve().parent
source = (HERE.parents[1] / "design" / "mock_gen.py").read_text()
mark = next(
    ast.literal_eval(node.value)
    for node in ast.parse(source).body
    if isinstance(node, ast.Assign) and getattr(node.targets[0], "id", "") == "MARK"
)
svg = mark.replace("{s}", "1024").replace("<svg ", '<svg xmlns="http://www.w3.org/2000/svg" ', 1)
(HERE / "bemail.svg").write_text(svg + "\n")


def render(size):
    png = subprocess.run(["rsvg-convert", "-w", str(size), "-h", str(size), str(HERE / "bemail.svg")],
                         check=True, capture_output=True).stdout
    return Image.open(io.BytesIO(png)).convert("RGBA")


render(256).save(HERE / "bemail.png")
render(256).save(HERE / "bemail.ico", sizes=[(s, s) for s in (16, 24, 32, 48, 64, 128, 256)])
render(1024).save(HERE / "bemail.icns")

# For the Microsoft Store. "unplated" is what the task bar shows.
store = HERE / "store"
store.mkdir(exist_ok=True)
for name, size in (("StoreLogo", 50), ("Square44x44Logo", 44), ("Square150x150Logo", 150)):
    for scale in (100, 200):
        render(size * scale // 100).save(store / f"{name}.scale-{scale}.png", optimize=True)
for size in (16, 24, 32, 48, 256):
    render(size).save(store / f"Square44x44Logo.targetsize-{size}_altform-unplated.png", optimize=True)
