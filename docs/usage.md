# Keys and settings

`F1` shows this help inside the app.

## Everywhere

| Key | What it does |
| --- | --- |
| `F1`, or `?` outside the message box | Help |
| `←` `→` | Move between panes |
| `Esc` | Close a popup, cancel a reply, or go back |
| `Ctrl+F` | Filter: chats in the chat list, messages in a conversation |
| `Ctrl+A` | Accounts. In the message box: select all |
| `Ctrl+S` | Settings |
| `Ctrl+X` | Switch photos between blocks and HD |
| `Ctrl+P` | Show or hide the Details pane |
| `Ctrl+Q` or `Ctrl+C` | Quit |

You can click, drag and scroll everything as well.

## Chat list

| Key | What it does |
| --- | --- |
| `↑` `↓` | Choose a chat |
| `Enter` | Open it |
| `PageUp` `PageDown` `Home` `End` | Jump through the list |
| `t` | Open the latest unread thread you are part of |
| `↑` at the top | Open the Threads inbox. `a` switches between your threads and all threads |

`[P]` marks a pinned chat and `[M]` a muted one.

## Messages

| Key | What it does |
| --- | --- |
| `↑` `↓` | Select a message |
| `Enter` | Actions: reply, react, edit, forward, copy, open the photo, view the thread |
| `PageUp` `PageDown` | Scroll. Older messages load when you reach the top |
| Any letter | Start writing |

## Writing

| Key | What it does |
| --- | --- |
| `Enter` | Send |
| `:name` | Insert an emoji, for example `:tada` |
| `@name` | Mention someone |
| `Ctrl+U` | Attach photos, videos or documents, up to 10. You can also drop files on the window |
| `Shift` + arrows | Select text |
| `Ctrl+B` | Bold. With text selected, the **B I S </>** buttons appear on the border |

## Settings

Press `Ctrl+S`. The most useful ones:

| Setting | What it changes |
| --- | --- |
| Inbox style | Order of the chat list: recent activity, people first, groups first, or by account |
| Theme | Default dark, light, high contrast, WhatsApp, Slack |
| Conversation style | The look of each service, or one layout for all of them |
| Image previews | Matrix (blocks) or HD |
| Notifications, Notify for | Off, desktop or in-app; all messages, or direct messages and mentions |
| Sync read status | Whether reading here also clears the badge in the official apps |
| Presence & activity | Online status and activity statistics in the Details pane |

## Pausing notifications

From another terminal, or from a script:

```sh
chat-cli notifications pause 25m   # also 90s, 1h
chat-cli notifications status
chat-cli notifications resume
```
