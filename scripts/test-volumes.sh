#!/bin/sh
# Try quarantine on real drives other than the one home is on.
#
# Makes three small disk images in a temporary folder, mounts them there where
# Finder does not show them, runs the tests that need them, and takes
# everything down again. One of the tests makes a fourth in a folder of its own.
# macOS only; nothing outside those folders is touched.
set -eu

here=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
work=$(cd "$work" && pwd -P)
volumes=""

finish() {
  for kind in apfs hfs exfat; do
    if [ -d "$work/$kind" ]; then
      hdiutil detach -quiet "$work/$kind" || hdiutil detach -quiet -force "$work/$kind" || true
    fi
  done
  # Only an empty tree of mount points and the images made here are left.
  rm -f "$work/apfs.dmg" "$work/hfs.dmg" "$work/exfat.dmg"
  rmdir "$work/apfs" "$work/hfs" "$work/exfat" "$work" 2>/dev/null || true
}
trap finish EXIT INT TERM

make() {
  kind=$1
  format=$2
  mkdir "$work/$kind"
  # On a busy machine the first attempt can fail with "Resource busy".
  for attempt in 1 2 3; do
    hdiutil create -quiet -ov -size 64m -fs "$format" -volname "$kind" "$work/$kind.dmg" && break
    [ "$attempt" = 3 ] || sleep 2
  done
  hdiutil attach -quiet -nobrowse -mountpoint "$work/$kind" "$work/$kind.dmg"
  volumes="${volumes:+$volumes:}$work/$kind"
}

make apfs APFS
make hfs "Case-sensitive HFS+"
make exfat ExFAT

cd "$here/src-tauri"
SCUTTLE_TEST_VOLUMES="$volumes" cargo test --test volumes -- --ignored --nocapture
