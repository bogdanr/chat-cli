# Changelog

What changed for people who use chat-cli. Newest first.

## 0.8.1 - 2026-12-25

- The `linux-musl` binary, used on Alpine and on systems with an older glibc,
  no longer crashes right after it starts.
- Much less memory after browsing chats with photos, most of all on Linux.
- Shorter pauses when you open a chat, if you have many Slack threads.

## 0.8.0 - 2026-12-24

### Added

- **Install with one line** on Linux, macOS and Windows. Run it again to update.
- **`chat-cli demo`** opens the app on sample chats, without an account and
  without touching your own data.
- **`chat-cli mcp`** lets an AI agent read and search your chats from the local
  database. Sending is off unless you start it with `--allow-send` (Slack only).
- **New Details pane:** who the chat is with, recent photos you can click to
  open, shared links and files, and members. `Ctrl+P` hides it.
- Lines between days, and a "New messages" line where the unread ones start.
- Several photos in a row are shown side by side.

### Changed

- **More compact conversations:** time, edits and read receipts sit in the bubble's
  border, messages from one person are stacked, and quotes take a single line.
- Replying to a WhatsApp Status goes privately to the person who posted it.
- People you expanded in WhatsApp Status fold again when you leave it.
- The WhatsApp session is kept in the data folder, so chat-cli finds it from any
  folder. An existing session file in the current folder is still used.

### Fixed

- Pane borders broken by some emoji in kitty.
- Raw link and mention markup in the chat list previews.

## 0.7.0 - 2026-12-06

- Voice summaries can be switched on from the status bar, which also offers to
  install fono when it is missing.
- WhatsApp Status is grouped by person, with larger previews.
- Click in the message box to place the cursor.
- Copied text stays on the clipboard on X11 and Wayland, and copying works over
  SSH.
- Fixes for poll votes, and faster image previews.

## 0.6.1 - 2026-11-17

- WhatsApp groups keep their names instead of turning into numbers.
- Search ignores accents, so "invatat" finds "Învățat".

## 0.6.0 - 2026-11-17

- Member profiles, with presence, last seen, statistics and a private nickname or
  note.
- Reading a chat here clears it in WhatsApp and Slack, and the other way around.
- WhatsApp replies show the message they answer.
- WhatsApp recovers by itself when it rejects an outdated client version, and
  tells you why when it disconnects.

## 0.5.0 - 2026-10-05

- Edit sent messages in WhatsApp, Slack and ClickUp.
- Select, format and bold text while writing.
- People with the same name can be told apart when you mention them.

## 0.4.0 - 2026-09-25

- Attach photos, videos and documents, with a file picker or by dropping them on
  the window.
- Videos show a poster frame and duration, and GIFs play in place.
- Mention people with `@name`.
- Much faster start and exit.

## 0.3.0 - 2026-09-02

- ClickUp Chat: channels, direct messages and group messages.

## 0.2.1 - 2026-07-21

- WhatsApp chats no longer come back as unread after a restart.
- A failed send keeps your text and shows the reason, instead of closing the app.
- WhatsApp stickers in WebP format are shown.

## 0.2.0 - 2026-07-03

- Link WhatsApp accounts that are protected by a passkey (Linux).
- Messages you already read no longer raise notifications again.
- Lower CPU use, and names instead of numbers in WhatsApp mentions.
- Fuller conversation details, and optional spoken summaries of notifications.

## 0.1.1 - 2026-06-12 and 0.1.0 - 2026-06-10

- First versions, for WhatsApp and Slack.
