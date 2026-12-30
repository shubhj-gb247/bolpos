#!/bin/sh
# Builds every page from src/. Each page is one self-contained file.
set -e
cd "$(dirname "$0")"
V="$(date -u +%Y-%m-%d.%H%M)"
python3 - "$V" <<'PY'
import sys, json
rd = lambda f: open(f, encoding="utf-8").read()
parts = {"/*CORE*/": rd("src/core.js"), "/*CLIENT*/": rd("src/client.js"), "/*UTIL*/": rd("src/util.js"), "/*PARSE*/": rd("src/parse.js"), "/*UICSS*/": rd("src/ui.css"), "/*QRLIB*/": rd("vendor/qrcode.js")}
def build(src, out, extra={}):
    s = rd(src)
    for k, v in {**extra, **parts}.items(): s = s.replace(k, v)
    open(out, "w", encoding="utf-8").write(s.replace("__VERSION__", sys.argv[1]))
build("src/app.html", "index.html")
for p in ("partner", "pay", "camera"): build(f"src/{p}.html", f"{p}.html")
for role, name in (("staff", "Staff"), ("manager", "Manager"), ("owner", "Owner")): build("src/team.html", f"{role}.html", {"__ROLE__": role, "__ROLENAME__": name})
for role, name in (("staff", "BolPOS Staff"), ("manager", "BolPOS Manager"), ("owner", "BolPOS Owner"), ("partner", "Partner")):
    json.dump({"name": name, "short_name": name.replace("BolPOS ", ""), "id": f"{role}.html", "start_url": f"{role}.html", "scope": "./", "display": "standalone", "background_color": "#fafaf9", "theme_color": "#c2410c", "icons": [{"src": "icon.svg", "sizes": "any", "type": "image/svg+xml"}]}, open(f"{role}.webmanifest", "w"), indent=1)
PY
echo "built version $V"
