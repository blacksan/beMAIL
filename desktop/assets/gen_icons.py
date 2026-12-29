"""The line icons the desktop app adds to the shared set (see design/icons.py)."""
import pathlib

OUT = pathlib.Path(__file__).resolve().parent / "icons"
HEAD = '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24">'
LINES = {
    "line-back": "M19 12H5M11 6l-6 6 6 6",
    "line-chevron": "M9 6l6 6-6 6",
    "line-down": "M6 9l6 6 6-6",
    "line-x": "M6 6l12 12M18 6L6 18",
    "line-check": "M5 12.5l4.5 4.5L19 7.5",
    "line-list": "M9 7h11M9 12h11M9 17h11M4.5 7h.01M4.5 12h.01M4.5 17h.01",
    "line-more": "M5 12h.01M12 12h.01M19 12h.01",
    "caption-min": "M4 12h16",
    "caption-max": "M5 5h14v14H5z",
    "caption-close": "M5 5l14 14M19 5L5 19",
}
for name, d in LINES.items():
    width = 1.6 if name.startswith("caption") else 2.2
    (OUT / f"{name}.svg").write_text(
        f'{HEAD}<path d="{d}" fill="none" stroke="#000" stroke-width="{width}" '
        'stroke-linecap="round" stroke-linejoin="round"/></svg>\n')
