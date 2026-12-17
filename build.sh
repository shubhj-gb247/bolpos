#!/bin/sh
# Inlines the QR library so the app is one offline file, and stamps the version.
set -e
cd "$(dirname "$0")"
V="$(date -u +%Y-%m-%d.%H%M)"
python3 -c "
import sys
s=open('src/app.html').read(); q=open('vendor/qrcode.js').read()
open('index.html','w').write(s.replace('/*QRLIB*/', q).replace('__VERSION__', sys.argv[1]))
" "$V"
echo built index.html version $V
