//! Model Context Protocol server exposing chat-cli accounts as agent tools.
//!
//! The server speaks MCP over stdio (newline-delimited JSON-RPC 2.0) and is
//! deliberately provider-agnostic: it only uses the [`Provider`] trait, so any
//! connected account (Slack today) can be listed, read, and written through
//! the same tools. It never touches the TUI or local storage.

use anyhow::{Context, Result, anyhow, bail};
use chat_core::{
    Card, Chat, ChatId, ChatKind, Content, DiscoveryResultKind, Message, OutboundContent,
    PlatformData, Provider, Sender, SlackData, fold_for_search, markup::chat_markup_to_markdown,
};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    sync::mpsc,
};

/// Protocol revisions this server can speak, newest first.
const SUPPORTED_PROTOCOL_VERSIONS: &[&str] =
    &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const DEFAULT_CHAT_LIMIT: usize = 50;
const MAX_CHAT_LIMIT: usize = 500;
const DEFAULT_DESTINATION_LIMIT: usize = 20;
const MAX_DESTINATION_LIMIT: usize = 100;
const DEFAULT_MESSAGE_LIMIT: usize = 30;
const MAX_MESSAGE_LIMIT: usize = 200;

// JSON-RPC error codes.
const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

pub type SharedProvider = Arc<dyn Provider>;

#[derive(Clone, Debug)]
pub struct ServerOptions {
    /// Hide and refuse every tool that changes state on the platform.
    pub read_only: bool,
    pub server_name: String,
    pub server_version: String,
}

impl Default for ServerOptions {
    fn default() -> Self {
        Self {
            read_only: false,
            server_name: "chat-cli".to_owned(),
            server_version: env!("CARGO_PKG_VERSION").to_owned(),
        }
    }
}

pub struct McpServer {
    providers: Vec<SharedProvider>,
    options: ServerOptions,
}

impl McpServer {
    pub fn new(providers: Vec<SharedProvider>, options: ServerOptions) -> Self {
        Self { providers, options }
    }

    /// Serve MCP on stdin/stdout until stdin closes. Requests are handled
    /// concurrently so a slow platform call never blocks pings or other tools.
    pub async fn serve_stdio(self: Arc<Self>) -> Result<()> {
        let (tx, mut rx) = mpsc::unbounded_channel::<String>();
        let writer = tokio::spawn(async move {
            let mut stdout = tokio::io::stdout();
            while let Some(line) = rx.recv().await {
                if stdout.write_all(line.as_bytes()).await.is_err()
                    || stdout.write_all(b"\n").await.is_err()
                    || stdout.flush().await.is_err()
                {
                    break;
                }
            }
        });

        let mut lines = BufReader::new(tokio::io::stdin()).lines();
        while let Some(line) = lines.next_line().await.context("reading MCP stdin")? {
            if line.trim().is_empty() {
                continue;
            }
            let server = Arc::clone(&self);
            let tx = tx.clone();
            tokio::spawn(async move {
                if let Some(response) = server.handle_line(&line).await {
                    let _ = tx.send(response);
                }
            });
        }
        drop(tx);
        let _ = writer.await;
        Ok(())
    }

    /// Handle one JSON-RPC line. Returns the serialized response, or `None`
    /// for notifications.
    pub async fn handle_line(&self, line: &str) -> Option<String> {
        let request: Value = match serde_json::from_str(line) {
            Ok(value) => value,
            Err(error) => {
                return Some(error_response(
                    Value::Null,
                    PARSE_ERROR,
                    &format!("parse error: {error}"),
                ));
            }
        };
        let id = request.get("id").cloned();
        let Some(method) = request.get("method").and_then(Value::as_str) else {
            // Responses to server-initiated requests are not used; ignore them.
            return id
                .filter(|_| request.get("result").is_none() && request.get("error").is_none())
                .map(|id| error_response(id, INVALID_REQUEST, "missing method"));
        };
        let params = request.get("params").cloned().unwrap_or(Value::Null);
        let id = id?;

        let outcome = match method {
            "initialize" => Ok(self.initialize(&params)),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": self.tool_definitions() })),
            "tools/call" => self.call_tool(&params).await,
            _ => Err((METHOD_NOT_FOUND, format!("method not found: {method}"))),
        };
        Some(match outcome {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string(),
            Err((code, message)) => error_response(id, code, &message),
        })
    }

    fn initialize(&self, params: &Value) -> Value {
        let requested = params.get("protocolVersion").and_then(Value::as_str);
        let version = requested
            .filter(|requested| SUPPORTED_PROTOCOL_VERSIONS.contains(requested))
            .unwrap_or(SUPPORTED_PROTOCOL_VERSIONS[0]);
        json!({
            "protocolVersion": version,
            "capabilities": { "tools": { "listChanged": false } },
            "serverInfo": {
                "name": self.options.server_name,
                "version": self.options.server_version,
            },
            "instructions": self.instructions(),
        })
    }

    fn instructions(&self) -> String {
        let mut text = String::from(
            "Tools for the chat accounts connected in chat-cli (the user's own identity). \
             Use list_accounts first, then list_chats or find_destinations to get a chat_id, \
             then read_messages.",
        );
        if !self.options.read_only {
            text.push_str(
                " send_message posts as the user: only send what the user explicitly asked \
                 for, and show them the exact text first.",
            );
        }
        text
    }

    fn tool_definitions(&self) -> Vec<Value> {
        let account = json!({
            "type": "string",
            "description": "Account id or name from list_accounts. Optional when only one account is connected."
        });
        let mut tools = vec![
            json!({
                "name": "list_accounts",
                "description": "List the chat accounts (e.g. Slack workspaces) connected in chat-cli.",
                "inputSchema": { "type": "object", "properties": {} },
                "annotations": { "readOnlyHint": true },
            }),
            json!({
                "name": "list_chats",
                "description": "List conversations the user is in (channels, DMs, group DMs), most recently active first.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "account": account,
                        "query": { "type": "string", "description": "Only chats whose name contains this text (case and accent insensitive)." },
                        "limit": { "type": "integer", "minimum": 1, "maximum": MAX_CHAT_LIMIT, "default": DEFAULT_CHAT_LIMIT },
                    },
                },
                "annotations": { "readOnlyHint": true },
            }),
            json!({
                "name": "find_destinations",
                "description": "Search channels and people by name, including channels the user has not joined. Results with a chat_id can be read or messaged.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "account": account,
                        "query": { "type": "string", "description": "Name to search for." },
                        "limit": { "type": "integer", "minimum": 1, "maximum": MAX_DESTINATION_LIMIT, "default": DEFAULT_DESTINATION_LIMIT },
                    },
                    "required": ["query"],
                },
                "annotations": { "readOnlyHint": true },
            }),
            json!({
                "name": "read_messages",
                "description": "Read recent messages in a chat, oldest first. Thread replies are included and carry a thread_id; pass thread_id to read just one thread.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "account": account,
                        "chat_id": { "type": "string", "description": "Chat id from list_chats or find_destinations." },
                        "limit": { "type": "integer", "minimum": 1, "maximum": MAX_MESSAGE_LIMIT, "default": DEFAULT_MESSAGE_LIMIT },
                        "before": { "type": "string", "description": "RFC 3339 timestamp; only return messages older than this (for paging back)." },
                        "thread_id": { "type": "string", "description": "Only return the thread rooted at this message id." },
                    },
                    "required": ["chat_id"],
                },
                "annotations": { "readOnlyHint": true },
            }),
        ];
        if !self.options.read_only {
            tools.push(json!({
                "name": "send_message",
                "description": "Send a text message as the user. Markdown is converted to the platform's formatting. Pass thread_id to reply in a thread.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "account": account,
                        "chat_id": { "type": "string", "description": "Chat id from list_chats or find_destinations." },
                        "text": { "type": "string", "description": "Message text (Markdown)." },
                        "thread_id": { "type": "string", "description": "Message id of the thread root to reply to." },
                    },
                    "required": ["chat_id", "text"],
                },
                "annotations": { "readOnlyHint": false, "destructiveHint": false, "openWorldHint": true },
            }));
        }
        tools
    }

    async fn call_tool(&self, params: &Value) -> std::result::Result<Value, (i64, String)> {
        let name = params
            .get("name")
            .and_then(Value::as_str)
            .ok_or((INVALID_PARAMS, "missing tool name".to_owned()))?;
        let arguments = params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let result = match name {
            "list_accounts" => Ok(self.list_accounts()),
            "list_chats" => self.list_chats(&arguments).await,
            "find_destinations" => self.find_destinations(&arguments).await,
            "read_messages" => self.read_messages(&arguments).await,
            "send_message" if !self.options.read_only => self.send_message(&arguments).await,
            _ => return Err((INVALID_PARAMS, format!("unknown tool: {name}"))),
        };
        Ok(match result {
            Ok(value) => json!({
                "content": [{ "type": "text", "text": value.to_string() }],
                "structuredContent": value,
                "isError": false,
            }),
            Err(error) => json!({
                "content": [{ "type": "text", "text": format!("{error:#}") }],
                "isError": true,
            }),
        })
    }

    fn list_accounts(&self) -> Value {
        let accounts = self
            .providers
            .iter()
            .map(|provider| {
                let account = provider.account_info();
                json!({
                    "id": account.id.as_ref(),
                    "name": account.display_name.as_ref(),
                    "platform": platform_label(&provider.platform()),
                    "connected": provider.is_connected(),
                    "can_send": !self.options.read_only
                        && provider.is_connected()
                        && provider.outbound_capabilities().text,
                })
            })
            .collect::<Vec<_>>();
        json!({ "accounts": accounts })
    }

    async fn list_chats(&self, arguments: &Value) -> Result<Value> {
        let provider = self.resolve_account(arguments)?;
        let limit = limit_arg(arguments, DEFAULT_CHAT_LIMIT, MAX_CHAT_LIMIT)?;
        let query = optional_str(arguments, "query")?.map(fold_for_search);
        let chats = provider.chats().await?;
        let total = chats.len();
        let chats = chats
            .into_iter()
            .filter(|chat| {
                query
                    .as_deref()
                    .is_none_or(|query| fold_for_search(&chat.name).contains(query))
            })
            .take(limit)
            .map(|chat| chat_json(&chat))
            .collect::<Vec<_>>();
        Ok(json!({
            "account": provider.id().as_ref(),
            "total_chats": total,
            "chats": chats,
        }))
    }

    async fn find_destinations(&self, arguments: &Value) -> Result<Value> {
        let provider = self.resolve_account(arguments)?;
        let query = required_str(arguments, "query")?;
        let limit = limit_arg(arguments, DEFAULT_DESTINATION_LIMIT, MAX_DESTINATION_LIMIT)?;
        let results = provider
            .discover_destinations(query, limit)
            .await?
            .into_iter()
            .map(|result| {
                json!({
                    "chat_id": result.chat_id.as_deref(),
                    "platform_id": result.platform_id.as_ref(),
                    "name": result.label.as_ref(),
                    "kind": discovery_kind_label(result.kind),
                    "detail": result.subtitle.as_deref(),
                    "joined": matches!(result.membership, chat_core::ChatMembership::Joined),
                })
            })
            .collect::<Vec<_>>();
        Ok(json!({ "account": provider.id().as_ref(), "results": results }))
    }

    async fn read_messages(&self, arguments: &Value) -> Result<Value> {
        let provider = self.resolve_account(arguments)?;
        let chat_id: ChatId = Arc::from(required_str(arguments, "chat_id")?);
        let limit = limit_arg(arguments, DEFAULT_MESSAGE_LIMIT, MAX_MESSAGE_LIMIT)?;
        let before = optional_str(arguments, "before")?
            .map(|value| {
                DateTime::parse_from_rfc3339(value)
                    .map(|parsed| parsed.with_timezone(&Utc))
                    .with_context(|| format!("before must be an RFC 3339 timestamp, got {value:?}"))
            })
            .transpose()?;
        let thread_id = optional_str(arguments, "thread_id")?;

        let mut messages = provider.history(&chat_id, before, limit).await?;
        if let Some(thread_id) = thread_id {
            messages.retain(|message| {
                message.id.as_ref() == thread_id || message.thread_id.as_deref() == Some(thread_id)
            });
        }
        messages.sort_by_key(|message| message.timestamp);
        let skip = messages.len().saturating_sub(limit);
        let messages = messages
            .iter()
            .skip(skip)
            .map(message_json)
            .collect::<Vec<_>>();
        Ok(json!({
            "account": provider.id().as_ref(),
            "chat_id": chat_id.as_ref(),
            "messages": messages,
        }))
    }

    async fn send_message(&self, arguments: &Value) -> Result<Value> {
        let provider = self.resolve_account(arguments)?;
        let chat_id: ChatId = Arc::from(required_str(arguments, "chat_id")?);
        let text = required_str(arguments, "text")?;
        if text.trim().is_empty() {
            bail!("text cannot be empty");
        }
        let thread_id = optional_str(arguments, "thread_id")?;
        let capabilities = provider.outbound_capabilities();
        let content = Content::Text(Arc::from(text));
        if let Some(reason) = capabilities.unsupported_reason(&content) {
            bail!(reason);
        }
        let thread_root =
            thread_id.map(|thread_id| thread_root_message(provider.as_ref(), &chat_id, thread_id));
        let message_id = provider
            .send(
                &chat_id,
                OutboundContent::new(content),
                thread_root.as_ref(),
            )
            .await?;
        Ok(json!({
            "account": provider.id().as_ref(),
            "chat_id": chat_id.as_ref(),
            "message_id": message_id.as_ref(),
            "thread_id": thread_id,
        }))
    }

    fn resolve_account(&self, arguments: &Value) -> Result<&SharedProvider> {
        let requested = optional_str(arguments, "account")?;
        let provider = match requested {
            None => match self.providers.as_slice() {
                [only] => only,
                [] => bail!("no chat accounts are configured in chat-cli"),
                _ => bail!(
                    "several accounts are connected; pass `account` (one of: {})",
                    self.account_names().join(", ")
                ),
            },
            Some(requested) => {
                let folded = fold_for_search(requested);
                self.providers
                    .iter()
                    .find(|provider| provider.id().as_ref() == requested)
                    .or_else(|| {
                        self.providers.iter().find(|provider| {
                            fold_for_search(&provider.account_info().display_name) == folded
                        })
                    })
                    .ok_or_else(|| {
                        anyhow!(
                            "unknown account {requested:?}; known accounts: {}",
                            self.account_names().join(", ")
                        )
                    })?
            }
        };
        if !provider.is_connected() {
            bail!(
                "account {} is not connected; open chat-cli to sign in again",
                provider.account_info().display_name
            );
        }
        Ok(provider)
    }

    fn account_names(&self) -> Vec<String> {
        self.providers
            .iter()
            .map(|provider| {
                format!(
                    "{} ({})",
                    provider.id(),
                    provider.account_info().display_name
                )
            })
            .collect()
    }
}

/// A stand-in for the thread root so `send` can reply into the thread. Slack
/// needs only the root `ts`, which is the message id.
fn thread_root_message(provider: &dyn Provider, chat_id: &ChatId, thread_id: &str) -> Message {
    let is_slack = matches!(provider.platform(), chat_core::Platform::Slack);
    Message {
        id: Arc::from(thread_id),
        chat_id: chat_id.clone(),
        account: provider.id().clone(),
        sender: Sender {
            platform_id: Arc::from(""),
            display_name: Arc::from(""),
            avatar: None,
        },
        timestamp: Utc::now(),
        edited_at: None,
        content: Content::Text(Arc::from("")),
        reply_to: None,
        reply_preview: None,
        thread_id: None,
        reactions: Vec::new(),
        receipts: Vec::new(),
        is_from_me: false,
        mentions_me: false,
        platform_data: PlatformData {
            slack: is_slack.then(|| SlackData {
                ts: Arc::from(thread_id),
                thread_ts: None,
                channel: chat_id.clone(),
            }),
            ..PlatformData::default()
        },
    }
}

fn error_response(id: Value, code: i64, message: &str) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message },
    })
    .to_string()
}

fn optional_str<'a>(arguments: &'a Value, key: &str) -> Result<Option<&'a str>> {
    match arguments.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => {
            let value = value.trim();
            Ok((!value.is_empty()).then_some(value))
        }
        Some(_) => bail!("`{key}` must be a string"),
    }
}

fn required_str<'a>(arguments: &'a Value, key: &str) -> Result<&'a str> {
    optional_str(arguments, key)?.ok_or_else(|| anyhow!("`{key}` is required"))
}

fn limit_arg(arguments: &Value, default: usize, max: usize) -> Result<usize> {
    match arguments.get("limit") {
        None | Some(Value::Null) => Ok(default),
        Some(value) => {
            let limit = value
                .as_u64()
                .ok_or_else(|| anyhow!("`limit` must be a positive integer"))?;
            Ok((limit as usize).clamp(1, max))
        }
    }
}

fn platform_label(platform: &chat_core::Platform) -> String {
    match platform {
        chat_core::Platform::WhatsApp => "whatsapp".to_owned(),
        chat_core::Platform::Slack => "slack".to_owned(),
        chat_core::Platform::ClickUp => "clickup".to_owned(),
        chat_core::Platform::Discord => "discord".to_owned(),
        chat_core::Platform::Unknown(name) => name.clone(),
    }
}

fn chat_kind_label(kind: ChatKind) -> &'static str {
    match kind {
        ChatKind::Direct => "direct_message",
        ChatKind::Group => "group",
        ChatKind::PublicChannel => "public_channel",
        ChatKind::PrivateChannel => "private_channel",
        ChatKind::GroupDirectMessage => "group_direct_message",
    }
}

fn discovery_kind_label(kind: DiscoveryResultKind) -> &'static str {
    match kind {
        DiscoveryResultKind::ExistingChat => "existing_chat",
        DiscoveryResultKind::Contact => "contact",
        DiscoveryResultKind::User => "user",
        DiscoveryResultKind::DirectMessage => "direct_message",
        DiscoveryResultKind::PublicChannel => "public_channel",
        DiscoveryResultKind::PrivateChannel => "private_channel",
        DiscoveryResultKind::Group => "group",
        DiscoveryResultKind::ManualDestination => "manual_destination",
    }
}

fn chat_json(chat: &Chat) -> Value {
    json!({
        "chat_id": chat.id.as_ref(),
        "name": chat.name.as_ref(),
        "kind": chat_kind_label(chat.kind),
        "unread": chat.unread_count,
        "muted": chat.muted,
        "last_message_at": chat.last_message_at.map(|at| at.to_rfc3339()),
    })
}

fn message_json(message: &Message) -> Value {
    let reactions = message
        .reactions
        .iter()
        .map(
            |reaction| json!({ "emoji": reaction.emoji.as_ref(), "count": reaction.senders.len() }),
        )
        .collect::<Vec<_>>();
    let mut value = json!({
        "id": message.id.as_ref(),
        "timestamp": message.timestamp.to_rfc3339(),
        "sender": message.sender.display_name.as_ref(),
        "sender_id": message.sender.platform_id.as_ref(),
        "from_me": message.is_from_me,
        "text": content_text(&message.content, &message.platform_data.cards),
    });
    let object = value.as_object_mut().expect("message json is an object");
    if let Some(thread_id) = message.thread_id.as_deref()
        && thread_id != message.id.as_ref()
    {
        object.insert("thread_id".to_owned(), json!(thread_id));
    }
    if message.edited_at.is_some() {
        object.insert("edited".to_owned(), json!(true));
    }
    if message.mentions_me {
        object.insert("mentions_me".to_owned(), json!(true));
    }
    if !reactions.is_empty() {
        object.insert("reactions".to_owned(), json!(reactions));
    }
    value
}

/// Plain-text rendering of message content for an agent to read.
fn content_text(content: &Content, attachments: &[Card]) -> String {
    let mut text = match content {
        Content::Text(text) => chat_markup_to_markdown(text),
        Content::Image(media) => media_text("image", media),
        Content::Video(media) => media_text("video", media),
        Content::Audio(media) => media_text("audio", media),
        Content::File(media) => media_text("file", media),
        Content::Sticker(media) => media_text("sticker", media),
        Content::LinkPreview(preview) => preview.url.to_string(),
        Content::Cards(cards) => cards.iter().map(card_text).collect::<Vec<_>>().join("\n"),
        Content::Poll(poll) => {
            let options = poll
                .options
                .iter()
                .map(|option| option.label.as_ref())
                .collect::<Vec<_>>()
                .join(" / ");
            format!("[poll] {} ({options})", poll.question)
        }
        Content::Deleted => "[deleted]".to_owned(),
        Content::Unsupported(kind) => format!("[unsupported: {kind}]"),
    };
    for card in attachments {
        let card = card_text(card);
        if !card.is_empty() {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&card);
        }
    }
    text
}

fn media_text(kind: &str, media: &chat_core::Media) -> String {
    match media
        .caption
        .as_deref()
        .filter(|caption| !caption.is_empty())
    {
        Some(caption) => format!(
            "[{kind}: {}] {}",
            media.file_name,
            chat_markup_to_markdown(caption)
        ),
        None => format!("[{kind}: {}]", media.file_name),
    }
}

fn card_text(card: &Card) -> String {
    let mut parts = Vec::new();
    for part in [
        &card.title,
        &card.subtitle,
        &card.body,
        &card.footer,
        &card.url,
    ]
    .into_iter()
    .flatten()
    {
        if !part.is_empty() {
            parts.push(chat_markup_to_markdown(part));
        }
    }
    for field in &card.fields {
        match field.title.as_deref() {
            Some(title) => parts.push(format!("{title}: {}", field.value)),
            None => parts.push(field.value.to_string()),
        }
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!("[attachment] {}", parts.join(" | "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chat_core::MockProvider;

    fn server(read_only: bool) -> McpServer {
        McpServer::new(
            vec![Arc::new(MockProvider::new()) as SharedProvider],
            ServerOptions {
                read_only,
                ..ServerOptions::default()
            },
        )
    }

    async fn call(server: &McpServer, request: Value) -> Value {
        let line = server
            .handle_line(&request.to_string())
            .await
            .expect("request gets a response");
        serde_json::from_str(&line).expect("response is json")
    }

    async fn tool(server: &McpServer, name: &str, arguments: Value) -> Value {
        call(
            server,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                    "params": { "name": name, "arguments": arguments } }),
        )
        .await["result"]
            .clone()
    }

    #[tokio::test]
    async fn initialize_negotiates_protocol_version() {
        let server = server(false);
        let known = call(
            &server,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
                    "params": { "protocolVersion": "2025-06-18" } }),
        )
        .await;
        assert_eq!(known["result"]["protocolVersion"], "2025-06-18");
        assert!(known["result"]["capabilities"]["tools"].is_object());

        let unknown = call(
            &server,
            json!({ "jsonrpc": "2.0", "id": 2, "method": "initialize",
                    "params": { "protocolVersion": "1999-01-01" } }),
        )
        .await;
        assert_eq!(
            unknown["result"]["protocolVersion"],
            SUPPORTED_PROTOCOL_VERSIONS[0]
        );
    }

    #[tokio::test]
    async fn notifications_get_no_response_and_unknown_methods_error() {
        let server = server(false);
        assert!(
            server
                .handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
                .await
                .is_none()
        );
        let response = call(
            &server,
            json!({ "jsonrpc": "2.0", "id": 7, "method": "server/discover" }),
        )
        .await;
        assert_eq!(response["error"]["code"], METHOD_NOT_FOUND);
        assert_eq!(response["id"], 7);

        let parse = server.handle_line("{not json").await.expect("parse error");
        assert!(parse.contains(&PARSE_ERROR.to_string()));
    }

    #[tokio::test]
    async fn read_only_hides_and_refuses_send() {
        let server = server(true);
        let listed = call(
            &server,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
        )
        .await;
        let names = listed["result"]["tools"]
            .as_array()
            .expect("tools array")
            .iter()
            .map(|tool| tool["name"].as_str().unwrap_or_default().to_owned())
            .collect::<Vec<_>>();
        assert!(names.contains(&"read_messages".to_owned()));
        assert!(!names.contains(&"send_message".to_owned()));

        let refused = call(
            &server,
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call",
                    "params": { "name": "send_message", "arguments": { "chat_id": "x", "text": "hi" } } }),
        )
        .await;
        assert_eq!(refused["error"]["code"], INVALID_PARAMS);
    }

    #[tokio::test]
    async fn lists_chats_reads_and_sends() {
        let server = server(false);
        let accounts = tool(&server, "list_accounts", json!({})).await;
        assert_eq!(
            accounts["structuredContent"]["accounts"][0]["id"],
            "mock:local"
        );

        let chats = tool(&server, "list_chats", json!({ "limit": 3 })).await;
        assert_eq!(chats["isError"], false);
        let chats = chats["structuredContent"]["chats"]
            .as_array()
            .expect("chats")
            .clone();
        assert!(!chats.is_empty() && chats.len() <= 3);
        let chat_id = chats[0]["chat_id"].as_str().expect("chat id").to_owned();

        let messages = tool(
            &server,
            "read_messages",
            json!({ "chat_id": chat_id, "limit": 5 }),
        )
        .await;
        assert_eq!(messages["isError"], false);
        let messages = messages["structuredContent"]["messages"]
            .as_array()
            .expect("messages")
            .clone();
        assert!(messages.len() <= 5);
        let timestamps = messages
            .iter()
            .map(|message| message["timestamp"].as_str().unwrap_or_default().to_owned())
            .collect::<Vec<_>>();
        let mut sorted = timestamps.clone();
        sorted.sort();
        assert_eq!(timestamps, sorted, "messages are oldest first");

        let sent = tool(
            &server,
            "send_message",
            json!({ "account": "Mock Account", "chat_id": chat_id, "text": "hello **there**" }),
        )
        .await;
        assert_eq!(sent["isError"], false, "{sent}");
        assert!(sent["structuredContent"]["message_id"].is_string());
    }

    #[tokio::test]
    async fn tool_errors_are_reported_in_band() {
        let server = server(false);
        let missing = tool(&server, "read_messages", json!({})).await;
        assert_eq!(missing["isError"], true);
        assert!(
            missing["content"][0]["text"]
                .as_str()
                .unwrap_or_default()
                .contains("chat_id")
        );

        let unknown = tool(&server, "list_chats", json!({ "account": "nope" })).await;
        assert_eq!(unknown["isError"], true);

        let bad_before = tool(
            &server,
            "read_messages",
            json!({ "chat_id": "c", "before": "yesterday" }),
        )
        .await;
        assert_eq!(bad_before["isError"], true);
    }

    #[test]
    fn content_text_renders_media_and_attachments() {
        let media = chat_core::Media {
            id: Arc::from("https://files/x"),
            file_name: Arc::from("plan.pdf"),
            mime_type: Arc::from("application/pdf"),
            size_bytes: None,
            caption: Some(Arc::from("see this")),
            local_path: None,
            thumbnail: None,
        };
        assert_eq!(
            content_text(&Content::File(media), &[]),
            "[file: plan.pdf] see this"
        );
        assert_eq!(content_text(&Content::Deleted, &[]), "[deleted]");
    }
}
