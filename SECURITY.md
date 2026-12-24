# Security and privacy

## Reporting a vulnerability

Please do not open a public issue. Use
[Report a vulnerability](https://github.com/bogdanr/chat-cli/security/advisories/new)
instead; only the maintainers can see it. Say which version you use and how to
reproduce the problem, and leave out real tokens and messages.

Fixes go into the next release. Older versions do not get separate updates.

## What is stored on your machine

- Your messages, contacts, settings and sign-in tokens, in the
  [data folder](docs/configuration.md#where-your-data-is).
- Downloaded photos and avatars, in `~/.cache/chat-cli`.

These files are **not encrypted**, and chat-cli relies on your system's file
permissions to protect them. Anyone who can read them can read your messages and
use your accounts. On a shared machine, make sure other users cannot open your
home folder, and use disk encryption.

If they may have leaked, unlink the device in WhatsApp under **Settings → Linked
devices**, and revoke the Slack and ClickUp tokens in those services.

## What goes over the network

chat-cli has no analytics and no account of its own. It connects to:

- **WhatsApp, Slack and ClickUp**, for the accounts you add.
- **Websites linked in your messages**, to show link previews. The site sees your
  IP address, as if you had opened the link.
- **`chat-cli.vpn.cafe`**, only while you sign in to Slack with your browser.
  Slack requires an `https` address to return to, so this page forwards your
  browser to chat-cli on your own machine. The one-time code from Slack passes
  through it. The code is useless without your app's client secret, which is
  never sent there.
- **A Bluetooth pairing relay**, only while linking a WhatsApp account that uses a
  passkey.

Voice summaries are off by default. If you turn them on, notifications are passed
to [fono](https://fono.page), which uses the AI provider you set up there.

`chat-cli mcp` makes no network calls unless you start it with `--allow-send`, but
the agent you connect to it sends what it reads to its own provider.
