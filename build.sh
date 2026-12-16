#!/bin/sh
# Inlines the QR library so the app is one offline file.
set -e
cd "$(dirname "$0")"
python3 -c "
s=open('src/app.html').read(); q=open('vendor/qrcode.js').read()
open('index.html','w').write(s.replace('/*QRLIB*/', q))
"
echo built index.html
