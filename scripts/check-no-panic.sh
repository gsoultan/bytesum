#!/bin/sh
# Fails if the optimized library can reach any function outside itself other
# than the processor feature lookup. Panics, allocation and bounds-check
# failures are all such functions, so none of them can be in the build.
# Usage: scripts/check-no-panic.sh [target triple]
set -eu
target=${1:-$(rustc -vV | sed -n 's/^host: //p')}
out=target/no-panic
CARGO_TARGET_DIR=$out cargo rustc --release --lib --target "$target" -- --emit=obj -C lto=off
objects=$(find "$out/$target/release/deps" -name 'bytesum-*.o')
[ -n "$objects" ] || { echo "no object files found" >&2; exit 1; }
# shellcheck disable=SC2086
defined=$(nm $objects | grep -c ' [Tt] .*crc32c' || true)
[ "$defined" -gt 0 ] || { echo "the object holds no CRC code, so this proves nothing" >&2; exit 1; }
# shellcheck disable=SC2086
outside=$(nm -u $objects | sed -n 's/^ *U //p' | sort -u | grep -v 'std_detect' || true)
if [ -n "$outside" ]; then
    echo "the library calls code outside itself:" >&2
    echo "$outside" >&2
    exit 1
fi
echo "no panics and no allocation: nothing outside the library is called"
