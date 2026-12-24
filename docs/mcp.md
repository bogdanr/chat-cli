# Your chats for AI agents

`chat-cli mcp` is a [Model Context Protocol](https://modelcontextprotocol.io)
server. It lets an agent answer questions such as "what did I miss today?" or
"what did we decide about the release?" from your own chats.

It reads chat-cli's local database and nothing else: it opens the file read-only,
makes no network calls, and never marks a message as read. Keep chat-cli running
so the data stays current.

> What the agent reads goes to whichever AI provider that agent uses. Connect
> only an agent you would trust with your messages.

## Set it up

Claude Code:

```sh
claude mcp add chat-cli -- chat-cli mcp
```

Most other agents take a JSON entry like this one:

```json
{
  "mcpServers": {
    "chat-cli": {
      "command": "chat-cli",
      "args": ["mcp"]
    }
  }
}
```

If the agent cannot find `chat-cli`, use its full path, which `command -v
chat-cli` prints. If you start chat-cli with `--db`, pass the same file here:
`chat-cli --db <path> mcp`.

## Tools

| Tool | What it does |
| --- | --- |
| `inbox` | Unread chats across all accounts, with unread and mention counts |
| `list_chats` | Your chats by latest activity, filtered by name or kind |
| `read_messages` | The latest messages of one chat, with the unread ones marked |
| `search_messages` | Search by text, or list the messages that mention you |

Only messages chat-cli has already synced can be found.

## Letting it send

Sending is off by default. With `--allow-send` the agent also gets a
`send_message` tool, which posts as you, in Slack only:

```sh
claude mcp add chat-cli -- chat-cli mcp --allow-send
```

The tool's instructions tell the agent to send only text you approved word for
word. That is an instruction, not a safeguard, so keep your agent's own
permission prompts on for this tool.
