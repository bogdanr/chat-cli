# Connecting your accounts

Run `chat-cli` and the Slack and WhatsApp setup is there on first start. Press
`Ctrl+A` at any time to add an account, or to show only one account's chats.

## WhatsApp

1. On your phone, open WhatsApp and go to **Settings → Linked devices → Link a
   device**.
2. Scan the QR code that chat-cli shows.

chat-cli is now one of your linked devices, like WhatsApp Web, and keeps working
when your phone is offline.

**If your account uses a passkey,** the phone asks you to scan a second QR code.
This step runs over Bluetooth and currently works on Linux only, with Bluetooth
turned on and the phone nearby.

**History:** by default, only today's messages are kept from the history your
phone sends when you link it. To keep everything it sends, link it while running:

```sh
chat-cli --whatsapp-sync all
```

> WhatsApp has no official API for personal accounts. chat-cli uses the
> unofficial [whatsmeow](https://github.com/tulir/whatsmeow) library. WhatsApp's
> terms do not allow unofficial clients, and it can restrict accounts that use
> them.

## Slack

You connect through a small Slack app that belongs to your own workspace.
chat-cli fills in its settings for you.

1. Choose Slack in the account setup and pick **User OAuth**. Your browser opens
   Slack's "create app" page with the name and permissions already filled in.
2. Pick your workspace and create the app.
3. In Slack, open **Basic Information** and copy the **Client ID** and **Client
   Secret** into chat-cli.
4. Submit. Your browser opens once more to ask for your permission, and chat-cli
   signs you in.

**To receive messages instantly,** also create an app-level token: **Basic
Information → App-Level Tokens → Generate**, with the `connections:write` scope.
Paste the `xapp-...` value into the **App token** field. Without it chat-cli
checks Slack for new messages every few seconds.

**If your workspace needs an admin to approve apps,** Slack tells you so in step 2
or 4. Sign in again once it is approved.

**More workspaces:** choose **Add another Slack workspace**. Each one has its own
app and sign-in.

### Other ways to sign in to Slack

| Mode | Use it when |
| --- | --- |
| User OAuth | You want to read and write as yourself. This is the default |
| User OAuth, read-only | You only want to read |
| Bot token | Your admin gave you an approved bot (`xoxb-...`) |
| Imported token | You already have a user token (`xoxp-...`) |
| Incoming webhook | You only want to post text to one channel |

## ClickUp

1. In ClickUp, open **Settings → Apps** and generate a personal API token. It
   starts with `pk_`.
2. In chat-cli, press `Ctrl+A`, add ClickUp, and paste the token.

Channels, direct messages and group messages all appear. ClickUp offers no live
feed for chat, so chat-cli checks for new messages every 15 seconds. It also has
no way to mark a channel as read from outside, so reading in chat-cli does not
clear the badge in ClickUp.

## Several accounts from the command line

See [configuration](configuration.md#slack-workspaces) for connecting several
Slack workspaces from flags or a file.
