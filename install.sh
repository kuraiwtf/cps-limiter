#!/bin/sh
# Installation pour l'utilisateur courant (aucun droit root requis).
set -eu
cd "$(dirname "$0")"
cargo build --release --locked
data="${XDG_DATA_HOME:-$HOME/.local/share}"
bin="$HOME/.local/bin/cps-limiter"
install -Dm755 target/release/cps-limiter "$bin"
install -Dm644 assets/icon-on.svg "$data/icons/hicolor/scalable/apps/cps-limiter.svg"
install -d "$data/applications"
sed "s|^Exec=.*|Exec=\"$bin\"|" packaging/cps-limiter.desktop > "$data/applications/cps-limiter.desktop"
echo "Installé : $bin"
