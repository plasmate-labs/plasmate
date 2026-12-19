#!/bin/sh
# Plasmate installer
# Usage: curl -fsSL https://plasmate.app/install.sh | sh
#
# Downloads the latest Plasmate binary for your platform.
# Set PLASMATE_INSTALL_DIR to override /usr/local/bin or ~/.local/bin.

set -e

REPO="plasmate-labs/plasmate"
BINARY="plasmate"
TAG="${PLASMATE_VERSION:-}"
# Accept a CLI version (0.5.1) as well as a release tag (v0.5.1 or nightly).
case "$TAG" in
    [0-9]*.[0-9]*.[0-9]*) TAG="v$TAG" ;;
esac

# Set PLASMATE_RELEASE_DIR to a trusted directory containing the platform
# binary and checksums.txt from the same release for an offline installation.
release_dir="${PLASMATE_RELEASE_DIR:-}"

# Colors
RED='\033[0;31m'
GREEN='\033[0;32m'
CYAN='\033[0;36m'
NC='\033[0m'

info() { printf "${CYAN}[plasmate]${NC} %s\n" "$1"; }
success() { printf "${GREEN}[plasmate]${NC} %s\n" "$1"; }
error() { printf "${RED}[plasmate]${NC} %s\n" "$1" >&2; exit 1; }

# Detect OS
detect_os() {
    case "$(uname -s)" in
        Linux*)  echo "linux" ;;
        Darwin*) echo "macos" ;;
        *)       error "Unsupported OS: $(uname -s). Plasmate supports Linux and macOS." ;;
    esac
}

# Detect architecture
detect_arch() {
    case "$(uname -m)" in
        x86_64|amd64)   echo "x86_64" ;;
        aarch64|arm64)  echo "aarch64" ;;
        *)              error "Unsupported architecture: $(uname -m). Plasmate supports x86_64 and arm64." ;;
    esac
}

# Find install directory
find_install_dir() {
    if [ -n "${PLASMATE_INSTALL_DIR:-}" ]; then
        case "$PLASMATE_INSTALL_DIR" in
            /*) ;;
            *) error "PLASMATE_INSTALL_DIR must be an absolute path." ;;
        esac
        mkdir -p "$PLASMATE_INSTALL_DIR" || error "Cannot create $PLASMATE_INSTALL_DIR."
        printf '%s\n' "$PLASMATE_INSTALL_DIR"
    elif [ -w /usr/local/bin ]; then
        echo "/usr/local/bin"
    elif [ -d "$HOME/.local/bin" ]; then
        echo "$HOME/.local/bin"
    else
        mkdir -p "$HOME/.local/bin"
        echo "$HOME/.local/bin"
    fi
}

# Download
download() {
    local url="$1" dest="$2"
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL -o "$dest" "$url"
    elif command -v wget >/dev/null 2>&1; then
        wget -qO "$dest" "$url"
    else
        error "Neither curl nor wget found. Install one and retry."
    fi
}

main() {
    local os arch artifact install_dir url

    os=$(detect_os)
    arch=$(detect_arch)
    artifact="${BINARY}-${arch}-${os}"

    info "Detected platform: ${os}/${arch}"
    if [ -n "$TAG" ]; then
        url="https://github.com/${REPO}/releases/download/${TAG}/${artifact}"
    else
        url="https://github.com/${REPO}/releases/latest/download/${artifact}"
    fi

    # Stage beside the destination so replacement stays on one filesystem.
    install_dir=$(find_install_dir)
    if [ -d "${install_dir}/${BINARY}" ]; then
        error "${install_dir}/${BINARY} is a directory. Set PLASMATE_INSTALL_DIR to another absolute path."
    fi
    tmp=$(mktemp "${install_dir}/.plasmate.XXXXXX")
    trap 'rm -f "$tmp"' EXIT
    local manifest expected actual
    manifest=$(mktemp "${install_dir}/.plasmate-checksums.XXXXXX")
    trap 'rm -f "$tmp" "$manifest"' EXIT
    if [ -n "$release_dir" ]; then
        info "Installing from $release_dir..."
        # The release workflow stages each binary in a same-named directory.
        local asset="$release_dir/$artifact"
        if [ -d "$asset" ]; then
            asset="$asset/$artifact"
        fi
        cat < "$asset" > "$tmp" || error "Cannot read $artifact from $release_dir."
        cat < "$release_dir/checksums.txt" > "$manifest" || error "Cannot read checksums.txt from $release_dir."
    else
        info "Downloading ${url}..."
        download "$url" "$tmp" || error "Download failed. Check for ${artifact} in the ${TAG:-latest} release at github.com/${REPO}/releases"
        download "${url%/*}/checksums.txt" "$manifest" || error "Cannot download release checksums."
    fi

    # Verify the release bytes before running even the version probe.
    # GitHub flattens the artifact directories used by the release workflow.
    expected=$(awk -v name="$artifact" '
        { sub(/\r$/, "") }
        # sha256sum -b marks binary files with a leading asterisk.
        { sub(/^[*]/, "", $2) }
        $2 == name || $2 == name "/" name { print $1 }
    ' "$manifest")
    [ -n "$expected" ] || error "No release checksum for ${artifact}."
    if command -v sha256sum >/dev/null 2>&1; then
        actual=$(sha256sum < "$tmp")
    elif command -v shasum >/dev/null 2>&1; then
        actual=$(shasum -a 256 < "$tmp")
    else
        error "Install sha256sum or shasum to verify the download."
    fi
    [ "${actual%% *}" = "$expected" ] || error "SHA-256 mismatch for ${artifact}. Installation aborted."
    rm -f "$manifest"

    chmod +x "$tmp"

    # macOS: remove quarantine flag to prevent Gatekeeper warnings
    # (binary is unsigned; Apple blocks unsigned downloads by default)
    if [ "$os" = "macos" ]; then
        xattr -d com.apple.quarantine "$tmp" 2>/dev/null || true
    fi

    # Check the download before replacing a working installation.
    local version
    version=$("$tmp" --version) || error "Downloaded ${artifact} cannot run. Installation aborted."
    case "$version" in
        "plasmate "[0-9]*.[0-9]*.[0-9]*) ;;
        *) error "Downloaded ${artifact} did not report a Plasmate version. Installation aborted." ;;
    esac
    # Numeric release pins must match the CLI. Moving tags such as nightly can vary.
    case "$TAG" in
        v[0-9]*.[0-9]*.[0-9]*)
            [ "$version" = "plasmate ${TAG#v}" ] ||
                error "Expected plasmate ${TAG#v}, got ${version}. Installation aborted."
            ;;
    esac
    mv "$tmp" "${install_dir}/${BINARY}"
    trap - EXIT

    # macOS: also clear quarantine on final path (belt and suspenders)
    if [ "$os" = "macos" ]; then
        xattr -d com.apple.quarantine "${install_dir}/${BINARY}" 2>/dev/null || true
    fi

    success "Installed ${BINARY} to ${install_dir}/${BINARY}"

    success "Version: ${version}"
    local cli="$BINARY"
    if [ "$(command -v plasmate || true)" != "${install_dir}/${BINARY}" ]; then
        # Quote the directory literally while leaving PATH for the user's shell.
        local quoted_dir
        quoted_dir=$(printf '%s' "$install_dir" | sed "s/'/'\\\\''/g")
        case "$install_dir" in
            *:*)
                # PATH splits on colons even inside a shell-quoted directory.
                cli="'$quoted_dir/$BINARY'"
                info "This directory contains a colon. Run Plasmate by its full path."
                ;;
            *)
                info "Add ${install_dir} to your PATH:"
                info "  export PATH='$quoted_dir':\"\$PATH\""
                ;;
        esac
    fi

    echo ""
    info "Quick start:"
    info "  $cli fetch https://plasmate.app      # One-shot SOM output"
    info "  $cli serve --protocol awp             # Start AWP server on :9222"
    info "  docker run -p 9222:9222 plasmate/browser  # Docker"
    echo ""
    success "Done! Docs: https://github.com/plasmate-labs/plasmate"
}

main "$@"
