#!/usr/bin/env bash
# Hex Launcher on a real Linux: clippy, all tests, the bundles, and one start of the app on a screen nobody sees, with a picture.
# Everything happens in throw-away containers: the source is mounted read-only, results and caches go into one folder of your choice,
# and nothing is installed on the host. The container gets no home folder, no D-Bus and no display of the host.
#
#   tools/linux-check.sh all <out>                  image, then clippy + test + run side by side, then bundle
#   tools/linux-check.sh <part> <out>               one part: image | clippy | test | bundle | run
#   tools/linux-check.sh clean <out>                removes the image and what the parts wrote into <out>
#
# HEX_CPUS (default 2) and HEX_MEM (default 6g) limit each container; HEX_ENGINE is docker or podman. Parts have a target folder each,
# so they can run at the same time (about 5 GB each). A report line per part ends up in <out>/result.txt.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
image=hex-launcher-check
part=${1:-help}

# ---------------------------------------------------------------- inside the container
if [ "${HEX_INSIDE:-}" = 1 ]; then
  export CARGO_TARGET_DIR=/out/target-$part CARGO_INCREMENTAL=0 CARGO_TERM_COLOR=never
  export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/run
  mkdir -p "$HOME" "$XDG_RUNTIME_DIR" && chmod 700 "$XDG_RUNTIME_DIR"
  # a copy: the build writes generated files beside the sources
  mkdir -p /tmp/src && tar -C /src --exclude=./target --exclude=./node_modules --exclude=./.git -cf - . | tar -C /tmp/src -xf -
  cd /tmp/src
  case $part in
    clippy) cargo clippy --locked --workspace --exclude hex-e2e --exclude hex-perf --all-targets -- -D warnings ;;
    test) dbus-run-session -- cargo test --locked --no-fail-fast --workspace --exclude hex-e2e --exclude hex-perf ;;
    bundle)
      # no FUSE in a container; and no update signature: this build is never published
      export APPIMAGE_EXTRACT_AND_RUN=1 NO_STRIP=1
      export PATH=/out/tools/bin:$PATH
      command -v cargo-tauri >/dev/null || cargo install tauri-cli --version '^2' --locked --root /out/tools
      tools/stage-ui.sh '{"build":{"frontendDist":"../../target/ui-dist"},"bundle":{"createUpdaterArtifacts":false}}'
      (cd crates/hex-app && cargo tauri build --bundles deb,rpm,appimage --config ../../target/ci-config.json)
      find "$CARGO_TARGET_DIR/release/bundle" -maxdepth 2 -type f \( -name '*.deb' -o -name '*.rpm' -o -name '*.AppImage' \) -exec cp -t /out {} +
      dpkg-deb -I /out/*.deb | sed -n '/Depends\|Recommends/p'
      ;;
    run)
      TAURI_CONFIG='{"identifier":"local.hex.selftest.linux"}' cargo build --locked --release -p hex-app
      export HEX_DATA=/tmp/hexdata HEX_DRY_RUN=1 HEX_NO_ACCOUNTS=1 HEX_NO_ART=1 HEX_NO_UPDATE=1 HEX_NO_SHOP=1
      export GDK_BACKEND=x11 LIBGL_ALWAYS_SOFTWARE=1 WEBKIT_DISABLE_COMPOSITING_MODE=1
      # shellcheck disable=SC2016  # expanded by the inner shell
      shot='
        openbox & sleep 1
        "$CARGO_TARGET_DIR/release/hex-launcher" > "/out/run-$NAME.log" 2>&1 & app=$!
        sleep 25
        kill -0 $app || { echo "the app ended by itself"; tail -40 "/out/run-$NAME.log"; exit 1; }
        import -window root "/out/$NAME.png"
        colours=$(identify -format %k "/out/$NAME.png")
        kill $app; wait $app || true
        echo "$NAME: $colours colours"
        [ "$colours" -gt 50 ] || { echo "the window is empty"; exit 1; }'
      # a desktop, the size of a Steam Deck, and the settings page
      for s in desktop:1920x1080:home deck:1280x800:home window:1280x800:settings/window; do
        IFS=: read -r name size route <<< "$s"
        rm -rf "$HEX_DATA"
        NAME=$name HEX_ROUTE=$route HEX_WINDOW=$size xvfb-run -a -s "-screen 0 ${size}x24" dbus-run-session -- bash -c "$shot"
      done
      ;;
    *) echo "unknown part: $part" >&2; exit 2 ;;
  esac
  exit
fi

# ---------------------------------------------------------------- on the host
usage() { sed -n '2,13p' "$0" | sed 's/^# \{0,1\}//'; exit 2; }
out=${2:-}
case $part in all|image|clippy|test|bundle|run|clean) ;; *) usage ;; esac
[ -n "$out" ] || usage
mkdir -p "$out"
out=$(cd "$out" && pwd)
engine=${HEX_ENGINE:-$(command -v docker >/dev/null && echo docker || echo podman)}

make_image() {
  local tool
  tool=$(sed -n 's/^channel *= *"\(.*\)"/\1/p' "$root/rust-toolchain.toml")
  "$engine" build -t "$image" - <<EOF
FROM ubuntu:24.04
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
  build-essential curl ca-certificates git file patchelf pkg-config rpm xdg-utils desktop-file-utils \
  libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev libxdo-dev \
  gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-plugins-bad gstreamer1.0-libav \
  xvfb xauth openbox imagemagick dbus dbus-x11 fonts-noto-core && rm -rf /var/lib/apt/lists/*
ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo PATH=/opt/cargo/bin:/usr/local/bin:/usr/bin:/bin
RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain $tool -c clippy -c rustfmt && chmod -R a+rwX /opt/cargo /opt/rustup
EOF
}

run_part() {
  local p=$1 start=$SECONDS state=ok own=()
  # files in <out> belong to you, not to a numbered user
  [ "$(basename "$engine")" = podman ] && own=(--userns keep-id)
  mkdir -p "$out/registry"
  "$engine" run --rm --name "$image-$p-$$" --cpus "${HEX_CPUS:-2}" --memory "${HEX_MEM:-6g}" --shm-size 512m \
    --user "$(id -u):$(id -g)" ${own[@]+"${own[@]}"} --cap-drop ALL --security-opt no-new-privileges -e HEX_INSIDE=1 -e CARGO_BUILD_JOBS="${HEX_CPUS:-2}" \
    -v "$root:/src:ro" -v "$out:/out" -v "$out/registry:/opt/cargo/registry" "$image" bash /src/tools/linux-check.sh "$p" > "$out/$p.log" 2>&1 || state=FAILED
  echo "$p: $state in $((SECONDS - start)) s ($out/$p.log)" | tee -a "$out/result.txt"
  [ $state = ok ]
}

case $part in
  image) make_image ;;
  clean)
    "$engine" image rm "$image" || true
    rm -rf "$out"/target-{clippy,test,bundle,run} "$out/registry" "$out/tools"
    ;;
  all)
    make_image
    : > "$out/result.txt"
    pids=() bad=0
    for p in clippy test run; do run_part "$p" & pids+=($!); done
    for p in "${pids[@]}"; do wait "$p" || bad=1; done
    run_part bundle || bad=1
    exit $bad
    ;;
  *) run_part "$part" ;;
esac
