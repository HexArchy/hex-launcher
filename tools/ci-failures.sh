#!/usr/bin/env bash
# CI: names the failed tests of a log (cargo test or node --test) in an annotation, which is readable without opening the log.
#   tools/ci-failures.sh <log>
set -u
found=$(grep -aE "^test .* FAILED$|^not ok |^✖ |panicked at|^  (left|right): |^error(\[|:)|^  error: " -A2 "$1" | grep -avE "^--$|^note: |^test .* ok$" | awk '!seen[$0]++' | cut -c1-300 | head -c 12000)
[ -n "$found" ] || found=$(tail -n 30 "$1" | cut -c1-300)
found=${found//'%'/'%25'}; found=${found//$'\r'/}; found=${found//$'\n'/'%0A'}
echo "::error title=Failed tests::$found"
