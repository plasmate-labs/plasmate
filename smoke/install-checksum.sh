#!/bin/sh
# Offline regression for both copies of the native installer.
set -eu
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export work
unset PLASMATE_RELEASE_DIR PLASMATE_VERSION PLASMATE_INSTALL_DIR
cat > "$work/original" <<'CLI'
#!/bin/sh
touch "$work/executed"
echo 'plasmate 0.5.1'
CLI
if command -v sha256sum >/dev/null; then
    digest=$(sha256sum < "$work/original")
else
    digest=$(shasum -a 256 < "$work/original")
fi
digest=${digest%% *}

for installer in install.sh website/install.sh; do
    # Substitute local fixtures for the network and destination.
    test "$(tail -1 "$installer")" = 'main "$@"'
    sed -e '/^main "\$@"$/d' -e 's|/usr/local/bin|$work/unavailable/bin|g' "$installer" > "$work/run"
    artifact=$(sh -c '. "$1"; echo "plasmate-$(detect_arch)-$(detect_os)"' sh "$work/run")
    cat >> "$work/run" <<'SH'
download() {
    if [ -n "${PLASMATE_RELEASE_DIR:-}" ]; then
        touch "$work/network"
        return 1
    fi
    case "$1" in
        */checksums.txt) printf '%s  %s/%s\n' "$digest" "$artifact" "$artifact" > "$2" ;;
        *) cp "$work/cli" "$2" ;;
    esac
}
main
SH
    # Keep both default locations unavailable, as on a restricted runner.
    touch "$work/unavailable"
    export HOME="$work/unavailable" PLASMATE_INSTALL_DIR="$work"
    cp "$work/original" "$work/cli"
    # An offline runner has only the release files and no network access.
    bundle="$work/local release"
    mkdir -p "$bundle"
    cp "$work/cli" "$bundle/$artifact"
    printf '%s  %s\n' "$digest" "$artifact" > "$bundle/checksums.txt"
    PLASMATE_RELEASE_DIR="$bundle" sh "$work/run" > "$work/log"
    test "$("$work/plasmate" --version)" = 'plasmate 0.5.1'
    rm "$work/executed"
    # The release workflow generates checksums before GitHub flattens assets.
    staged="$work/staged artifacts"
    mkdir -p "$staged/$artifact"
    cp "$work/cli" "$staged/$artifact/$artifact"
    printf '%s  %s/%s\n' "$digest" "$artifact" "$artifact" > "$staged/checksums.txt"
    PLASMATE_RELEASE_DIR="$staged" sh "$work/run" > "$work/log"
    cmp "$work/cli" "$work/plasmate"
    test -e "$work/executed"
    rm "$work/executed"
    # Text-mode transfers can convert a staged manifest to CRLF.
    printf '%s  %s/%s\r\n' "$digest" "$artifact" "$artifact" > "$bundle/checksums.txt"
    PLASMATE_RELEASE_DIR="$bundle" sh "$work/run" > "$work/log"
    cmp "$work/cli" "$work/plasmate"
    test -e "$work/executed"
    rm "$work/executed"
    # Binary-mode manifests (sha256sum -b) prefix the filename with '*'.
    printf '%s *%s\n' "$digest" "$artifact" > "$bundle/checksums.txt"
    PLASMATE_RELEASE_DIR="$bundle" sh "$work/run" > "$work/log"
    cmp "$work/cli" "$work/plasmate"
    test -e "$work/executed"
    rm "$work/executed"
    echo damaged >> "$bundle/$artifact"
    if PLASMATE_RELEASE_DIR="$bundle" sh "$work/run" > "$work/log" 2>&1; then
        exit 1
    fi
    grep -q 'SHA-256 mismatch' "$work/log"
    cp "$work/cli" "$bundle/$artifact"
    for missing in checksums.txt "$artifact"; do
        rm "$bundle/$missing"
        if PLASMATE_RELEASE_DIR="$bundle" sh "$work/run" > "$work/log" 2>&1; then
            echo "$installer accepted an incomplete bundle without $missing" >&2
            exit 1
        fi
        grep -Fq "Cannot read $missing" "$work/log"
    done
    test ! -e "$work/executed"
    test ! -e "$work/network"
    cmp "$work/cli" "$work/plasmate"
    rm "$work/plasmate"

    # A colon splits one directory into multiple PATH entries even when quoted.
    split_bin="$work/team's ci:build/bin"
    PLASMATE_INSTALL_DIR="$split_bin" digest="$digest" sh "$work/run" > "$work/log"
    if grep -Fq 'export PATH=' "$work/log"; then
        echo "$installer suggested a split PATH for a colon-containing directory" >&2
        exit 1
    fi
    # Probe the exact executable from the quick start without accessing the network.
    sed -n 's|^.*  \(.*\) fetch https://plasmate.app.*|\1 --version|p' "$work/log" > "$work/probe"
    rm "$work/executed"
    test "$(sh "$work/probe")" = 'plasmate 0.5.1'
    test -e "$work/executed"
    rm "$work/executed"

    # Create a new destination and run the installed CLI via PATH.
    bin="$work/team's \$tools/bin"
    if ! PLASMATE_INSTALL_DIR="$bin" digest="$digest" sh "$work/run" > "$work/log" 2>&1; then
        cat "$work/log" >&2
        echo "$installer failed to install into a writable project directory" >&2
        exit 1
    fi
    # Bare serve starts CDP, so the AWP quick start must select its protocol.
    grep -Fq 'plasmate serve --protocol awp' "$work/log" || {
        echo "$installer did not select AWP for the first server session" >&2
        exit 1
    }
    cmp "$work/cli" "$bin/plasmate"
    # Follow the printed setup command exactly, including literal shell characters.
    sed -n 's/^.*  export PATH=/export PATH=/p' "$work/log" > "$work/activate"
    (
        . "$work/activate"
        test "$(command -v plasmate)" = "$bin/plasmate"
        test "$(plasmate --version)" = 'plasmate 0.5.1'
    )
    rm "$bin/plasmate" "$work/executed"

    # mv treats an existing directory as a container, leaving no CLI on PATH.
    mkdir "$bin/plasmate"
    if PLASMATE_INSTALL_DIR="$bin" digest="$digest" sh "$work/run" > "$work/log" 2>&1; then
        echo "$installer reported success with a directory at the CLI path" >&2
        exit 1
    fi
    grep -Fq "$bin/plasmate is a directory" "$work/log"
    test ! -e "$work/executed"
    rmdir "$bin/plasmate"

    echo previous > "$work/plasmate"
    echo '# damage after publication' >> "$work/cli"
    if digest="$digest" sh "$work/run" > "$work/log" 2>&1; then
        echo "$installer accepted a modified CLI" >&2
        exit 1
    fi
    test ! -e "$work/executed"
    test "$(cat "$work/plasmate")" = previous
    cp "$work/original" "$work/cli"
    # A correctly checksummed asset may still belong to the wrong version.
    if PLASMATE_VERSION=0.5.0 digest="$digest" sh "$work/run" > "$work/log" 2>&1; then
        echo "$installer replaced pinned 0.5.0 with 0.5.1" >&2
        exit 1
    fi
    grep -q 'Expected plasmate 0.5.0' "$work/log"
    test "$(cat "$work/plasmate")" = previous
    rm "$work/executed"
    for pin in 0.5.1 v0.5.1 nightly ""; do
        PLASMATE_VERSION="$pin" digest="$digest" sh "$work/run" > "$work/log"
        test -e "$work/executed"
        cmp "$work/cli" "$work/plasmate"
        rm "$work/executed"
    done
    echo "$installer passed"
done
