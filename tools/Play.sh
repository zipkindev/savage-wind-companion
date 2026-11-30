#!/bin/sh
set -eu
cd -- "$(dirname -- "$0")"
exec python3 'Launch Savage Wind.py' "$@"
