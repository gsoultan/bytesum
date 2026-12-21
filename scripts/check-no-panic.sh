#!/bin/sh
# Fails if the optimized library can reach any function outside itself other
# than the processor feature lookup. Panics, allocation and bounds-check
# failures are all such functions, so none of them can be in the build.
# Usage: scripts/check-no-panic.sh [target triple]
set -eu
target=${1:-$(rustc -vV | sed -n 's/^host: //p')}
object=target/no-panic/bytesum.o
mkdir -p "${object%/*}"
# There are no dependencies, so rustc needs nothing from cargo.
rustc --edition 2024 --crate-name bytesum --crate-type rlib --target "$target" \
    -C opt-level=3 -C codegen-units=1 --emit "obj=$object" src/lib.rs
defined=$(nm "$object" | grep -c ' [Tt] .*crc32c' || true)
[ "$defined" -gt 0 ] || { echo "the object holds no CRC code, so this proves nothing" >&2; exit 1; }
outside=$(nm -u "$object" | sed -n 's/^ *U //p' | sort -u | grep -v 'std_detect' || true)
if [ -n "$outside" ]; then
    echo "the library calls code outside itself:" >&2
    echo "$outside" >&2
    exit 1
fi
echo "no panics and no allocation: nothing outside the library is called"
