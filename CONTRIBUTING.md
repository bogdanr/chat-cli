# Contributing

Bug reports, ideas and pull requests are welcome. For anything larger than a fix,
please open an issue first so we can agree on the direction.

## Build and run

You need a recent stable [Rust](https://rustup.rs), [Go](https://go.dev/dl/) 1.26
or newer, and a C compiler. Go is there for the WhatsApp bridge, which is
compiled and linked in automatically.

```sh
git clone https://github.com/bogdanr/chat-cli
cd chat-cli
cargo run -p chat-cli -- demo
```

`demo` runs on sample chats, so you can work on most of the interface without
connecting an account.

## Before you open a pull request

CI runs these, so run them first:

```sh
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

If you touched the WhatsApp bridge:

```sh
cd crates/providers/whatsapp/go && go test ./...
```

Keep each pull request to one change, and add a test when you fix a bug.

## Finding your way around

| Path | What is there |
| --- | --- |
| `crates/chat-cli` | Command line, and wiring the services together |
| `crates/core` | Shared types, the `Provider` trait, and the demo data |
| `crates/tui` | The interface |
| `crates/storage` | SQLite database and settings |
| `crates/providers/slack` | Slack: sign-in, Web API, Socket Mode |
| `crates/providers/whatsapp` | WhatsApp, with the Go bridge in `go/` |
| `crates/providers/clickup` | ClickUp Chat |
| `crates/notify` | Desktop notifications |
| `crates/mcp` | MCP server |

[AGENTS.md](AGENTS.md) has the rules the code follows. The one that matters most:
the interface never waits. No database reads, network calls or image decoding
while handling input or drawing.

To support another chat service, implement `Provider` from
`crates/core/src/provider.rs`. The ClickUp crate is the smallest example.

## Updating the screenshots

The pictures in the README are made from the demo, never from real chats:

```sh
cargo build --release -p chat-cli && scripts/screenshots.sh
```

## Releasing

1. Move the notes under **Unreleased** in `CHANGELOG.md` to a new version.
2. Set the same version in `Cargo.toml` and update `Cargo.lock`.
3. Commit as `release: vX.Y.Z`, tag it `vX.Y.Z`, and push both.

The release workflow builds the binaries, takes the release notes from
`CHANGELOG.md`, and publishes to crates.io.
