#!/bin/zsh
# Puts origin/main of the web repo into ~/.cache/fx-web-main on home, for the bundle scripts
# (export-battlemap.sh, export-activities.sh, export-pdf.sh). The copy is read-only use of the web
# repo: ~/huddle-gpui is only fetched and archived, never edited, and ~/huddle is not used for source.
# Its node_modules come from ~/huddle (read-only, for esbuild). Prints the commit that was bundled.
set -e
ssh -o ClearAllForwardings=yes home 'git -C ~/huddle-gpui fetch -q origin main && rm -rf ~/.cache/fx-web-main && mkdir -p ~/.cache/fx-web-main && git -C ~/huddle-gpui archive origin/main | tar -x -C ~/.cache/fx-web-main && git -C ~/huddle-gpui log -1 --format="%h %ad %s" --date=short origin/main'
