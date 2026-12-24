//! Model Context Protocol server exposing the user's chats as agent tools.
//!
//! The server speaks MCP over stdio (newline-delimited JSON-RPC 2.0) and
//! answers every read from chat-cli's local database, opened read-only: it
//! makes no network calls, opens no platform connection and can never mark a
//! message as read. Keeping the database current is the running chat-cli's
//! job. Sending is the one thing a database cannot do, so it is delegated to
//! an optional [`MessageSender`] the host supplies.
//!
//! The server is one small tool among many in an agent's catalog, so it is
//! built to stay out of the way: few tools, short descriptions, and compact
//! plain-text results with small default limits instead of verbose JSON.

use anyhow::{Context, Result, anyhow, bail};
use chat_core::{
    Card, Chat, ChatId, ChatKind, ChatMembership, Content, Message, Platform, ProviderId,
    fold_for_search, markup::chat_markup_to_markdown,
};
use chrono::{DateTime, Datelike, Duration, Local, Utc};
use serde_json::{Value, json};
use std::{
    collections::HashMap, future::Future, path::PathBuf, pin::Pin, sync::Arc, time::SystemTime,
};
use storage::{MessageSearch, Store};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    sync::mpsc,
};

/// Protocol revisions this server can speak, newest first.
const SUPPORTED_PROTOCOL_VERSIONS: &[&str] =
    &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

// Defaults are deliberately small: a result should cost an agent a few
// hundred tokens unless it asks for more.
const DEFAULT_CHAT_LIMIT: usize = 15;
const MAX_CHAT_LIMIT: usize = 50;
const DEFAULT_MESSAGE_LIMIT: usize = 20;
const MAX_MESSAGE_LIMIT: usize = 100;
const DEFAULT_SEARCH_LIMIT: usize = 10;
const MAX_SEARCH_LIMIT: usize = 50;
/// Longest chat preview, search snippet and full message, in characters.
const PREVIEW_CHARS: usize = 100;
const SNIPPET_CHARS: usize = 200;
const MESSAGE_CHARS: usize = 800;
/// Candidates listed when a chat name matches more than one chat.
const MAX_CHAT_CANDIDATES: usize = 5;

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

pub type SendFuture<'a> = Pin<Box<dyn Future<Output = Result<String>> + Send + 'a>>;

/// Posts a message as the user. The database cannot do this, so the host
/// provides it (and decides whether sending is offered at all).
pub trait MessageSender: Send + Sync {
    /// Sends `text` to `chat`, optionally as a reply in the thread rooted at
    /// `thread_id`. Returns the id of the sent message.
    fn send<'a>(
        &'a self,
        chat: &'a Chat,
        text: &'a str,
        thread_id: Option<&'a str>,
    ) -> SendFuture<'a>;
}

#[derive(Clone, Debug)]
pub struct ServerOptions {
    pub server_name: String,
    pub server_version: String,
    /// The database file, used only to report how fresh the data is.
    pub database_path: Option<PathBuf>,
}

impl Default for ServerOptions {
    fn default() -> Self {
        Self {
            server_name: "chat-cli".to_owned(),
            server_version: env!("CARGO_PKG_VERSION").to_owned(),
            database_path: None,
        }
    }
}

pub struct McpServer {
    store: Store,
    sender: Option<Arc<dyn MessageSender>>,
    options: ServerOptions,
}

impl McpServer {
    /// `store` is only ever read. Without a `sender` the server is read-only
    /// and does not advertise a send tool.
    pub fn new(
        store: Store,
        sender: Option<Arc<dyn MessageSender>>,
        options: ServerOptions,
    ) -> Self {
        Self {
            store,
            sender,
            options,
        }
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
            "The user's own chats (Slack, WhatsApp, ...) from chat-cli's local cache. \
             Use only when the user asks about their messages; start with `inbox`. \
             Reading never marks anything as read.",
        );
        if self.sender.is_some() {
            text.push_str(" Send only text the user has approved word for word.");
        }
        text
    }

    fn tool_definitions(&self) -> Vec<Value> {
        let chat = json!({ "type": "string", "description": "Chat id or name." });
        let limit = |default: usize, max: usize| json!({ "type": "integer", "minimum": 1, "maximum": max, "default": default });
        let read_only = json!({ "readOnlyHint": true, "openWorldHint": false });
        let mut tools = vec![
            json!({
                "name": "inbox",
                "description": "Unread chats across all the user's chat accounts, newest first, with unread and mention counts and a preview.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "only": { "type": "string", "enum": ["dms", "mentions"], "description": "Just direct messages, or just chats where the user is mentioned." },
                        "include_muted": { "type": "boolean", "default": false },
                        "limit": limit(DEFAULT_CHAT_LIMIT, MAX_CHAT_LIMIT),
                    },
                },
                "annotations": read_only,
            }),
            json!({
                "name": "list_chats",
                "description": "The user's chats by latest activity, read or unread. Filter by name or kind.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string", "description": "Part of the chat name." },
                        "kind": { "type": "string", "enum": ["dm", "group", "channel"] },
                        "limit": limit(DEFAULT_CHAT_LIMIT, MAX_CHAT_LIMIT),
                    },
                },
                "annotations": read_only,
            }),
            json!({
                "name": "read_messages",
                "description": "Latest messages of one chat, oldest first, with the unread boundary marked.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "chat": chat,
                        "limit": limit(DEFAULT_MESSAGE_LIMIT, MAX_MESSAGE_LIMIT),
                        "before": { "type": "string", "description": "RFC 3339 time; page to older messages." },
                    },
                    "required": ["chat"],
                },
                "annotations": read_only,
            }),
            json!({
                "name": "search_messages",
                "description": "Search the user's messages by text, newest first; or list messages that mention the user. Give `query`, `mentions_only`, or both.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string" },
                        "mentions_only": { "type": "boolean", "default": false },
                        "chat": chat,
                        "days": { "type": "integer", "minimum": 1, "description": "Only the last N days." },
                        "limit": limit(DEFAULT_SEARCH_LIMIT, MAX_SEARCH_LIMIT),
                    },
                },
                "annotations": read_only,
            }),
        ];
        if self.sender.is_some() {
            tools.push(json!({
                "name": "send_message",
                "description": "Send a text message as the user. Only text the user approved word for word.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "chat": chat,
                        "text": { "type": "string", "description": "Markdown." },
                        "thread_id": { "type": "string", "description": "Message id to reply to in a thread." },
                    },
                    "required": ["chat", "text"],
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
            "inbox" => self.inbox(&arguments).await,
            "list_chats" => self.list_chats(&arguments).await,
            "read_messages" => self.read_messages(&arguments).await,
            "search_messages" => self.search_messages(&arguments).await,
            "send_message" if self.sender.is_some() => self.send_message(&arguments).await,
            _ => return Err((INVALID_PARAMS, format!("unknown tool: {name}"))),
        };
        // Plain text only: a second, structured copy of the same data would
        // double what every call costs the agent.
        Ok(match result {
            Ok(text) => json!({
                "content": [{ "type": "text", "text": text }],
                "isError": false,
            }),
            Err(error) => json!({
                "content": [{ "type": "text", "text": format!("{error:#}") }],
                "isError": true,
            }),
        })
    }

    async fn inbox(&self, arguments: &Value) -> Result<String> {
        let only = optional_str(arguments, "only")?;
        if let Some(other) = only.filter(|only| !matches!(*only, "dms" | "mentions")) {
            bail!("`only` must be \"dms\" or \"mentions\", got {other:?}");
        }
        let include_muted = optional_bool(arguments, "include_muted")?;
        let limit = limit_arg(arguments, DEFAULT_CHAT_LIMIT, MAX_CHAT_LIMIT)?;

        let directory = self.directory().await?;
        let mentions = self.store.unread_mention_counts().await?;
        let mention_count = |chat: &Chat| {
            mentions
                .get(&(chat.account.clone(), chat.id.clone()))
                .copied()
                .unwrap_or(0)
        };
        let mut unread: Vec<&Chat> = directory
            .chats
            .iter()
            .filter(|chat| chat.unread_count > 0)
            // A mention is worth surfacing even from a muted chat.
            .filter(|chat| include_muted || !chat.muted || mention_count(chat) > 0)
            .filter(|chat| match only {
                Some("dms") => is_direct(chat.kind),
                Some("mentions") => mention_count(chat) > 0,
                _ => true,
            })
            .collect();
        unread.sort_by_key(|chat| std::cmp::Reverse(chat.last_message_at));

        let scope = match only {
            Some("dms") => " direct",
            Some("mentions") => " mentioning",
            _ => "",
        };
        if unread.is_empty() {
            return Ok(format!("No unread{scope} chats.{}", self.freshness()));
        }
        let messages: u64 = unread.iter().map(|chat| u64::from(chat.unread_count)).sum();
        let mut out = format!(
            "{} unread{scope} chat{}, {messages} message{}.{}\n",
            unread.len(),
            plural(unread.len()),
            plural(messages as usize),
            self.freshness()
        );
        let now = Local::now();
        for chat in unread.iter().take(limit) {
            out.push_str(&directory.chat_line(chat, mention_count(chat), now));
            out.push('\n');
        }
        push_more(&mut out, unread.len(), limit);
        Ok(out)
    }

    async fn list_chats(&self, arguments: &Value) -> Result<String> {
        let query = optional_str(arguments, "query")?.map(fold_chat_name);
        let kind = optional_str(arguments, "kind")?;
        if let Some(other) = kind.filter(|kind| !matches!(*kind, "dm" | "group" | "channel")) {
            bail!("`kind` must be \"dm\", \"group\" or \"channel\", got {other:?}");
        }
        let limit = limit_arg(arguments, DEFAULT_CHAT_LIMIT, MAX_CHAT_LIMIT)?;

        let directory = self.directory().await?;
        let mut chats: Vec<&Chat> = directory
            .chats
            .iter()
            .filter(|chat| match kind {
                Some("dm") => is_direct(chat.kind),
                Some("group") => chat.kind == ChatKind::Group,
                Some("channel") => {
                    matches!(
                        chat.kind,
                        ChatKind::PublicChannel | ChatKind::PrivateChannel
                    )
                }
                _ => true,
            })
            .filter(|chat| {
                query
                    .as_deref()
                    .is_none_or(|query| fold_chat_name(&chat.name).contains(query))
            })
            .collect();
        chats.sort_by_key(|chat| std::cmp::Reverse(chat.last_message_at));
        if chats.is_empty() {
            return Ok("No matching chats.".to_owned());
        }
        let mut out = String::new();
        let now = Local::now();
        for chat in chats.iter().take(limit) {
            out.push_str(&directory.chat_line(chat, 0, now));
            out.push('\n');
        }
        push_more(&mut out, chats.len(), limit);
        Ok(out)
    }

    async fn read_messages(&self, arguments: &Value) -> Result<String> {
        let limit = limit_arg(arguments, DEFAULT_MESSAGE_LIMIT, MAX_MESSAGE_LIMIT)?;
        let before = optional_str(arguments, "before")?
            .map(|value| {
                DateTime::parse_from_rfc3339(value)
                    .map(|parsed| parsed.with_timezone(&Utc))
                    .with_context(|| format!("`before` must be an RFC 3339 time, got {value:?}"))
            })
            .transpose()?;
        let directory = self.directory().await?;
        let chat = directory.resolve(required_str(arguments, "chat")?)?;

        let messages = self
            .store
            .get_messages_for_chat(&chat.account, &chat.id, before, limit)
            .await?;
        let now = Local::now();
        let mut out = format!("{}\n", directory.chat_line(chat, 0, now));
        if messages.is_empty() {
            out.push_str("No messages stored for this chat.\n");
            return Ok(out);
        }
        // Only the newest page can contain the unread boundary.
        let unread_after = chat
            .last_read_at
            .filter(|_| chat.unread_count > 0 && before.is_none());
        let mut boundary_drawn = false;
        for message in &messages {
            if let Some(read_at) = unread_after
                && !boundary_drawn
                && message.timestamp > read_at
                && !message.is_from_me
            {
                out.push_str("-- unread --\n");
                boundary_drawn = true;
            }
            out.push_str(&self.message_line(message, now, MESSAGE_CHARS));
            out.push('\n');
        }
        if messages.len() == limit {
            out.push_str(&format!(
                "(older: before={})\n",
                messages[0].timestamp.to_rfc3339()
            ));
        }
        Ok(out)
    }

    async fn search_messages(&self, arguments: &Value) -> Result<String> {
        let query = optional_str(arguments, "query")?;
        let mentions_only = optional_bool(arguments, "mentions_only")?;
        if query.is_none() && !mentions_only {
            bail!("give `query`, `mentions_only`, or both");
        }
        let limit = limit_arg(arguments, DEFAULT_SEARCH_LIMIT, MAX_SEARCH_LIMIT)?;
        let since = match arguments.get("days") {
            None | Some(Value::Null) => None,
            Some(value) => {
                let days = value
                    .as_i64()
                    .filter(|days| *days > 0)
                    .ok_or_else(|| anyhow!("`days` must be a positive integer"))?;
                Some(Utc::now() - Duration::days(days.min(36_500)))
            }
        };
        let directory = self.directory().await?;
        let chat = optional_str(arguments, "chat")?
            .map(|reference| directory.resolve(reference))
            .transpose()?;

        let messages = self
            .store
            .find_messages(&MessageSearch {
                text: query.map(str::to_owned),
                chat: chat.map(|chat| (chat.account.clone(), chat.id.clone())),
                mentions_only,
                since,
                // One extra row tells whether more matches exist.
                limit: limit + 1,
            })
            .await?;
        if messages.is_empty() {
            return Ok("No matching messages.".to_owned());
        }
        let now = Local::now();
        let mut out = String::new();
        for message in messages.iter().take(limit) {
            // Naming the chat on every row is noise when one was asked for.
            if chat.is_none() {
                let name = directory
                    .names
                    .get(&(message.account.clone(), message.chat_id.clone()))
                    .cloned()
                    .unwrap_or_else(|| message.chat_id.to_string());
                out.push_str(&format!("{name} | "));
            }
            out.push_str(&self.message_line(message, now, SNIPPET_CHARS));
            out.push('\n');
        }
        push_more(&mut out, messages.len(), limit);
        Ok(out)
    }

    async fn send_message(&self, arguments: &Value) -> Result<String> {
        let sender = self
            .sender
            .as_ref()
            .ok_or_else(|| anyhow!("sending is not enabled"))?;
        let text = required_str(arguments, "text")?;
        let thread_id = optional_str(arguments, "thread_id")?;
        let directory = self.directory().await?;
        let chat = directory.resolve(required_str(arguments, "chat")?)?;
        let message_id = sender.send(chat, text, thread_id).await?;
        Ok(format!(
            "Sent to {} (message {message_id}).",
            directory.chat_label(chat)
        ))
    }

    async fn directory(&self) -> Result<Directory> {
        let all_chats = self
            .store
            .get_all_chats()
            .await
            .context("reading chats from the chat-cli database")?;
        // Messages can sit in chats that are not listed (a channel the user
        // left); their rows should still show a name instead of a raw id.
        let names = all_chats
            .iter()
            .map(|chat| ((chat.account.clone(), chat.id.clone()), chat_label(chat)))
            .collect();
        let chats = all_chats
            .into_iter()
            // Channels the user merely browsed and WhatsApp's Status feed
            // are not conversations of theirs.
            .filter(|chat| chat.membership == ChatMembership::Joined)
            .filter(|chat| !chat.id.contains("status@broadcast"))
            .collect::<Vec<_>>();
        let accounts = self.store.get_accounts().await?;
        let mut per_platform: HashMap<String, usize> = HashMap::new();
        for account in &accounts {
            *per_platform
                .entry(platform_label(&account.platform))
                .or_default() += 1;
        }
        // The account name only matters when a platform has several.
        let account_labels = accounts
            .iter()
            .map(|account| {
                let platform = platform_label(&account.platform);
                let label = if per_platform[&platform] > 1 {
                    format!("{platform}/{}", account.display_name)
                } else {
                    platform
                };
                (account.id.clone(), label)
            })
            .collect();
        Ok(Directory {
            chats,
            names,
            account_labels,
        })
    }

    /// One message as `time sender: text`, capped at `max_chars`.
    fn message_line(&self, message: &Message, now: DateTime<Local>, max_chars: usize) -> String {
        let mut line = format_time(message.timestamp, now);
        line.push(' ');
        if message
            .thread_id
            .as_deref()
            .is_some_and(|thread| thread != message.id.as_ref())
        {
            line.push_str("↳ ");
        }
        line.push_str(if message.is_from_me {
            "me"
        } else {
            message.sender.display_name.as_ref()
        });
        if message.mentions_me {
            line.push_str(" [mentions you]");
        }
        // Ids are only useful for replying in a thread.
        if self.sender.is_some() {
            line.push_str(&format!(" [{}]", message.id));
        }
        line.push_str(": ");
        line.push_str(&truncate_chars(
            &content_text(&message.content, &message.platform_data.cards),
            max_chars,
        ));
        line
    }

    /// When the database was last written, as a short trailing note.
    fn freshness(&self) -> String {
        let Some(path) = self.options.database_path.as_ref() else {
            return String::new();
        };
        let mut journal = path.clone().into_os_string();
        journal.push("-wal");
        let modified = [path.clone(), PathBuf::from(journal)]
            .iter()
            .filter_map(|path| std::fs::metadata(path).ok()?.modified().ok())
            .max();
        let Some(age) = modified.and_then(|at| SystemTime::now().duration_since(at).ok()) else {
            return String::new();
        };
        format!(" Cache last updated {} ago.", format_age(age.as_secs()))
    }
}

/// The user's chats and how to name them and their accounts.
struct Directory {
    /// The user's own conversations: what is listed and can be read.
    chats: Vec<Chat>,
    /// Display name of every stored chat, listed or not.
    names: HashMap<(ProviderId, ChatId), String>,
    account_labels: HashMap<ProviderId, String>,
}

impl Directory {
    fn chat_label(&self, chat: &Chat) -> String {
        chat_label(chat)
    }

    /// `name | kind, account | id | unread | last activity | preview`.
    fn chat_line(&self, chat: &Chat, mentions: u32, now: DateTime<Local>) -> String {
        let account = self
            .account_labels
            .get(&chat.account)
            .cloned()
            .unwrap_or_else(|| platform_label(&chat.platform));
        let mut line = format!(
            "{} | {}, {account} | {}",
            self.chat_label(chat),
            chat_kind_label(chat.kind),
            chat.id
        );
        if chat.unread_count > 0 {
            line.push_str(&format!(" | {} unread", chat.unread_count));
            if mentions > 0 {
                line.push_str(&format!(
                    ", {mentions} mention{}",
                    plural(mentions as usize)
                ));
            }
        }
        if chat.muted {
            line.push_str(" | muted");
        }
        if let Some(at) = chat.last_message_at {
            line.push_str(&format!(" | {}", format_time(at, now)));
        }
        if let Some(preview) = chat.last_message_preview.as_deref()
            && !preview.trim().is_empty()
        {
            line.push_str(&format!(
                " | {}",
                truncate_chars(&chat_markup_to_markdown(preview), PREVIEW_CHARS)
            ));
        }
        line
    }

    /// Finds the chat an agent means by an id or a name, so it rarely needs a
    /// lookup call first. Ambiguous names list the candidates instead of
    /// guessing.
    fn resolve(&self, reference: &str) -> Result<&Chat> {
        fn by_recency(mut chats: Vec<&Chat>) -> Vec<&Chat> {
            chats.sort_by_key(|chat| std::cmp::Reverse(chat.last_message_at));
            chats
        }
        // The same id under two accounts is the same conversation seen
        // twice; the more recently active copy is the useful one.
        let by_id = by_recency(
            self.chats
                .iter()
                .filter(|chat| chat.id.as_ref() == reference)
                .collect(),
        );
        if let Some(chat) = by_id.first() {
            return Ok(chat);
        }
        let wanted = fold_chat_name(reference);
        if wanted.is_empty() {
            bail!("`chat` is empty");
        }
        let exact = by_recency(
            self.chats
                .iter()
                .filter(|chat| fold_chat_name(&chat.name) == wanted)
                .collect(),
        );
        let matches = if exact.is_empty() {
            by_recency(
                self.chats
                    .iter()
                    .filter(|chat| fold_chat_name(&chat.name).contains(&wanted))
                    .collect(),
            )
        } else {
            exact
        };
        match matches.as_slice() {
            [] => bail!("no chat matches {reference:?}; try list_chats with a query"),
            [chat] => Ok(chat),
            several => {
                let candidates = several
                    .iter()
                    .take(MAX_CHAT_CANDIDATES)
                    .map(|chat| {
                        format!(
                            "{} ({}, id {})",
                            self.chat_label(chat),
                            chat_kind_label(chat.kind),
                            chat.id
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("; ");
                bail!(
                    "{} chats match {reference:?}; use an id: {candidates}{}",
                    several.len(),
                    if several.len() > MAX_CHAT_CANDIDATES {
                        "; ..."
                    } else {
                        ""
                    }
                )
            }
        }
    }
}

/// `#general` for channels, the plain name otherwise.
fn chat_label(chat: &Chat) -> String {
    let name = chat.name.trim();
    if matches!(
        chat.kind,
        ChatKind::PublicChannel | ChatKind::PrivateChannel
    ) && !name.starts_with('#')
    {
        format!("#{name}")
    } else {
        name.to_owned()
    }
}

fn is_direct(kind: ChatKind) -> bool {
    matches!(kind, ChatKind::Direct | ChatKind::GroupDirectMessage)
}

/// Chat names compare without case, accents or a leading `#`/`@`.
fn fold_chat_name(name: &str) -> String {
    fold_for_search(name.trim().trim_start_matches(['#', '@']).trim())
}

fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

fn push_more(out: &mut String, total: usize, limit: usize) {
    if total > limit {
        out.push_str(&format!("(+{} more; raise `limit`)\n", total - limit));
    }
}

/// Local time, as short as stays unambiguous: `14:02` today, `12-11 14:02`
/// this year, the full date otherwise.
fn format_time(timestamp: DateTime<Utc>, now: DateTime<Local>) -> String {
    let local = timestamp.with_timezone(&Local);
    let format = if local.date_naive() == now.date_naive() {
        "%H:%M"
    } else if local.year() == now.year() {
        "%m-%d %H:%M"
    } else {
        "%Y-%m-%d %H:%M"
    };
    local.format(format).to_string()
}

fn format_age(seconds: u64) -> String {
    match seconds {
        0..60 => "under a minute".to_owned(),
        60..3_600 => format!("{}m", seconds / 60),
        3_600..86_400 => format!("{}h", seconds / 3_600),
        _ => format!("{}d", seconds / 86_400),
    }
}

/// Collapses whitespace runs (so one message is one line) and caps the
/// length, saying how much was cut.
fn truncate_chars(text: &str, max_chars: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let total = flat.chars().count();
    if total <= max_chars {
        return flat;
    }
    let kept: String = flat.chars().take(max_chars).collect();
    format!("{kept}… [+{} chars]", total - max_chars)
}

fn optional_bool(arguments: &Value, key: &str) -> Result<bool> {
    match arguments.get(key) {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(value)) => Ok(*value),
        Some(_) => bail!("`{key}` must be true or false"),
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

fn platform_label(platform: &Platform) -> String {
    match platform {
        Platform::WhatsApp => "whatsapp".to_owned(),
        Platform::Slack => "slack".to_owned(),
        Platform::ClickUp => "clickup".to_owned(),
        Platform::Discord => "discord".to_owned(),
        Platform::Unknown(name) => name.clone(),
    }
}

fn chat_kind_label(kind: ChatKind) -> &'static str {
    match kind {
        ChatKind::Direct => "dm",
        ChatKind::Group => "group",
        ChatKind::PublicChannel => "channel",
        ChatKind::PrivateChannel => "private channel",
        ChatKind::GroupDirectMessage => "group dm",
    }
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
    use chat_core::{Account, PlatformData, Sender};
    use std::sync::Mutex;

    fn arc(value: &str) -> Arc<str> {
        Arc::from(value)
    }

    fn minutes_ago(minutes: i64) -> DateTime<Utc> {
        Utc::now() - Duration::minutes(minutes)
    }

    fn chat(account: &str, id: &str, name: &str, kind: ChatKind, unread: u32, age: i64) -> Chat {
        Chat {
            id: arc(id),
            account: arc(account),
            platform: if account.starts_with("slack") {
                Platform::Slack
            } else {
                Platform::WhatsApp
            },
            name: arc(name),
            avatar: None,
            is_group: !is_direct(kind),
            kind,
            membership: ChatMembership::Joined,
            is_shared: false,
            unread_count: unread,
            muted: false,
            pinned: false,
            last_message_at: Some(minutes_ago(age)),
            last_message_preview: Some(arc(&format!("latest in {name}"))),
            thread_id: None,
            // Everything in the last hour is unread.
            last_read_at: Some(minutes_ago(60)),
        }
    }

    fn message(chat: &Chat, id: &str, sender: &str, text: &str, age: i64) -> Message {
        Message {
            id: arc(id),
            chat_id: chat.id.clone(),
            account: chat.account.clone(),
            sender: Sender {
                platform_id: arc(sender),
                display_name: arc(sender),
                avatar: None,
            },
            timestamp: minutes_ago(age),
            edited_at: None,
            content: Content::Text(arc(text)),
            reply_to: None,
            reply_preview: None,
            thread_id: None,
            reactions: Vec::new(),
            receipts: Vec::new(),
            is_from_me: false,
            mentions_me: false,
            platform_data: PlatformData::default(),
        }
    }

    /// Two accounts: a Slack workspace with a channel, a muted channel and a
    /// DM, and WhatsApp with a group and a read DM.
    async fn seed(store: &Store) {
        for (id, platform, name) in [
            ("slack:acme", Platform::Slack, "Acme"),
            ("whatsapp:me", Platform::WhatsApp, "Me"),
        ] {
            let account = Account {
                id: arc(id),
                platform,
                display_name: arc(name),
                avatar: None,
            };
            store.upsert_account(&account, "{}").await.expect("account");
        }
        let general = chat("slack:acme", "C1", "general", ChatKind::PublicChannel, 3, 5);
        let mut noisy = chat("slack:acme", "C2", "noisy", ChatKind::PublicChannel, 40, 1);
        noisy.muted = true;
        let ana = chat("slack:acme", "D1", "Ana Pop", ChatKind::Direct, 1, 2);
        let family = chat("whatsapp:me", "g1@g.us", "Familia", ChatKind::Group, 2, 10);
        let dan = chat(
            "whatsapp:me",
            "dan@s.whatsapp.net",
            "Dan",
            ChatKind::Direct,
            0,
            30,
        );
        let mut browsed = chat("slack:acme", "C9", "random", ChatKind::PublicChannel, 7, 3);
        browsed.membership = ChatMembership::NotJoined;
        for chat in [&general, &noisy, &ana, &family, &dan, &browsed] {
            store.upsert_chat(chat).await.expect("chat");
        }

        let mut mention = message(&general, "m3", "Bob", "@you can you review the deploy?", 5);
        mention.mentions_me = true;
        let mut old_mention = message(&general, "m0", "Bob", "old ping about invoices", 600);
        old_mention.mentions_me = true;
        let mut mine = message(&general, "m2", "me", "on it", 50);
        mine.is_from_me = true;
        let messages = vec![
            old_mention,
            message(&general, "m1", "Ana", "the deploy is scheduled", 90),
            mine,
            mention,
            message(&ana, "a1", "Ana Pop", "lunch?", 2),
            message(&family, "f1", "Mama", &"x".repeat(2_000), 10),
            message(&dan, "d1", "Dan", "invoices are sent", 30),
            message(&browsed, "r1", "Eve", "welcome everyone", 3),
        ];
        store.upsert_messages(&messages).await.expect("messages");
    }

    async fn server_with(sender: Option<Arc<dyn MessageSender>>) -> McpServer {
        let store = Store::open_memory().await.expect("store");
        seed(&store).await;
        McpServer::new(store, sender, ServerOptions::default())
    }

    async fn call(server: &McpServer, request: Value) -> Value {
        let line = server
            .handle_line(&request.to_string())
            .await
            .expect("request gets a response");
        serde_json::from_str(&line).expect("response is json")
    }

    /// Calls a tool and returns its text, panicking on a tool error.
    async fn tool(server: &McpServer, name: &str, arguments: Value) -> String {
        let result = tool_result(server, name, arguments).await;
        assert_eq!(result["isError"], json!(false), "{result}");
        result["content"][0]["text"]
            .as_str()
            .expect("text")
            .to_owned()
    }

    async fn tool_result(server: &McpServer, name: &str, arguments: Value) -> Value {
        call(
            server,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                    "params": { "name": name, "arguments": arguments } }),
        )
        .await["result"]
            .clone()
    }

    async fn tool_error(server: &McpServer, name: &str, arguments: Value) -> String {
        let result = tool_result(server, name, arguments).await;
        assert_eq!(result["isError"], json!(true), "{result}");
        result["content"][0]["text"]
            .as_str()
            .expect("text")
            .to_owned()
    }

    fn rows(text: &str) -> Vec<&str> {
        text.lines().skip(1).collect()
    }

    #[tokio::test]
    async fn initialize_negotiates_protocol_version() {
        let server = server_with(None).await;
        let response = call(
            &server,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
                    "params": { "protocolVersion": "2025-06-18" } }),
        )
        .await;
        assert_eq!(response["result"]["protocolVersion"], "2025-06-18");
        let response = call(
            &server,
            json!({ "jsonrpc": "2.0", "id": 2, "method": "initialize",
                    "params": { "protocolVersion": "1999-01-01" } }),
        )
        .await;
        assert_eq!(
            response["result"]["protocolVersion"],
            SUPPORTED_PROTOCOL_VERSIONS[0]
        );
    }

    #[tokio::test]
    async fn notifications_get_no_response_and_unknown_methods_error() {
        let server = server_with(None).await;
        let notification = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        assert!(
            server
                .handle_line(&notification.to_string())
                .await
                .is_none()
        );
        let response = call(
            &server,
            json!({ "jsonrpc": "2.0", "id": 7, "method": "resources/list" }),
        )
        .await;
        assert_eq!(response["error"]["code"], METHOD_NOT_FOUND);
        assert!(server.handle_line("not json").await.is_some());
    }

    /// The catalog is what every agent pays for on every task, whether or
    /// not it touches chat: keep it small.
    #[tokio::test]
    async fn tool_catalog_stays_small_and_read_only_by_default() {
        let server = server_with(None).await;
        let response = call(
            &server,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
        )
        .await;
        let tools = response["result"]["tools"].as_array().expect("tools");
        let names: Vec<&str> = tools
            .iter()
            .map(|tool| tool["name"].as_str().expect("name"))
            .collect();
        assert_eq!(
            names,
            vec!["inbox", "list_chats", "read_messages", "search_messages"]
        );
        for tool in tools {
            assert_eq!(tool["annotations"]["readOnlyHint"], json!(true));
            assert!(
                tool["description"].as_str().expect("description").len() <= 160,
                "{tool}"
            );
        }
        let catalog = response["result"]["tools"].to_string();
        assert!(catalog.len() < 2_600, "catalog is {} bytes", catalog.len());
        assert!(server.instructions().len() < 260);

        let refused = call(
            &server,
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call",
                    "params": { "name": "send_message", "arguments": { "chat": "C1", "text": "hi" } } }),
        )
        .await;
        assert_eq!(refused["error"]["code"], INVALID_PARAMS);
    }

    /// One call answers "what is waiting for me" across every account.
    #[tokio::test]
    async fn inbox_lists_unread_chats_newest_first_across_accounts() {
        let server = server_with(None).await;
        let text = tool(&server, "inbox", json!({})).await;
        assert!(text.starts_with("3 unread chats, 6 messages."), "{text}");
        let rows = rows(&text);
        // Newest first; the muted channel and the browsed, unjoined channel
        // are left out, and so is the DM with nothing unread.
        assert_eq!(rows.len(), 3, "{text}");
        assert!(
            rows[0].starts_with("Ana Pop | dm, slack | D1 | 1 unread"),
            "{text}"
        );
        assert!(
            rows[1].starts_with("#general | channel, slack | C1 | 3 unread, 1 mention"),
            "{text}"
        );
        assert!(
            rows[2].starts_with("Familia | group, whatsapp | g1@g.us | 2 unread"),
            "{text}"
        );
        assert!(rows[0].ends_with("latest in Ana Pop"), "{text}");
        // Results are plain text only, not duplicated as structured JSON.
        let raw = tool_result(&server, "inbox", json!({})).await;
        assert!(raw.get("structuredContent").is_none());

        let muted = tool(&server, "inbox", json!({ "include_muted": true })).await;
        assert!(muted.starts_with("4 unread chats, 46 messages."), "{muted}");
        assert!(muted.contains("#noisy | channel, slack | C2 | 40 unread | muted"));
    }

    #[tokio::test]
    async fn inbox_filters_direct_messages_and_mentions_and_honours_limit() {
        let server = server_with(None).await;
        let dms = tool(&server, "inbox", json!({ "only": "dms" })).await;
        assert!(dms.starts_with("1 unread direct chat, 1 message."), "{dms}");
        assert!(rows(&dms)[0].starts_with("Ana Pop"));

        // Only the mention newer than the read watermark counts.
        let mentions = tool(&server, "inbox", json!({ "only": "mentions" })).await;
        assert_eq!(rows(&mentions).len(), 1, "{mentions}");
        assert!(rows(&mentions)[0].contains("3 unread, 1 mention"));

        let limited = tool(&server, "inbox", json!({ "limit": 1 })).await;
        assert!(limited.ends_with("(+2 more; raise `limit`)\n"), "{limited}");
        assert_eq!(limited.lines().count(), 3);

        let error = tool_error(&server, "inbox", json!({ "only": "everything" })).await;
        assert!(error.contains("`only` must be"), "{error}");
    }

    #[tokio::test]
    async fn list_chats_orders_by_activity_and_filters_by_kind_and_name() {
        let server = server_with(None).await;
        let dms = tool(&server, "list_chats", json!({ "kind": "dm" })).await;
        let lines: Vec<&str> = dms.lines().collect();
        assert_eq!(lines.len(), 2, "{dms}");
        assert!(lines[0].starts_with("Ana Pop"));
        // A read DM is listed too: this is "latest direct messages".
        assert!(lines[1].starts_with("Dan | dm, whatsapp | dan@s.whatsapp.net"));

        let named = tool(&server, "list_chats", json!({ "query": "FAMI" })).await;
        assert!(named.starts_with("Familia | group"), "{named}");
        assert_eq!(named.lines().count(), 1);
        let none = tool(&server, "list_chats", json!({ "query": "nope" })).await;
        assert_eq!(none, "No matching chats.");
    }

    #[tokio::test]
    async fn read_messages_accepts_a_name_and_marks_the_unread_boundary() {
        let server = server_with(None).await;
        let text = tool(&server, "read_messages", json!({ "chat": "#General" })).await;
        let lines: Vec<&str> = text.lines().collect();
        assert!(
            lines[0].starts_with("#general | channel, slack | C1"),
            "{text}"
        );
        assert!(lines[1].ends_with("Bob [mentions you]: old ping about invoices"));
        assert!(lines[2].ends_with("Ana: the deploy is scheduled"));
        assert!(lines[3].ends_with("me: on it"));
        assert_eq!(lines[4], "-- unread --");
        assert!(lines[5].ends_with("Bob [mentions you]: @you can you review the deploy?"));
        assert_eq!(lines.len(), 6);
        // Without a send tool, message ids would be noise.
        assert!(!text.contains("[m3]"));

        // By id, paged: the hint tells how to get older messages.
        let paged = tool(
            &server,
            "read_messages",
            json!({ "chat": "C1", "limit": 2 }),
        )
        .await;
        assert_eq!(paged.lines().count(), 5, "{paged}");
        let hint = paged.lines().last().expect("hint");
        let before = hint
            .strip_prefix("(older: before=")
            .and_then(|rest| rest.strip_suffix(')'))
            .expect("paging hint");
        let older = tool(
            &server,
            "read_messages",
            json!({ "chat": "C1", "limit": 2, "before": before }),
        )
        .await;
        assert!(older.contains("the deploy is scheduled"), "{older}");
        assert!(!older.contains("on it"));
        assert!(!older.contains("-- unread --"));

        // Long messages are cut, saying by how much.
        let long = tool(&server, "read_messages", json!({ "chat": "familia" })).await;
        assert!(long.contains("… [+1200 chars]"), "{long}");
        assert!(long.len() < 1_200);
    }

    #[tokio::test]
    async fn ambiguous_or_unknown_chat_names_are_explained_not_guessed() {
        let server = server_with(None).await;
        // "an" is in "Ana Pop" and "Dan".
        let error = tool_error(&server, "read_messages", json!({ "chat": "an" })).await;
        assert!(
            error.starts_with("2 chats match \"an\"; use an id:"),
            "{error}"
        );
        assert!(error.contains("Ana Pop (dm, id D1)"));
        assert!(error.contains("Dan (dm, id dan@s.whatsapp.net)"));
        // An exact name wins over a longer name containing it.
        let exact = tool(&server, "read_messages", json!({ "chat": "dan" })).await;
        assert!(exact.starts_with("Dan | dm"), "{exact}");
        let error = tool_error(&server, "read_messages", json!({ "chat": "zzz" })).await;
        assert!(error.starts_with("no chat matches"), "{error}");
        // A channel the user only browsed is not theirs to read here.
        let error = tool_error(&server, "read_messages", json!({ "chat": "random" })).await;
        assert!(error.starts_with("no chat matches"), "{error}");
    }

    #[tokio::test]
    async fn search_finds_text_and_mentions_across_accounts() {
        let server = server_with(None).await;
        let text = tool(&server, "search_messages", json!({ "query": "invoices" })).await;
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2, "{text}");
        assert!(lines[0].starts_with("Dan | "), "newest first: {text}");
        assert!(lines[0].ends_with("Dan: invoices are sent"));
        assert!(lines[1].starts_with("#general | "));

        // "Latest mentions", read or not, in one call.
        let mentions = tool(&server, "search_messages", json!({ "mentions_only": true })).await;
        assert_eq!(mentions.lines().count(), 2, "{mentions}");
        assert!(
            mentions
                .lines()
                .next()
                .expect("row")
                .contains("review the deploy")
        );
        let recent = tool(
            &server,
            "search_messages",
            json!({ "mentions_only": true, "limit": 1 }),
        )
        .await;
        assert!(recent.ends_with("(+1 more; raise `limit`)\n"), "{recent}");

        // Scoped to one chat, the chat name is not repeated on every row.
        let scoped = tool(
            &server,
            "search_messages",
            json!({ "query": "invoices", "chat": "general" }),
        )
        .await;
        assert_eq!(scoped.lines().count(), 1);
        assert!(!scoped.contains("#general"), "{scoped}");

        // A match in a chat that is not listed still shows the chat's name.
        let browsed = tool(&server, "search_messages", json!({ "query": "welcome" })).await;
        assert!(browsed.starts_with("#random | "), "{browsed}");

        // LIKE wildcards in the query are literal text.
        let none = tool(&server, "search_messages", json!({ "query": "100%" })).await;
        assert_eq!(none, "No matching messages.");
        let error = tool_error(&server, "search_messages", json!({})).await;
        assert!(error.contains("`query`"), "{error}");
    }

    struct RecordingSender(Mutex<Vec<(String, String, Option<String>)>>);

    impl MessageSender for RecordingSender {
        fn send<'a>(
            &'a self,
            chat: &'a Chat,
            text: &'a str,
            thread_id: Option<&'a str>,
        ) -> SendFuture<'a> {
            Box::pin(async move {
                self.0.lock().expect("lock").push((
                    chat.id.to_string(),
                    text.to_owned(),
                    thread_id.map(str::to_owned),
                ));
                Ok("sent-1".to_owned())
            })
        }
    }

    #[tokio::test]
    async fn sending_is_offered_only_when_the_host_supplies_a_sender() {
        let sender = Arc::new(RecordingSender(Mutex::new(Vec::new())));
        let server = server_with(Some(sender.clone())).await;
        let response = call(
            &server,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
        )
        .await;
        let tools = response["result"]["tools"].as_array().expect("tools");
        assert_eq!(tools.len(), 5);
        assert_eq!(tools[4]["name"], "send_message");
        assert_eq!(tools[4]["annotations"]["readOnlyHint"], json!(false));

        let text = tool(
            &server,
            "send_message",
            json!({ "chat": "general", "text": "done", "thread_id": "m3" }),
        )
        .await;
        assert_eq!(text, "Sent to #general (message sent-1).");
        assert_eq!(
            *sender.0.lock().expect("lock"),
            vec![("C1".to_owned(), "done".to_owned(), Some("m3".to_owned()))]
        );
        // With a send tool, messages carry the ids a thread reply needs.
        let read = tool(&server, "read_messages", json!({ "chat": "C1" })).await;
        assert!(read.contains("Bob [mentions you] [m3]: "), "{read}");
    }

    /// The server works on a database opened read-only, which cannot be
    /// written through, and reports how fresh the data is.
    #[tokio::test]
    async fn serves_from_a_read_only_database_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("chat-cli.db");
        {
            let store = Store::open(&path).await.expect("store");
            seed(&store).await;
        }
        let store = Store::open_read_only(&path).await.expect("read-only store");
        let blocked = chat("slack:acme", "C5", "new", ChatKind::PublicChannel, 1, 0);
        assert!(store.upsert_chat(&blocked).await.is_err());

        let server = McpServer::new(
            store,
            None,
            ServerOptions {
                database_path: Some(path),
                ..ServerOptions::default()
            },
        );
        let text = tool(&server, "inbox", json!({})).await;
        assert!(
            text.starts_with(
                "3 unread chats, 6 messages. Cache last updated under a minute ago.\n"
            ),
            "{text}"
        );
        assert!(!text.contains("#new"));
    }

    #[test]
    fn content_text_renders_media_and_attachments() {
        let media = chat_core::Media {
            id: arc("m"),
            file_name: arc("plan.pdf"),
            mime_type: arc("application/pdf"),
            size_bytes: None,
            caption: Some(arc("the plan")),
            local_path: None,
            thumbnail: None,
        };
        assert_eq!(
            content_text(&Content::File(media), &[]),
            "[file: plan.pdf] the plan"
        );
        assert_eq!(truncate_chars("a\n\n b\tc", 10), "a b c");
        assert_eq!(truncate_chars("abcdef", 4), "abcd… [+2 chars]");
    }
}
