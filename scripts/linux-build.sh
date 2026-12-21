#!/usr/bin/env bash
# Builds the Linux installers (deb, rpm, AppImage) inside an Ubuntu 22.04
# container. build-installers.ps1 runs it; to run it by hand:
#
#   docker run --rm -v "<repo>:/src:ro" -v "<repo>/installers:/out" ubuntu:22.04 bash /src/scripts/linux-build.sh
#
# /src is the repo (read-only) and /out is where the installers go. The build
# happens in /work inside the container, so Linux node_modules and target never
# touch the Windows folder, and --rm throws all of it away afterwards.
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive

apt-get update -qq
apt-get install -y -qq --no-install-recommends \
  curl ca-certificates git build-essential pkg-config file rsync xdg-utils \
  libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev \
  libssl-dev libxdo-dev patchelf rpm >/dev/null

curl -fsSL https://deb.nodesource.com/setup_22.x | bash - >/dev/null
apt-get install -y -qq nodejs >/dev/null
corepack enable
curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal >/dev/null
. "$HOME/.cargo/env"

rsync -a --exclude node_modules --exclude src-tauri/target --exclude dist \
  --exclude .git --exclude installers --exclude e2e-report /src/ /work/
cd /work
CI=true pnpm install --frozen-lockfile
# AppImage tooling runs without FUSE inside a container.
export APPIMAGE_EXTRACT_AND_RUN=1 NO_STRIP=true
pnpm tauri build --bundles deb,rpm,appimage

mkdir -p /out
find src-tauri/target/release/bundle \( -name '*.deb' -o -name '*.rpm' -o -name '*.AppImage' \) ! -name 'linuxdeploy*' -exec cp {} /out/ \;
echo "Linux installers:"
ls -la /out/*.deb /out/*.rpm /out/*.AppImage
