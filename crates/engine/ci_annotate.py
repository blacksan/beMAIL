"""Turns the failures in a CI log into annotations, which can be read without the log."""

import re
import sys

lines = open(sys.argv[1], encoding="utf-8", errors="replace").read().splitlines()
marks = re.compile(r"^(error|warning)|panicked at|FAILED|^Diff in|gave up waiting")
starts = [i for i, line in enumerate(lines) if marks.search(line)]
blocks = ["\n".join(lines[i : i + 8]) for i in starts[:9]] or ["\n".join(lines[-30:])]
for block in blocks:
    text = block[:3000].replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")
    print(f"::error title=Engine::{text}")
