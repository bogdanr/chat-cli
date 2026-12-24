# Installing chat-cli

## The one-line install

Linux and macOS:

```sh
curl -fsSL https://raw.githubusercontent.com/bogdanr/chat-cli/master/install.sh | sh
```

Windows, in PowerShell:

```powershell
irm https://raw.githubusercontent.com/bogdanr/chat-cli/master/install.ps1 | iex
```

The scripts download the binary for your machine from the
[latest release](https://github.com/bogdanr/chat-cli/releases/latest), check its
SHA-256, and put it here:

| System | Folder |
| --- | --- |
| Linux, macOS | `~/.local/bin`, or `/usr/local/bin` when run as root |
| Windows | `%LOCALAPPDATA%\Programs\chat-cli`, which is also added to your user `PATH` |

On Linux and macOS, the script tells you if the folder is not on your `PATH` yet
and prints the line to add.

Set these variables to change what it does:

| Variable | Meaning |
| --- | --- |
| `CHAT_CLI_VERSION` | Install this release, such as `0.7.0`, instead of the latest |
| `CHAT_CLI_INSTALL_DIR` | Install into this folder |

```sh
curl -fsSL https://raw.githubusercontent.com/bogdanr/chat-cli/master/install.sh | CHAT_CLI_INSTALL_DIR=~/bin sh
```

## With cargo-binstall

[cargo-binstall](https://github.com/cargo-bins/cargo-binstall) fetches the same
prebuilt binary:

```sh
cargo binstall chat-cli
```

Plain `cargo install chat-cli` does not work: the package on crates.io only tells
cargo-binstall where the binaries are.

## By hand

Download the archive for your system from the
[releases page](https://github.com/bogdanr/chat-cli/releases), unpack it, and
move `chat-cli` to a folder on your `PATH`.

| System | Archive |
| --- | --- |
| Linux x86_64, glibc 2.35 or newer | `chat-cli-x86_64-linux-gnu.tar.gz` |
| Linux x86_64, any other | `chat-cli-x86_64-linux-musl.tar.gz` |
| macOS, Apple silicon | `chat-cli-aarch64-macos.tar.gz` |
| macOS, Intel | `chat-cli-x86_64-macos.tar.gz` |
| Windows x86_64 | `chat-cli-x86_64-windows.zip` |

The macOS binaries are not notarized. If you download one with a browser, macOS
blocks it until you run `xattr -d com.apple.quarantine chat-cli`. The one-line
install is not affected.

There are no binaries for Linux on ARM yet. You can
[build from source](../CONTRIBUTING.md#build-and-run) there.

## Optional extras

- **ffmpeg** gives videos a sharp poster frame, duration and size, and plays GIFs
  in place. Without it you see the small thumbnail that came with the message.
- **A terminal with image support**, such as kitty, WezTerm, Ghostty or iTerm2,
  shows real photos instead of blocks.

## Uninstall

Delete the `chat-cli` binary. To also delete your local messages and sign-ins,
remove the [data folder](configuration.md#where-your-data-is). Unlink the device
in WhatsApp under **Settings → Linked devices**.
