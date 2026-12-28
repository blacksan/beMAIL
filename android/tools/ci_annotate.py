"""Turns a failed Gradle log and test reports into GitHub annotations (job logs are not always reachable)."""
import glob, pathlib, re, sys
import xml.etree.ElementTree as ET

LIMIT = 3500

def escape(text):
    return text.replace("%", "%25").replace("\r", "").replace("\n", "%0A")

def chunks(lines, count):
    out, block = [], ""
    for line in lines:
        line = line[:600]
        if len(block) + len(line) + 1 > LIMIT:
            out.append(block)
            block = ""
        block += line + "\n"
    if block:
        out.append(block)
    return out[:count]

def emit(title, lines, count):
    for i, block in enumerate(chunks(lines, count), 1):
        print(f"::error title={title} {i}::{escape(block)}")

failures = []
for path in glob.glob("**/build/test-results/**/*.xml", recursive=True):
    for case in ET.parse(path).getroot().iter("testcase"):
        for failure in list(case.findall("failure")) + list(case.findall("error")):
            stack = (failure.text or failure.get("message", "")).strip().split("\n")
            keep = stack[:8] + [l for l in stack[8:] if "com.bemail" in l or l.startswith("Caused by")][:10]
            failures.append(f"{case.get('classname')}.{case.get('name')}")
            failures.extend("  " + l.strip() for l in keep)

log = pathlib.Path(sys.argv[1]).read_text(errors="replace").split("\n")
errors = [l for l in log if re.match(r"(e: |error(\[E\d+\])?:|ERROR:|AAPT:|w: .*error|--> )", l.strip())]
lint = [l for l in log if re.search(r": Error: ", l)]
wrong = []
for i, l in enumerate(log):
    if l.startswith("* What went wrong"):
        wrong.extend(log[i:i + 25])

emit("Compile", errors, 3)
emit("Tests", failures, 4)
emit("Lint", lint, 1)
emit("Gradle", wrong or log[-60:], 2)
