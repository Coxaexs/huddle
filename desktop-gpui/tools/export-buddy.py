#!/usr/bin/env python3
"""Exports the desktop buddy's art (components/blahaj-buddy.tsx) as SVG files for the native client.
Usage: tools/export-buddy.py <blahaj-buddy.tsx> [out-dir]   (the source from `git show main:app/components/blahaj-buddy.tsx`).
The parts the web animates are wrapped in <g data-anim="flipper|wing-left|wing-right"> for the client to move."""
import re, sys, pathlib

src = pathlib.Path(sys.argv[1]).read_text()
out = pathlib.Path(sys.argv[2] if len(sys.argv) > 2 else "resources/images")
out.mkdir(parents=True, exist_ok=True)
ART = {"BlahajSvg": "cozy", "BatSvg": "vampire", "MatrixSvg": "matrix", "OwlSvg": "dark-academia", "CyberpunkSvg": "cyberpunk",
       "AmberSvg": "amber", "MidnightSvg": "midnight", "ClippySvg": "msn"}
ATTRS = {"strokeWidth": "stroke-width", "strokeLinecap": "stroke-linecap", "strokeLinejoin": "stroke-linejoin", "stopColor": "stop-color",
         "fontSize": "font-size", "fontFamily": "font-family", "className": "class"}
for fn, name in ART.items():
    m = re.search(r"function " + fn + r"\(\) \{\s*return \(\s*(<svg.*?</svg>)\s*\);\s*\}", src, re.S)
    svg = m.group(1)
    svg = re.sub(r"\{/\*.*?\*/\}", "", svg, flags=re.S)
    for a, b in ATTRS.items():
        svg = svg.replace(a + "=", b + "=")
    svg = re.sub(r'\s+class="companion-svg[^"]*"', "", svg)
    svg = re.sub(r'\s+aria-hidden="true"', "", svg)
    svg = svg.replace('xmlns="http://www.w3.org/2000/svg"', 'xmlns="http://www.w3.org/2000/svg" width="72" height="56"')
    svg = re.sub(r'\s+rx="2"(?=\s+opacity)', "", svg)
    # Animated parts.
    svg = re.sub(r'(<path\s+class="flipper-fin".*?/>)', r'<g data-anim="flipper">\1</g>', svg, flags=re.S)
    svg = re.sub(r'(<path\s+class="bat-wing left".*?/>)', r'<g data-anim="wing-left">\1</g>', svg, flags=re.S)
    svg = re.sub(r'(<path\s+class="bat-wing right".*?/>)', r'<g data-anim="wing-right">\1</g>', svg, flags=re.S)
    svg = re.sub(r'\s+class="[^"]*"', "", svg)
    svg = re.sub(r"\n\s*\n", "\n", svg)
    (out / f"buddy-{name}.svg").write_text(svg + "\n")
    print(name, len(svg))
