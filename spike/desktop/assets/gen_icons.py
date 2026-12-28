"""Writes the SVG assets from design/icons.py. Run: python3 assets/gen_icons.py"""
import pathlib, sys

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "design"))
from icons import ICONS  # noqa: E402

OUT = HERE / "icons"
OUT.mkdir(exist_ok=True)
HEAD = '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24">'


def write(name, body, head=HEAD):
    (OUT / f"{name}.svg").write_text(head + body + "</svg>\n")


# Duotone: the opacity stays in the alpha mask GPUI renders, so one file is enough.
for name, paths in ICONS.items():
    body = ""
    for d, secondary, evenodd, stroke in paths:
        op = ' opacity=".42"' if secondary else ""
        if stroke:
            body += (f'<path d="{d}" fill="none" stroke="#000" stroke-width="{stroke}" '
                     f'stroke-linecap="round" stroke-linejoin="round"{op}/>')
        else:
            rule = ' fill-rule="evenodd"' if evenodd else ""
            body += f'<path d="{d}" fill="#000"{rule}{op}/>'
    write(name.lower(), body)

LINES = {
    "line-search": ("M4.5 11a6.5 6.5 0 1 0 13 0a6.5 6.5 0 1 0-13 0M16 16l4.5 4.5", 2.2),
    "line-filter": ("M4 7h16M7 12h10M10 17h4", 2.2),
    "win-min": ("M5 17h14", 2.2),
    "win-max": ("M6 6h12v12H6z", 2.2),
    "win-close": ("M6 6l12 12M18 6L6 18", 2.2),
}
for name, (d, w) in LINES.items():
    write(name, f'<path d="{d}" fill="none" stroke="#000" stroke-width="{w}" '
                'stroke-linecap="round" stroke-linejoin="round"/>')
write("star-solid", '<path d="M12 2.5l3 6.2 6.7.9-4.9 4.7 1.2 6.7-6-3.3-6 3.3 1.2-6.7-4.9-4.7 6.7-.9z" fill="#000"/>')

# Full-colour art (drawn with img(), not svg()).
MARK = ('<rect width="96" height="96" rx="26" fill="#3F51B5"/><g transform="rotate(-6 48 50)">'
        '<rect x="29" y="19" width="44" height="42" rx="4" fill="#FF6B35" transform="rotate(11 50 40)"/>'
        '<rect x="26" y="20" width="44" height="42" rx="4" fill="#FFF4DC"/>'
        '<rect x="19" y="37" width="58" height="40" rx="7" fill="#151A2E"/>'
        '<path d="M21 40l24 19a5 5 0 0 0 6 0l24-19" fill="none" stroke="#3F51B5" stroke-width="3" stroke-linecap="round"/>'
        '<path d="M48 46c1.6 7 5.4 10.8 12.5 12.5-7.1 1.7-10.9 5.5-12.5 12.5-1.6-7-5.4-10.8-12.5-12.5 7.1-1.7 10.9-5.5 12.5-12.5z" fill="#F4B43A"/></g>')
write("mark", MARK, '<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96" viewBox="0 0 96 96">')

SCENES = [("#F2C14E", "#5B3FA8", "#2B1F5C", "#FFF4DC", 112, 34),
          ("#7FD1C4", "#14606B", "#0C3A42", "#FFF4DC", 44, 96),
          ("#E0864A", "#8A2D3B", "#431420", "#FFE3B0", 82, 30)]
for k, (sky, hill, near, sun, cx, house) in enumerate(SCENES):
    # Sized to the tile (about 228x128) so the corners can be rounded in the file.
    write(f"scene-{k}",
          '<defs><clipPath id="c"><rect width="228" height="128" rx="16"/></clipPath></defs>'
          '<g clip-path="url(#c)"><svg width="228" height="128" viewBox="0 0 160 120" preserveAspectRatio="xMidYMid slice">'
          f'<rect width="160" height="120" fill="{sky}"/><circle cx="{cx}" cy="42" r="15" fill="{sun}"/>'
          f'<path d="M0 74C30 52 62 58 90 70s48 8 70-6v56H0z" fill="{hill}"/>'
          f'<path d="M0 98c40-14 90-10 160 2v20H0z" fill="{near}"/>'
          f'<path d="M{house} 94v-18l16-13 16 13v18z" fill="{sun}" opacity=".9"/></svg></g>',
          '<svg xmlns="http://www.w3.org/2000/svg" width="456" height="256" viewBox="0 0 228 128">')
print(len(list(OUT.glob("*.svg"))), "files")
