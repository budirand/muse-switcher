//! Discord Bridge plugin backend: gateway websocket + REST.
//! One main bot + optional per-member bots. Replies go through a
//! channel webhook (per-member name/avatar) or the member's own bot.

use crate::manager::AppManager;
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tauri::AppHandle;
use tokio_tungstenite::tungstenite::Message;

pub const DISCORD_API: &str = "https://discord.com/api/v10";
/// GUILDS | GUILD_MESSAGES | MESSAGE_CONTENT
pub const GATEWAY_INTENTS: u64 = 1 | 512 | 32768;

#[derive(Default)]
pub struct DiscordRuntime {
  pub generation: u64,
  pub tasks: Vec<tokio::task::JoinHandle<()>>,
  /// channel_id -> (webhook_id, webhook_token)
  pub webhooks: HashMap<String, (String, String)>,
  /// member key_id -> (bot user id, username)
  pub member_bot_users: HashMap<String, (String, String)>,
  pub main_bot_user: Option<(String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum GatewayKind {
  Main,
  Member(String), // member key_id
}

// ---------------------------------------------------------------- tokens

fn local_key(dir: &Path) -> Option<[u8; 32]> {
  let path = dir.join("discord-bridge.key");
  if let Ok(raw) = std::fs::read_to_string(&path) {
    if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(raw.trim()) {
      if bytes.len() == 32 {
        let mut k = [0u8; 32];
        k.copy_from_slice(&bytes);
        return Some(k);
      }
    }
  }
  use rand::RngCore;
  let mut k = [0u8; 32];
  rand::rngs::OsRng.fill_bytes(&mut k);
  let _ = std::fs::create_dir_all(dir);
  let _ = std::fs::write(
    &path,
    base64::engine::general_purpose::STANDARD.encode(k),
  );
  Some(k)
}

pub fn encrypt_token(dir: &Path, plain: &str) -> String {
  let Some(key) = local_key(dir) else {
    return String::new();
  };
  use rand::RngCore;
  let mut nonce_bytes = [0u8; 12];
  rand::rngs::OsRng.fill_bytes(&mut nonce_bytes);
  let cipher = Aes256Gcm::new_from_slice(&key).expect("32-byte key");
  match cipher.encrypt(Nonce::from_slice(&nonce_bytes), plain.as_bytes()) {
    Ok(ct) => {
      let mut blob = nonce_bytes.to_vec();
      blob.extend_from_slice(&ct);
      format!(
        "enc:v1:{}",
        base64::engine::general_purpose::STANDARD.encode(blob)
      )
    }
    Err(_) => String::new(),
  }
}

pub fn decrypt_token(dir: &Path, enc: &str) -> Option<String> {
  let b64 = enc.strip_prefix("enc:v1:")?;
  let blob = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
  if blob.len() <= 12 {
    return None;
  }
  let key = local_key(dir)?;
  let cipher = Aes256Gcm::new_from_slice(&key).ok()?;
  let pt = cipher
    .decrypt(Nonce::from_slice(&blob[..12]), &blob[12..])
    .ok()?;
  String::from_utf8(pt).ok()
}

// ---------------------------------------------------------------- helpers

pub fn chunk_text(text: &str, limit: usize) -> Vec<String> {
  let mut out = Vec::new();
  let mut cur = String::new();
  for line in text.split('\n') {
    let piece = if cur.is_empty() {
      line.to_string()
    } else {
      format!("\n{line}")
    };
    if cur.chars().count() + piece.chars().count() > limit && !cur.is_empty() {
      out.push(cur);
      cur = line.to_string();
    } else {
      cur.push_str(&piece);
    }
    while cur.chars().count() > limit {
      let head: String = cur.chars().take(limit).collect();
      let tail: String = cur.chars().skip(limit).collect();
      out.push(head);
      cur = tail;
    }
  }
  if !cur.trim().is_empty() || out.is_empty() {
    out.push(cur);
  }
  out
}

fn client() -> reqwest::Client {
  reqwest::Client::builder()
    .timeout(Duration::from_secs(30))
    .build()
    .unwrap_or_else(|_| reqwest::Client::new())
}

async fn rest_json(
  token: &str,
  method: reqwest::Method,
  path: &str,
  body: Option<Value>,
) -> Result<Value, String> {
  let mut req = client()
    .request(method, format!("{DISCORD_API}{path}"))
    .header("Authorization", format!("Bot {token}"))
    .header("User-Agent", "MuseSwitcherDiscordBridge/1.0");
  if let Some(b) = body {
    req = req.json(&b);
  }
  let resp = req.send().await.map_err(|e| e.to_string())?;
  let status = resp.status();
  let text = resp.text().await.unwrap_or_default();
  if !status.is_success() {
    return Err(format!("Discord API {status}: {}", &text[..text.len().min(300)]));
  }
  if text.trim().is_empty() {
    return Ok(Value::Null);
  }
  serde_json::from_str(&text).map_err(|e| e.to_string())
}

pub async fn send_bot_message(
  token: &str,
  channel_id: &str,
  content: &str,
) -> Result<String, String> {
  let v = rest_json(
    token,
    reqwest::Method::POST,
    &format!("/channels/{channel_id}/messages"),
    Some(json!({ "content": content })),
  )
  .await?;
  Ok(v.get("id").and_then(|x| x.as_str()).unwrap_or_default().to_string())
}

pub async fn edit_bot_message(
  token: &str,
  channel_id: &str,
  message_id: &str,
  content: &str,
) -> Result<(), String> {
  rest_json(
    token,
    reqwest::Method::PATCH,
    &format!("/channels/{channel_id}/messages/{message_id}"),
    Some(json!({ "content": content })),
  )
  .await?;
  Ok(())
}

/// Percent-encode a string for use as a single URL path segment.
/// Keeps RFC 3986 unreserved characters; every other UTF-8 byte
/// becomes `%XX` (uppercase hex). Needed for emoji in reaction
/// routes, e.g. ⏳ -> `%E2%8F%B3`, ✅ -> `%E2%9C%85`,
/// ❌ -> `%E2%9D%8C`.
fn percent_encode_segment(s: &str) -> String {
  let mut out = String::with_capacity(s.len());
  for b in s.bytes() {
    match b {
      b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
        out.push(b as char);
      }
      _ => {
        out.push_str(&format!("%{b:02X}"));
      }
    }
  }
  out
}

/// Add the bot's own reaction to a message. `emoji` is the raw
/// unicode emoji (e.g. "⏳"); it is percent-encoded here.
pub async fn add_reaction(
  token: &str,
  channel_id: &str,
  message_id: &str,
  emoji: &str,
) -> Result<(), String> {
  rest_json(
    token,
    reqwest::Method::PUT,
    &format!(
      "/channels/{channel_id}/messages/{message_id}/reactions/{}/@me",
      percent_encode_segment(emoji)
    ),
    None,
  )
  .await?;
  Ok(())
}

/// Remove the bot's own reaction from a message.
pub async fn remove_own_reaction(
  token: &str,
  channel_id: &str,
  message_id: &str,
  emoji: &str,
) -> Result<(), String> {
  rest_json(
    token,
    reqwest::Method::DELETE,
    &format!(
      "/channels/{channel_id}/messages/{message_id}/reactions/{}/@me",
      percent_encode_segment(emoji)
    ),
    None,
  )
  .await?;
  Ok(())
}

/// Post a message with ✅ Setuju / ❌ Tolak approval buttons.
/// The button `custom_id`s are `muse-approve:{approval_id}` and
/// `muse-reject:{approval_id}`; clicks arrive as INTERACTION_CREATE
/// gateway events. Returns the new message id.
pub async fn send_approval_message(
  token: &str,
  channel_id: &str,
  content: &str,
  approval_id: &str,
) -> Result<String, String> {
  let v = rest_json(
    token,
    reqwest::Method::POST,
    &format!("/channels/{channel_id}/messages"),
    Some(json!({
      "content": content,
      "components": [{
        "type": 1,
        "components": [
          {
            "type": 2,
            "style": 3,
            "label": "✅ Setuju",
            "custom_id": format!("muse-approve:{approval_id}")
          },
          {
            "type": 2,
            "style": 4,
            "label": "❌ Tolak",
            "custom_id": format!("muse-reject:{approval_id}")
          }
        ]
      }]
    })),
  )
  .await?;
  Ok(v.get("id").and_then(|x| x.as_str()).unwrap_or_default().to_string())
}

/// Edit a message's content and strip its components (buttons),
/// e.g. after an approval decision so it can't be clicked again.
pub async fn edit_message_components(
  token: &str,
  channel_id: &str,
  message_id: &str,
  content: &str,
) -> Result<(), String> {
  rest_json(
    token,
    reqwest::Method::PATCH,
    &format!("/channels/{channel_id}/messages/{message_id}"),
    Some(json!({ "content": content, "components": [] })),
  )
  .await?;
  Ok(())
}

/// Respond to a component interaction (button click) with a
/// message (callback type 4). `ephemeral` sets flag 64 so only
/// the clicking user sees it. Must be sent within ~3s of the
/// INTERACTION_CREATE event or Discord shows "interaction failed".
pub async fn interaction_respond(
  token: &str,
  interaction_id: &str,
  interaction_token: &str,
  content: &str,
  ephemeral: bool,
) -> Result<(), String> {
  let mut data = json!({ "content": content });
  if ephemeral {
    data["flags"] = json!(64);
  }
  rest_json(
    token,
    reqwest::Method::POST,
    &format!("/interactions/{interaction_id}/{interaction_token}/callback"),
    Some(json!({ "type": 4, "data": data })),
  )
  .await?;
  Ok(())
}

pub async fn ensure_webhook(
  token: &str,
  channel_id: &str,
) -> Result<(String, String), String> {
  let list = rest_json(
    token,
    reqwest::Method::GET,
    &format!("/channels/{channel_id}/webhooks"),
    None,
  )
  .await?;
  if let Some(arr) = list.as_array() {
    for wh in arr {
      if wh.get("name").and_then(|n| n.as_str()) == Some("Muse Switcher") {
        if let (Some(id), Some(tok)) = (
          wh.get("id").and_then(|x| x.as_str()),
          wh.get("token").and_then(|x| x.as_str()),
        ) {
          return Ok((id.to_string(), tok.to_string()));
        }
      }
    }
  }
  let created = rest_json(
    token,
    reqwest::Method::POST,
    &format!("/channels/{channel_id}/webhooks"),
    Some(json!({ "name": "Muse Switcher" })),
  )
  .await?;
  let id = created.get("id").and_then(|x| x.as_str()).unwrap_or_default().to_string();
  let tok = created.get("token").and_then(|x| x.as_str()).unwrap_or_default().to_string();
  if id.is_empty() || tok.is_empty() {
    return Err("Webhook create returned no id/token".into());
  }
  Ok((id, tok))
}

pub async fn send_webhook_message(
  webhook_id: &str,
  webhook_token: &str,
  username: &str,
  avatar_url: Option<&str>,
  content: &str,
) -> Result<String, String> {
  let mut body = json!({ "content": content, "username": username });
  if let Some(av) = avatar_url.filter(|a| a.starts_with("http")) {
    body["avatar_url"] = json!(av);
  }
  let resp = client()
    .post(format!(
      "{DISCORD_API}/webhooks/{webhook_id}/{webhook_token}?wait=true"
    ))
    .json(&body)
    .send()
    .await
    .map_err(|e| e.to_string())?;
  let status = resp.status();
  let text = resp.text().await.unwrap_or_default();
  if !status.is_success() {
    return Err(format!("Webhook {status}: {}", &text[..text.len().min(300)]));
  }
  let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
  Ok(v.get("id").and_then(|x| x.as_str()).unwrap_or_default().to_string())
}

pub async fn edit_webhook_message(
  webhook_id: &str,
  webhook_token: &str,
  message_id: &str,
  content: &str,
) -> Result<(), String> {
  let resp = client()
    .patch(format!(
      "{DISCORD_API}/webhooks/{webhook_id}/{webhook_token}/messages/{message_id}"
    ))
    .json(&json!({ "content": content }))
    .send()
    .await
    .map_err(|e| e.to_string())?;
  if !resp.status().is_success() {
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    return Err(format!("Webhook edit {status}: {}", &text[..text.len().min(200)]));
  }
  Ok(())
}

pub async fn upload_file_bot(
  token: &str,
  channel_id: &str,
  path: &Path,
  caption: &str,
) -> Result<(), String> {
  let bytes = tokio::fs::read(path).await.map_err(|e| e.to_string())?;
  let name = path
    .file_name()
    .map(|n| n.to_string_lossy().to_string())
    .unwrap_or_else(|| "file".into());
  let part = reqwest::multipart::Part::bytes(bytes).file_name(name);
  let form = reqwest::multipart::Form::new()
    .text(
      "payload_json",
      json!({ "content": caption }).to_string(),
    )
    .part("files[0]", part);
  let resp = client()
    .post(format!("{DISCORD_API}/channels/{channel_id}/messages"))
    .header("Authorization", format!("Bot {token}"))
    .multipart(form)
    .send()
    .await
    .map_err(|e| e.to_string())?;
  if !resp.status().is_success() {
    return Err(format!("Upload {}", resp.status()));
  }
  Ok(())
}

pub async fn upload_file_webhook(
  webhook_id: &str,
  webhook_token: &str,
  username: &str,
  avatar_url: Option<&str>,
  path: &Path,
  caption: &str,
) -> Result<(), String> {
  let bytes = tokio::fs::read(path).await.map_err(|e| e.to_string())?;
  let name = path
    .file_name()
    .map(|n| n.to_string_lossy().to_string())
    .unwrap_or_else(|| "file".into());
  let part = reqwest::multipart::Part::bytes(bytes).file_name(name);
  let mut payload = json!({ "content": caption, "username": username });
  if let Some(av) = avatar_url.filter(|a| a.starts_with("http")) {
    payload["avatar_url"] = json!(av);
  }
  let form = reqwest::multipart::Form::new()
    .text("payload_json", payload.to_string())
    .part("files[0]", part);
  let resp = client()
    .post(format!(
      "{DISCORD_API}/webhooks/{webhook_id}/{webhook_token}?wait=true"
    ))
    .multipart(form)
    .send()
    .await
    .map_err(|e| e.to_string())?;
  if !resp.status().is_success() {
    return Err(format!("Webhook upload {}", resp.status()));
  }
  Ok(())
}

pub async fn download_attachment(url: &str, dest: &Path) -> Result<PathBuf, String> {
  let resp = client().get(url).send().await.map_err(|e| e.to_string())?;
  if !resp.status().is_success() {
    return Err(format!("Download {}", resp.status()));
  }
  let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
  if let Some(parent) = dest.parent() {
    let _ = tokio::fs::create_dir_all(parent).await;
  }
  tokio::fs::write(dest, &bytes).await.map_err(|e| e.to_string())?;
  Ok(dest.to_path_buf())
}

pub async fn channel_guild_id(token: &str, channel_id: &str) -> Result<String, String> {
  let v = rest_json(
    token,
    reqwest::Method::GET,
    &format!("/channels/{channel_id}"),
    None,
  )
  .await?;
  v.get("guild_id")
    .and_then(|g| g.as_str())
    .map(|s| s.to_string())
    .ok_or_else(|| "Channel has no guild_id (is it a server text channel?)".to_string())
}

/// Create/refresh mentionable roles named after each member's short
/// name (+ semua). Existing roles are reused and RENAMED: first by
/// stored role id, then by old name (e.g. a full-email role name from
/// an earlier sync), then by current name. Returns key -> role_id.
/// Needs Manage Roles; bot role must sit above the roles to edit them.
pub async fn sync_roles(
  token: &str,
  guild_id: &str,
  wanted: &[(String, String, Vec<String>)], // (key, role name, old names)
  stored_role_ids: &HashMap<String, String>,
) -> Result<HashMap<String, String>, String> {
  let existing = rest_json(
    token,
    reqwest::Method::GET,
    &format!("/guilds/{guild_id}/roles"),
    None,
  )
  .await?;
  let mut by_name: HashMap<String, String> = HashMap::new();
  let mut name_by_id: HashMap<String, String> = HashMap::new();
  if let Some(arr) = existing.as_array() {
    for r in arr {
      if let (Some(name), Some(id)) = (
        r.get("name").and_then(|n| n.as_str()),
        r.get("id").and_then(|i| i.as_str()),
      ) {
        by_name.insert(name.to_lowercase(), id.to_string());
        name_by_id.insert(id.to_string(), name.to_string());
      }
    }
  }
  let mut out = HashMap::new();
  for (key, name, old_names) in wanted {
    let existing_id = stored_role_ids
      .get(key)
      .filter(|id| name_by_id.contains_key(*id))
      .cloned()
      .or_else(|| {
        old_names
          .iter()
          .find_map(|old| by_name.get(&old.to_lowercase()).cloned())
      })
      .or_else(|| by_name.get(&name.to_lowercase()).cloned());
    if let Some(id) = existing_id {
      // Rename to the short name (no-op when already correct) and
      // ensure mentionable, keeping the same role id so old mentions
      // in channel history keep routing to this member.
      let _ = rest_json(
        token,
        reqwest::Method::PATCH,
        &format!("/guilds/{guild_id}/roles/{id}"),
        Some(json!({ "name": name, "mentionable": true })),
      )
      .await;
      out.insert(key.clone(), id);
    } else {
      let created = rest_json(
        token,
        reqwest::Method::POST,
        &format!("/guilds/{guild_id}/roles"),
        Some(json!({ "name": name, "mentionable": true, "permissions": "0" })),
      )
      .await?;
      if let Some(id) = created.get("id").and_then(|i| i.as_str()) {
        out.insert(key.clone(), id.to_string());
      }
    }
  }
  Ok(out)
}

// ---------------------------------------------------------------- gateway

pub async fn gateway_loop(
  mgr: Arc<AppManager>,
  app: AppHandle,
  token: String,
  kind: GatewayKind,
  generation: u64,
) {
  let mut backoff_secs = 2u64;
  loop {
    if mgr.discord_generation().await != generation {
      return;
    }
    match gateway_session(&mgr, &app, &token, &kind, generation).await {
      Ok(()) => {
        backoff_secs = 2;
      }
      Err(e) => {
        mgr.discord_log(&app, format!("Gateway error ({kind:?}): {e}")).await;
      }
    }
    if mgr.discord_generation().await != generation {
      return;
    }
    tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
    backoff_secs = (backoff_secs * 2).min(60);
  }
}

async fn gateway_session(
  mgr: &Arc<AppManager>,
  app: &AppHandle,
  token: &str,
  kind: &GatewayKind,
  generation: u64,
) -> Result<(), String> {
  let url = "wss://gateway.discord.gg/?v=10&encoding=json";
  let (ws, _) = tokio_tungstenite::connect_async(url)
    .await
    .map_err(|e| e.to_string())?;
  let (mut write, mut read) = ws.split();
  let mut heartbeat_ms: u64 = 41250;
  let mut seq: Option<i64> = None;
  let mut identified = false;
  let mut last_heartbeat = tokio::time::Instant::now();
  let mut heartbeat_acked = true;

  loop {
    if mgr.discord_generation().await != generation {
      let _ = write.send(Message::Close(None)).await;
      return Ok(());
    }
    let wait = Duration::from_millis(500);
    let next = tokio::time::timeout(wait, read.next()).await;
    // Heartbeat due?
    if identified && last_heartbeat.elapsed() >= Duration::from_millis(heartbeat_ms) {
      if !heartbeat_acked {
        return Err("Heartbeat not acknowledged; reconnecting".into());
      }
      let hb = json!({ "op": 1, "d": seq }).to_string();
      write
        .send(Message::Text(hb.into()))
        .await
        .map_err(|e| e.to_string())?;
      last_heartbeat = tokio::time::Instant::now();
      heartbeat_acked = false;
    }
    let msg = match next {
      Err(_) => continue, // timeout tick
      Ok(None) => return Err("Gateway closed".into()),
      Ok(Some(Err(e))) => return Err(e.to_string()),
      Ok(Some(Ok(m))) => m,
    };
    let text = match msg {
      Message::Text(t) => t.to_string(),
      Message::Binary(b) => String::from_utf8_lossy(&b).to_string(),
      Message::Ping(p) => {
        let _ = write.send(Message::Pong(p)).await;
        continue;
      }
      Message::Close(frame) => {
        let code = frame.map(|f| u16::from(f.code)).unwrap_or(0);
        // 4004 = authentication failed; do not hot-loop.
        if code == 4004 {
          mgr.discord_log(app, "Discord authentication failed: check the bot token.".into())
            .await;
          tokio::time::sleep(Duration::from_secs(30)).await;
        }
        return Err(format!("Gateway close code {code}"));
      }
      _ => continue,
    };
    let v: Value = match serde_json::from_str(&text) {
      Ok(v) => v,
      Err(_) => continue,
    };
    if let Some(s) = v.get("s").and_then(|x| x.as_i64()) {
      seq = Some(s);
    }
    let op = v.get("op").and_then(|x| x.as_i64()).unwrap_or(-1);
    match op {
      10 => {
        // Hello
        heartbeat_ms = v
          .get("d")
          .and_then(|d| d.get("heartbeat_interval"))
          .and_then(|h| h.as_u64())
          .unwrap_or(41250);
        let identify = json!({
          "op": 2,
          "d": {
            "token": token,
            "intents": GATEWAY_INTENTS,
            "properties": { "os": "windows", "browser": "muse-switcher", "device": "muse-switcher" }
          }
        })
        .to_string();
        write
          .send(Message::Text(identify.into()))
          .await
          .map_err(|e| e.to_string())?;
        identified = true;
        last_heartbeat = tokio::time::Instant::now();
        heartbeat_acked = true;
      }
      11 => {
        heartbeat_acked = true;
      }
      1 => {
        let hb = json!({ "op": 1, "d": seq }).to_string();
        let _ = write.send(Message::Text(hb.into())).await;
        last_heartbeat = tokio::time::Instant::now();
      }
      7 | 9 => {
        return Err(format!("Gateway requested reconnect (op {op})"));
      }
      0 => {
        let event = v.get("t").and_then(|t| t.as_str()).unwrap_or("");
        let data = v.get("d").cloned().unwrap_or(Value::Null);
        match event {
          "READY" => {
            let user = data.get("user").cloned().unwrap_or(Value::Null);
            let uid = user.get("id").and_then(|x| x.as_str()).unwrap_or_default().to_string();
            let uname = user
              .get("username")
              .and_then(|x| x.as_str())
              .unwrap_or_default()
              .to_string();
            mgr.discord_on_ready(app, kind.clone(), uid, uname).await;
          }
          "MESSAGE_CREATE" => {
            let m = Arc::clone(mgr);
            let a = app.clone();
            let k = kind.clone();
            tokio::spawn(async move {
              m.discord_on_message(&a, k, data).await;
            });
          }
          "INTERACTION_CREATE" => {
            // Button clicks (approval Setuju/Tolak) are posted by
            // the main bot, so only its gateway handles them.
            // Interactions are delivered regardless of intents.
            if *kind == GatewayKind::Main {
              let m = Arc::clone(mgr);
              let a = app.clone();
              tokio::spawn(async move {
                m.discord_on_interaction(&a, data).await;
              });
            }
          }
          _ => {}
        }
      }
      _ => {}
    }
  }
}
