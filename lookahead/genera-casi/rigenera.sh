#!/bin/sh
# Rifà i file dei casi nuovi (circa un minuto, sempre lo stesso risultato):
#   sh rigenera.sh <alg_list.js> [cartella di uscita]
# alg_list.js è quello di Alg-Trainer di Tao Yu (MIT, commit cb95945): serve solo per WV.
[ -n "$1" ] || { echo "uso: sh rigenera.sh <alg_list.js> [cartella di uscita]"; exit 1; }
js=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
cd "$(dirname "$0")" && PROFONDITA=8 CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-../target-agenti/genera-casi}" \
  cargo run --bin genera-casi -- "${2:-../crates/la-puzzles/assets/algsets}" "$js"
