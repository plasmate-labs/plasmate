#!/bin/sh
# Offline regression for both copies of the native installer.
set -eu
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export work
unset PLASMATE_VERSION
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
    sed '/^main "\$@"$/d' "$installer" > "$work/run"
    cat >> "$work/run" <<'SH'
find_install_dir() { echo "$work"; }
download() {
    case "$1" in
        */checksums.txt) printf '%s  %s/%s\n' "$digest" "$artifact" "$artifact" > "$2" ;;
        *) cp "$work/cli" "$2" ;;
    esac
}
main
SH
    echo previous > "$work/plasmate"
    cp "$work/original" "$work/cli"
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
