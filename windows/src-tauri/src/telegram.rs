//! Telegram Bridge plugin backend: Bot API long polling + REST.
//! Mirrors discord.rs patterns. Token encryption, text chunking, and
//! attachment download are reused from crate::discord
//! (encrypt_token / decrypt_token / chunk_text / download_attachment).
//!
//! The bot token travels in the request URL path, so it must never
//! reach a log line or an error string: every reqwest error is passed
//! through `without_url()` before formatting (see `req_err`).

use crate::manager::AppManager;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tauri::AppHandle;

pub const TELEGRAM_API: &str = "https://api.telegram.org";
/// Server-side long-poll wait for getUpdates, in seconds.
const POLL_TIMEOUT_SECS: u64 = 25;
/// Telegram caption limit for sendDocument.
const CAPTION_LIMIT: usize = 1024;

/// Which bot a poll loop belongs to: the shared main bot, or one
/// member's own bot (member key_id "muse:<accountId>").
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TelegramBotKind {
  Main,
  Member(String),
}

impl TelegramBotKind {
  pub fn label(&self) -> String {
    match self {
      TelegramBotKind::Main => "main bot".into(),
      TelegramBotKind::Member(key) => format!("member bot {key}"),
    }
  }
}

#[derive(Default)]
pub struct TelegramRuntime {
  pub generation: u64,
  pub tasks: Vec<tokio::task::JoinHandle<()>>,
  /// member key_id -> (bot user id, @username) from getMe.
  pub member_bot_users: HashMap<String, (String, String)>,
  pub main_bot_user: Option<(String, String)>,
}

// ---------------------------------------------------------------- helpers

fn client(timeout_secs: u64) -> reqwest::Client {
  reqwest::Client::builder()
    .timeout(Duration::from_secs(timeout_secs))
    .build()
    .unwrap_or_else(|_| reqwest::Client::new())
}

fn api_url(token: &str, method: &str) -> String {
  format!("{TELEGRAM_API}/bot{token}/{method}")
}

/// reqwest errors embed the request URL, which contains the bot token.
/// Strip it before the error can be logged or shown in the UI.
fn req_err(e: reqwest::Error) -> String {
  e.without_url().to_string()
}

/// chat_id is an integer for chats/groups, or a string like
/// "@channelusername" for public channels. Accept both from config.
fn chat_id_value(chat_id: &str) -> Value {
  match chat_id.trim().parse::<i64>() {
    Ok(n) => json!(n),
    Err(_) => json!(chat_id.trim()),
  }
}

/// Parse a Bot API envelope: `{ "ok": true, "result": ... }` or
/// `{ "ok": false, "error_code": ..., "description": ... }`.
/// Returns the `result` value. Error strings never contain the token.
fn parse_envelope(status: reqwest::StatusCode, text: &str) -> Result<Value, String> {
  let v: Value = match serde_json::from_str(text) {
    Ok(v) => v,
    Err(_) => {
      let snippet: String = text.chars().take(300).collect();
      return Err(format!("Telegram API {status}: {snippet}"));
    }
  };
  if v.get("ok").and_then(|x| x.as_bool()) == Some(true) {
    return Ok(v.get("result").cloned().unwrap_or(Value::Null));
  }
  let code = v
    .get("error_code")
    .and_then(|x| x.as_i64())
    .unwrap_or_else(|| status.as_u16() as i64);
  let desc = v
    .get("description")
    .and_then(|x| x.as_str())
    .unwrap_or("unknown error");
  let mut msg = format!("Telegram API {code}: {desc}");
  if let Some(retry_after) = v
    .get("parameters")
    .and_then(|p| p.get("retry_after"))
    .and_then(|x| x.as_i64())
  {
    msg.push_str(&format!(" (retry_after={retry_after}s)"));
  }
  Err(msg)
}

/// POST a JSON body to a Bot API method; returns the `result` value.
async fn api_call(
  token: &str,
  method: &str,
  body: Value,
  timeout_secs: u64,
) -> Result<Value, String> {
  let resp = client(timeout_secs)
    .post(api_url(token, method))
    .header("User-Agent", "MuseSwitcherTelegramBridge/1.0")
    .json(&body)
    .send()
    .await
    .map_err(req_err)?;
  let status = resp.status();
  let text = resp.text().await.map_err(req_err)?;
  parse_envelope(status, &text)
}

// ---------------------------------------------------------------- REST

/// Send a plain-text message (no parse_mode, so no markdown escaping
/// issues). Returns the new message_id. Caller chunks long text with
/// discord::chunk_text(text, 4000); Telegram rejects text over 4096.
pub async fn send_message(token: &str, chat_id: &str, text: &str) -> Result<i64, String> {
  let result = api_call(
    token,
    "sendMessage",
    json!({ "chat_id": chat_id_value(chat_id), "text": text }),
    30,
  )
  .await?;
  result
    .get("message_id")
    .and_then(|x| x.as_i64())
    .ok_or_else(|| "sendMessage returned no message_id".to_string())
}

/// Edit a message previously sent by this bot. A no-op edit
/// ("message is not modified", common when streaming identical text)
/// is treated as success.
pub async fn edit_message(
  token: &str,
  chat_id: &str,
  message_id: i64,
  text: &str,
) -> Result<(), String> {
  let res = api_call(
    token,
    "editMessageText",
    json!({
      "chat_id": chat_id_value(chat_id),
      "message_id": message_id,
      "text": text,
    }),
    30,
  )
  .await;
  match res {
    Ok(_) => Ok(()),
    Err(e) if e.contains("message is not modified") => Ok(()),
    Err(e) => Err(e),
  }
}

/// Upload a local file as a document. Caption is truncated to the
/// 1024-char Bot API limit so an over-long caption cannot fail the
/// whole upload. Bot API upload limit is 50 MB.
pub async fn send_document(
  token: &str,
  chat_id: &str,
  path: &Path,
  caption: &str,
) -> Result<(), String> {
  let bytes = tokio::fs::read(path).await.map_err(|e| e.to_string())?;
  let name = path
    .file_name()
    .map(|n| n.to_string_lossy().to_string())
    .unwrap_or_else(|| "file".into());
  let part = reqwest::multipart::Part::bytes(bytes).file_name(name);
  let mut form = reqwest::multipart::Form::new()
    .text("chat_id", chat_id.trim().to_string())
    .part("document", part);
  let caption: String = caption.chars().take(CAPTION_LIMIT).collect();
  if !caption.is_empty() {
    form = form.text("caption", caption);
  }
  // Generous timeout: uploads can be tens of MB on a slow uplink.
  let resp = client(180)
    .post(api_url(token, "sendDocument"))
    .header("User-Agent", "MuseSwitcherTelegramBridge/1.0")
    .multipart(form)
    .send()
    .await
    .map_err(req_err)?;
  let status = resp.status();
  let text = resp.text().await.map_err(req_err)?;
  parse_envelope(status, &text)?;
  Ok(())
}


/// Upload a local image as a photo (inline preview in Telegram).
/// Caller falls back to send_document on error (e.g. webp/oversize).
pub async fn send_photo(
  token: &str,
  chat_id: &str,
  path: &Path,
  caption: &str,
) -> Result<(), String> {
  let bytes = tokio::fs::read(path).await.map_err(|e| e.to_string())?;
  let name = path
    .file_name()
    .map(|n| n.to_string_lossy().to_string())
    .unwrap_or_else(|| "image.jpg".into());
  let part = reqwest::multipart::Part::bytes(bytes).file_name(name);
  let mut form = reqwest::multipart::Form::new()
    .text("chat_id", chat_id.trim().to_string())
    .part("photo", part);
  let caption: String = caption.chars().take(CAPTION_LIMIT).collect();
  if !caption.is_empty() {
    form = form.text("caption", caption);
  }
  let resp = client(180)
    .post(api_url(token, "sendPhoto"))
    .header("User-Agent", "MuseSwitcherTelegramBridge/1.0")
    .multipart(form)
    .send()
    .await
    .map_err(req_err)?;
  let status = resp.status();
  let text = resp.text().await.map_err(req_err)?;
  parse_envelope(status, &text)?;
  Ok(())
}

/// Register the "/" command menu shown by Telegram clients.
pub async fn set_my_commands(token: &str) -> Result<(), String> {
  let commands = json!([
    { "command": "daftar", "description": "Lihat anggota grup" },
    { "command": "kuota", "description": "Cek sisa kuota tiap akun" },
    { "command": "quota", "description": "Check quota per account" },
    { "command": "stop", "description": "Stop a member: /stop @mio" },
    { "command": "baru", "description": "Chat baru: /baru @mio" },
    { "command": "parallel", "description": "Mode Parallel: /parallel <topik>" },
    { "command": "review", "description": "Mode Review Flow: /review <topik>" },
    { "command": "a2a", "description": "Mode A2A handoff: /a2a <topik>" },
    { "command": "semua", "description": "Semua anggota menjawab: /semua <pesan>" },
    { "command": "grup", "description": "Daftar grup / pindah grup: /grup <nama>" },
    { "command": "grup_baru", "description": "Buat grup baru: /grup_baru <nama>" },
    { "command": "grup_rename", "description": "Ganti nama grup aktif: /grup_rename <nama>" },
    { "command": "help", "description": "Bantuan perintah" }
  ]);
  api_call(token, "setMyCommands", json!({ "commands": commands }), 30).await?;
  Ok(())
}

/// Set (or replace) the bot's reaction on a message. Empty emoji clears.
pub async fn set_message_reaction(
  token: &str,
  chat_id: &str,
  message_id: i64,
  emoji: &str,
) -> Result<(), String> {
  let reaction = if emoji.is_empty() {
    json!([])
  } else {
    json!([{ "type": "emoji", "emoji": emoji }])
  };
  api_call(
    token,
    "setMessageReaction",
    json!({ "chat_id": chat_id_value(chat_id), "message_id": message_id, "reaction": reaction }),
    30,
  )
  .await?;
  Ok(())
}

/// Approval message with inline Setuju/Tolak buttons.
pub async fn send_approval_message(
  token: &str,
  chat_id: &str,
  text: &str,
  approval_id: &str,
) -> Result<i64, String> {
  let result = api_call(
    token,
    "sendMessage",
    json!({
      "chat_id": chat_id_value(chat_id),
      "text": text,
      "reply_markup": { "inline_keyboard": [[
        { "text": "✅ Setuju", "callback_data": format!("muse-approve:{approval_id}") },
        { "text": "❌ Tolak", "callback_data": format!("muse-reject:{approval_id}") }
      ]] }
    }),
    30,
  )
  .await?;
  result
    .get("message_id")
    .and_then(|x| x.as_i64())
    .ok_or_else(|| "sendMessage returned no message_id".to_string())
}

pub async fn answer_callback_query(
  token: &str,
  callback_query_id: &str,
  text: &str,
) -> Result<(), String> {
  api_call(
    token,
    "answerCallbackQuery",
    json!({ "callback_query_id": callback_query_id, "text": text }),
    30,
  )
  .await?;
  Ok(())
}

/// Edit text and remove inline keyboard.
pub async fn edit_message_remove_keyboard(
  token: &str,
  chat_id: &str,
  message_id: i64,
  text: &str,
) -> Result<(), String> {
  api_call(
    token,
    "editMessageText",
    json!({
      "chat_id": chat_id_value(chat_id),
      "message_id": message_id,
      "text": text,
      "reply_markup": { "inline_keyboard": [] }
    }),
    30,
  )
  .await?;
  Ok(())
}

/// Resolve a file_id (from an incoming message) to a file_path.
/// Note the Bot API only serves downloads up to 20 MB.
pub async fn get_file_path(token: &str, file_id: &str) -> Result<String, String> {
  let result = api_call(token, "getFile", json!({ "file_id": file_id }), 30).await?;
  result
    .get("file_path")
    .and_then(|x| x.as_str())
    .map(|s| s.to_string())
    .ok_or_else(|| "getFile returned no file_path".to_string())
}

/// Direct download URL for a file_path from get_file_path. Contains
/// the token: pass it to discord::download_attachment, never log it.
pub fn file_download_url(token: &str, file_path: &str) -> String {
  format!(
    "{TELEGRAM_API}/file/bot{token}/{}",
    file_path.trim_start_matches('/')
  )
}

// ---------------------------------------------------------------- polling

/// Long-poll getUpdates until the runtime generation changes (the
/// manager bumps it / aborts the stored JoinHandle to stop us; an
/// in-flight poll can otherwise block up to POLL_TIMEOUT_SECS).
/// Each incoming message is spawned into mgr.telegram_on_message, so
/// messages are handled concurrently, not strictly in order. One
/// loop runs per bot (main + each configured member bot); the
/// manager dedups group messages seen by several bots.
pub async fn poll_loop(
  mgr: Arc<AppManager>,
  app: AppHandle,
  token: String,
  kind: TelegramBotKind,
  generation: u64,
) {
  // getUpdates conflicts with an active webhook (409); clear it once.
  // Best effort: a bad token surfaces properly via getMe below.
  let _ = api_call(
    &token,
    "deleteWebhook",
    json!({ "drop_pending_updates": false }),
    30,
  )
  .await;

  // Identify the bot, retrying with backoff (bad token, offline, ...).
  let mut backoff_secs = 2u64;
  let (bot_id, bot_username) = loop {
    if mgr.telegram_generation().await != generation {
      return;
    }
    match api_call(&token, "getMe", json!({}), 30).await {
      Ok(me) => {
        let id = me
          .get("id")
          .and_then(|x| x.as_i64())
          .map(|i| i.to_string())
          .unwrap_or_default();
        let username = me
          .get("username")
          .and_then(|x| x.as_str())
          .or_else(|| me.get("first_name").and_then(|x| x.as_str()))
          .unwrap_or("telegram-bot")
          .to_string();
        break (id, username);
      }
      Err(e) => {
        mgr
          .telegram_log(&app, format!("Telegram getMe failed ({}): {e}", kind.label()))
          .await;
        // 401 = bad/revoked token; do not hot-loop (mirrors the
        // Discord gateway 4004 handling).
        let wait = if e.contains("401") { 30 } else { backoff_secs };
        tokio::time::sleep(Duration::from_secs(wait)).await;
        backoff_secs = (backoff_secs * 2).min(60);
      }
    }
  };
  if mgr.telegram_generation().await != generation {
    return;
  }
  let _ = set_my_commands(&token).await;
  mgr.telegram_on_ready(&app, kind.clone(), bot_id, bot_username)
    .await;

  let mut offset: Option<i64> = None;
  backoff_secs = 2;
  loop {
    if mgr.telegram_generation().await != generation {
      return;
    }
    let mut body = json!({
      "timeout": POLL_TIMEOUT_SECS,
      "allowed_updates": ["message", "callback_query"],
    });
    if let Some(off) = offset {
      body["offset"] = json!(off);
    }
    // Client timeout must exceed the server-side long-poll wait.
    match api_call(&token, "getUpdates", body, POLL_TIMEOUT_SECS + 15).await {
      Ok(result) => {
        backoff_secs = 2;
        let Some(updates) = result.as_array() else {
          mgr
            .telegram_log(&app, "Telegram getUpdates returned a non-array result".into())
            .await;
          tokio::time::sleep(Duration::from_secs(2)).await;
          continue;
        };
        for update in updates {
          if let Some(update_id) = update.get("update_id").and_then(|x| x.as_i64()) {
            // Confirming via the next call's offset; kept in memory
            // only, so a restart may redeliver recent updates and
            // the manager should dedupe by chat/message id.
            offset = Some(match offset {
              Some(off) => off.max(update_id + 1),
              None => update_id + 1,
            });
          }
          if let Some(cb) = update.get("callback_query").cloned() {
            if mgr.telegram_generation().await != generation {
              return;
            }
            let m = Arc::clone(&mgr);
            let a = app.clone();
            let k = kind.clone();
            tokio::spawn(async move {
              m.telegram_on_callback(&a, cb, k).await;
            });
          }
          if let Some(msg) = update.get("message").cloned() {
            if mgr.telegram_generation().await != generation {
              return;
            }
            let m = Arc::clone(&mgr);
            let a = app.clone();
            let k = kind.clone();
            tokio::spawn(async move {
              m.telegram_on_message(&a, msg, k).await;
            });
          }
        }
      }
      Err(e) => {
        if mgr.telegram_generation().await != generation {
          return;
        }
        // 409 here usually means another instance is polling the same
        // bot token (or a webhook was re-set after startup).
        mgr
          .telegram_log(&app, format!("Telegram polling error ({}): {e}", kind.label()))
          .await;
        let wait = if e.contains("401") { 30 } else { backoff_secs };
        tokio::time::sleep(Duration::from_secs(wait)).await;
        backoff_secs = (backoff_secs * 2).min(60);
      }
    }
  }
}
