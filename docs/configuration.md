# Configuration

Accounts and settings are managed inside the app. Flags and environment
variables are there for scripts and unusual setups; `chat-cli --help` lists all
of them.

## Choosing which services start

With no flags, chat-cli starts Slack, WhatsApp and any account you added. Naming
a service starts only the ones you name:

```sh
chat-cli --slack
chat-cli --whatsapp
chat-cli --clickup
```

## Slack workspaces

Several workspaces in one command:

```sh
chat-cli \
  --slack-workspace-profile 'label=Team Alpha,auth=user-oauth,user_token=xoxp-alpha' \
  --slack-workspace-profile 'label=Team Beta,auth=bot-token,bot_token=xoxb-beta'
```

Or from a file, which keeps the tokens out of your shell history:

```toml
# slack-workspaces.toml
[[workspaces]]
workspace = "Engineering"
auth_mode = "read-only-oauth"
user_token = "xoxp-engineering"

[[workspaces]]
workspace = "Ops"
auth_mode = "bot-token"
bot_token = "xoxb-ops"
```

```sh
chat-cli --slack-workspaces-file slack-workspaces.toml
```

## ClickUp

```sh
export CHAT_CLI_CLICKUP_TOKEN=pk_...
chat-cli --clickup
```

If the token can reach more than one workspace, also pass
`--clickup-workspace-id`.

## WhatsApp

`--whatsapp-sync` sets how much history to keep from the first sync: `all`,
`today` (the default) or `none`.

While chat-cli runs, your contacts may see you as online, as with WhatsApp Web.
`CHATCLI_WHATSAPP_NO_PRESENCE=1` turns that off, but WhatsApp may then unlink the
device after a while.

## Where your data is

| System | Folder |
| --- | --- |
| Linux | `~/.local/share/chat-cli` |
| macOS | `~/Library/Application Support/chat-cli` |
| Windows | `%APPDATA%\chat-cli\data` |

`chat-cli.db` holds your messages, settings and accounts. `chat-cli-whatsapp.db`
holds the WhatsApp session. Versions up to 0.7.0 created that second file in the
folder you started chat-cli from. If one is there, it is still used; quit
chat-cli and move it, together with any files whose names start the same way,
into the data folder to make it work from everywhere.

`--db <path>` and `--whatsapp-db <path>` point to other files.

Downloaded photos and avatars are in `~/.cache/chat-cli`.

## Debug log

Logging is off by default. To record one for a bug report:

```sh
chat-cli --log-file chat-cli.log
```

The log can contain names, chat ids and message details. Read it before you
share it.
