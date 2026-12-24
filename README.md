<div align="center">

# chat-cli

**WhatsApp, Slack and ClickUp in one terminal inbox.**

[![Release](https://img.shields.io/github/v/release/bogdanr/chat-cli?color=a5b4fc)](https://github.com/bogdanr/chat-cli/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/bogdanr/chat-cli/ci.yml?branch=master&label=ci)](https://github.com/bogdanr/chat-cli/actions/workflows/ci.yml)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue)](https://github.com/bogdanr/chat-cli/blob/master/LICENSE)
![Linux, macOS, Windows](https://img.shields.io/badge/Linux%20%C2%B7%20macOS%20%C2%B7%20Windows-lightgrey)

<img alt="Browsing chats, sending a message with an emoji, and opening a Slack thread in chat-cli" src="https://raw.githubusercontent.com/bogdanr/chat-cli/master/assets/demo.gif" width="100%">

</div>

Read and answer all your chats from one window, with the keyboard or the mouse.
Photos, reactions, polls and threads show up right in the terminal, and your
history stays in a database on your own machine.

## Install

**Linux and macOS**

```sh
curl -fsSL https://raw.githubusercontent.com/bogdanr/chat-cli/master/install.sh | sh
```

**Windows** (PowerShell)

```powershell
irm https://raw.githubusercontent.com/bogdanr/chat-cli/master/install.ps1 | iex
```

Run the same line again to update. The scripts check the download's SHA-256 and
need no administrator rights. You can read them first
([install.sh](https://github.com/bogdanr/chat-cli/blob/master/install.sh),
[install.ps1](https://github.com/bogdanr/chat-cli/blob/master/install.ps1)), or
use one of the [other ways to install](https://github.com/bogdanr/chat-cli/blob/master/docs/install.md).

## Try it without an account

```sh
chat-cli demo
```

This opens the real app on sample chats. Nothing is connected, and nothing you do
there is kept.

When you are ready for your own chats, run `chat-cli` and follow the setup:

- **WhatsApp:** scan a QR code with your phone, as you would for WhatsApp Web.
- **Slack:** chat-cli opens Slack with an app already filled in for your
  workspace. You create it, copy two values back, and sign in.
- **ClickUp:** press `Ctrl+A` and paste a personal API token.

The [account guide](https://github.com/bogdanr/chat-cli/blob/master/docs/accounts.md)
walks through each one.

## What you get

### Conversations that look like conversations

Photos, polls, reactions, quoted replies, edits and read receipts, with the
people and shared photos of the chat beside them. Terminals that support images,
such as kitty, WezTerm, Ghostty and iTerm2, show real photos; the others get a
blocky preview. `Ctrl+X` switches between the two.

<img alt="A WhatsApp group with a poll, reactions and an inline photo, next to its shared photos and members" src="https://raw.githubusercontent.com/bogdanr/chat-cli/master/assets/conversation.png" width="100%">

### Threads next to the channel

Open a Slack or ClickUp thread without losing your place. Messages from apps
keep their fields and buttons.

<img alt="A Slack channel with one of its threads open in the side pane" src="https://raw.githubusercontent.com/bogdanr/chat-cli/master/assets/thread.png" width="100%">

### Notifications you control

Get notified for everything, or only for direct messages and mentions. When you
need quiet, `chat-cli notifications pause 25m` holds them for 25 minutes.

### Your chats, for your AI agent

`chat-cli mcp` lets an agent such as Claude list your unread chats, read a
conversation or search your messages. It reads the local database only: it makes
no network calls and never marks anything as read. Sending is off unless you
allow it.

```sh
claude mcp add chat-cli -- chat-cli mcp
```

[More about the MCP server](https://github.com/bogdanr/chat-cli/blob/master/docs/mcp.md)

### Themes

Light, high contrast, WhatsApp and Slack, besides the default dark one. They keep
your terminal's own background, so pick Light in a light terminal. Press `Ctrl+S`
to change it.

<img alt="Four themes: light, high contrast, WhatsApp and Slack" src="https://raw.githubusercontent.com/bogdanr/chat-cli/master/assets/themes.png" width="100%">

## What works where

| | WhatsApp | Slack | ClickUp |
| --- | --- | --- | --- |
| New messages arrive | instantly | instantly with an app-level token, otherwise checked every few seconds | checked every 15 seconds |
| Send text, emoji and @mentions | ✓ | ✓ | ✓ |
| React to messages | ✓ | ✓ | ✓ |
| Edit sent messages | within 20 minutes | ✓ | ✓ |
| Send photos, videos and files | ✓ | ✓ | – |
| Threads | quoted replies | ✓ | ✓ |
| Vote in polls | ✓ | – | – |
| Reading here clears the badge in the official app | ✓ | ✓ | – |

Voice and video calls are not supported.

## The keys to know

| Key | What it does |
| --- | --- |
| `↑` `↓` `Enter` | Choose and open a chat, or select a message and act on it |
| `←` `→` | Move between panes |
| Any letter | Start typing a message |
| `:name` / `@name` | Insert an emoji / mention someone |
| `Ctrl+F` | Filter chats or messages |
| `Ctrl+A` | Accounts |
| `F1` | Help, with every other key |

The mouse works everywhere too.
[All keys and settings](https://github.com/bogdanr/chat-cli/blob/master/docs/usage.md)

## Good to know before you connect

- **WhatsApp has no official API for personal accounts.** chat-cli links as a
  companion device through [whatsmeow](https://github.com/tulir/whatsmeow), an
  unofficial client library. WhatsApp's terms do not allow unofficial clients,
  and it can restrict accounts that use them.
- **Your data stays with you.** Messages and sign-in tokens are kept on your
  machine, unencrypted, and there is no analytics. See
  [what is stored and what goes over the network](https://github.com/bogdanr/chat-cli/blob/master/SECURITY.md).
- **chat-cli is not affiliated** with WhatsApp, Slack or ClickUp.

## Contributing

Bug reports and pull requests are welcome.
[CONTRIBUTING.md](https://github.com/bogdanr/chat-cli/blob/master/CONTRIBUTING.md)
covers building from source, and
[CHANGELOG.md](https://github.com/bogdanr/chat-cli/blob/master/CHANGELOG.md)
lists what changed in each version.

Licensed under [GPL-3.0](https://github.com/bogdanr/chat-cli/blob/master/LICENSE).
