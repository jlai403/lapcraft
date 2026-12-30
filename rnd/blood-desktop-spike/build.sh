#!/bin/sh
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
export PATH="$HOME/.blood/bin:$PATH"

cd "$root/engine"
cargo build --release

mkdir -p "$root/app/vendor/lib"
cp target/release/liblapcraft_spike_engine.a "$root/app/vendor/lib/"

cd "$root/app"
blood pkg lock --offline
blood check
blood test
mkdir -p build
blood build spike.main -o build/spike
