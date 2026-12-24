#!/bin/sh
# Installs or updates chat-cli on Linux and macOS:
#
#   curl -fsSL https://raw.githubusercontent.com/bogdanr/chat-cli/master/install.sh | sh
#
# It downloads the prebuilt binary for this machine from GitHub Releases, checks
# its SHA-256, and puts it in /usr/local/bin (as root) or ~/.local/bin
# (otherwise). It never calls sudo and never edits your shell files.
#
# Optional environment variables:
#   CHAT_CLI_VERSION      a release such as 0.7.0 (default: the latest)
#   CHAT_CLI_INSTALL_DIR  where to put the binary
#   CHAT_CLI_TARGET       x86_64-linux-gnu, x86_64-linux-musl, aarch64-macos
#                         or x86_64-macos (default: detected)

set -eu

REPO="https://github.com/bogdanr/chat-cli"

say() { printf '%s\n' "$*"; }
fail() {
    printf 'error: %s\n' "$*" >&2
    exit 1
}
have() { command -v "$1" >/dev/null 2>&1; }

# The glibc build needs the glibc it was built against (2.35) or newer; the
# musl build is self-contained and runs on any other x86_64 Linux.
linux_libc() {
    version=$(getconf GNU_LIBC_VERSION 2>/dev/null | awk '{print $2}') || version=""
    major=${version%%.*}
    minor=${version#*.}
    minor=${minor%%.*}
    case "$major$minor" in
        '' | *[!0-9]*) say musl ;;
        *)
            if [ "$major" -gt 2 ] || { [ "$major" -eq 2 ] && [ "$minor" -ge 35 ]; }; then
                say gnu
            else
                say musl
            fi
            ;;
    esac
}

detect_target() {
    os=$(uname -s)
    arch=$(uname -m)
    # A shell running under Rosetta reports x86_64 on Apple silicon.
    if [ "$os" = Darwin ] && [ "$(sysctl -n hw.optional.arm64 2>/dev/null || true)" = 1 ]; then
        arch=arm64
    fi
    case "$os/$arch" in
        Linux/x86_64 | Linux/amd64) say "x86_64-linux-$(linux_libc)" ;;
        Darwin/arm64 | Darwin/aarch64) say aarch64-macos ;;
        Darwin/x86_64) say x86_64-macos ;;
        MINGW*/* | MSYS*/* | CYGWIN*/*)
            fail "on Windows, run this in PowerShell instead:
  irm https://raw.githubusercontent.com/bogdanr/chat-cli/master/install.ps1 | iex"
            ;;
        *)
            fail "there is no prebuilt binary for $os $arch yet. To build it yourself, see
  $REPO/blob/master/CONTRIBUTING.md"
            ;;
    esac
}

download() {
    if have curl; then
        curl -fsSL --proto '=https' --retry 3 -o "$2" "$1"
    elif have wget; then
        wget -q -O "$2" "$1"
    else
        fail "curl or wget is required"
    fi || fail "could not download $1"
}

sha256_of() {
    if have sha256sum; then
        sha256sum "$1"
    elif have shasum; then
        shasum -a 256 "$1"
    else
        fail "sha256sum or shasum is required to check the download"
    fi | awk '{print $1}'
}

# Everything runs from here, so a download of this script that is cut short
# does nothing.
main() {
    have tar || fail "tar is required"

    target=${CHAT_CLI_TARGET:-$(detect_target)}
    case "$target" in
        *-linux-*) checksums=chat-cli-linux.sha256 ;;
        *) checksums=chat-cli-$target.sha256 ;;
    esac

    version=${CHAT_CLI_VERSION:-latest}
    if [ "$version" = latest ]; then
        base="$REPO/releases/latest/download"
    else
        base="$REPO/releases/download/v${version#v}"
    fi

    if [ -n "${CHAT_CLI_INSTALL_DIR:-}" ]; then
        dir=$CHAT_CLI_INSTALL_DIR
    elif [ "$(id -u)" = 0 ]; then
        dir=/usr/local/bin
    else
        dir=${HOME:?HOME is not set}/.local/bin
    fi

    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    trap 'exit 1' HUP INT TERM

    archive=chat-cli-$target.tar.gz
    say "Downloading chat-cli ($version, $target)..."
    download "$base/$archive" "$tmp/$archive"
    download "$base/$checksums" "$tmp/checksums"

    expected=$(awk -v file="$archive" '$2 == file || $2 == "*" file {print $1}' "$tmp/checksums")
    [ -n "$expected" ] || fail "$checksums does not list $archive"
    actual=$(sha256_of "$tmp/$archive")
    [ "$expected" = "$actual" ] || fail "checksum mismatch for $archive
  expected $expected
  got      $actual"

    tar -xzf "$tmp/$archive" -C "$tmp"
    new=$tmp/chat-cli-$target/chat-cli
    chmod 755 "$new"
    installed=$("$new" --version) || fail "the downloaded binary does not run on this machine"

    mkdir -p "$dir" || fail "cannot create $dir; set CHAT_CLI_INSTALL_DIR to another folder"
    # Copy next to the old binary, then rename over it: this also works while
    # chat-cli is running.
    { cp "$new" "$dir/.chat-cli.new" && mv -f "$dir/.chat-cli.new" "$dir/chat-cli"; } ||
        fail "cannot write to $dir; set CHAT_CLI_INSTALL_DIR to another folder"

    say "Installed $installed to $dir/chat-cli"
    say ""
    case ":$PATH:" in
        *":$dir:"*)
            found=$(command -v chat-cli || true)
            if [ -n "$found" ] && [ "$found" != "$dir/chat-cli" ]; then
                say "Note: another chat-cli comes first on your PATH: $found"
                say ""
            fi
            ;;
        *)
            say "$dir is not on your PATH yet. Add this line to your shell profile:"
            say "  export PATH=\"$dir:\$PATH\""
            say ""
            ;;
    esac
    say "Start it:            chat-cli"
    if "$dir/chat-cli" demo --help >/dev/null 2>&1; then
        say "Look around first:   chat-cli demo"
    fi
}

main "$@"
