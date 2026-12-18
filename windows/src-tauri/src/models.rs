use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> i64 {
  SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .map(|d| d.as_millis() as i64)
    .unwrap_or(0)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaDetail {
  pub plan_label: String,
  pub plan_value: String,
  pub plan_subtext: Option<String>,
  pub plan_used_percent: Option<i32>,
  pub extra_label: Option<String>,
  pub extra_value: Option<String>,
  pub extra_subtext: Option<String>,
  pub extra_used_percent: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MuseAccountRecord {
  pub id: String,
  pub alias: String,
  pub email: Option<String>,
  pub display_name: Option<String>,
  #[serde(default)]
  pub note: String,
  #[serde(default = "now_ms")]
  pub created_at_ms: i64,
  #[serde(default)]
  pub auto_alias: bool,
  pub proxy_url: Option<String>,
  pub timezone: Option<String>,
  pub avatar_url: Option<String>,
  pub quota_text: Option<String>,
  pub quota_percent: Option<i32>,
  pub quota_detail: Option<QuotaDetail>,
  #[serde(default = "default_unknown")]
  pub auth_state: String,
  pub cookie_expires_at_ms: Option<i64>,
  #[serde(default)]
  pub cookie_session_only: bool,
  pub last_synced_at_ms: Option<i64>,
  #[serde(default)]
  pub pinned: bool,
  #[serde(default)]
  pub tags: Vec<String>,
  #[serde(default)]
  pub email_locked: bool,
  /// Per-account auto-approve opt-in (v1.7.6), default OFF. Local to
  /// this device: stripped from backup/sync payloads, never in the
  /// plain cookie backup. `auto_approve` is the boolean mirror of
  /// `auto_approve_mode` ("off" | "filtered" | "full"); accounts
  /// marked ON before modes existed load as "filtered".
  #[serde(default)]
  pub auto_approve: bool,
  #[serde(default)]
  pub auto_approve_mode: String,
}

impl MuseAccountRecord {
  /// Short display name for group chat / Discord roles / webhooks.
  /// A user-set alias wins; an auto alias (full email) falls back to
  /// the profile display name, then the email local part, so Discord
  /// never shows "@user@dropmail.us" when a short name exists.
  pub fn short_name(&self) -> String {
    let alias = self.alias.trim();
    if !self.auto_alias && !alias.is_empty() && !alias.contains('@') {
      return alias.to_string();
    }
    if let Some(dn) = self.display_name.as_deref().map(str::trim) {
      if !dn.is_empty() && !dn.contains('@') {
        return dn.to_string();
      }
    }
    if let Some((local, _)) = alias.split_once('@') {
      if !local.is_empty() {
        return local.to_string();
      }
    }
    if alias.is_empty() {
      "Muse".to_string()
    } else {
      alias.to_string()
    }
  }

  pub fn auto_approve_mode_effective(&self) -> &'static str {
    match self.auto_approve_mode.as_str() {
      "filtered" => "filtered",
      "full" => "full",
      "off" => "off",
      _ => {
        if self.auto_approve {
          "filtered"
        } else {
          "off"
        }
      }
    }
  }

  pub fn auto_approve_on(&self) -> bool {
    self.auto_approve_mode_effective() != "off"
  }

  pub fn set_auto_approve_mode(&mut self, mode: &str) {
    self.auto_approve_mode = match mode {
      "filtered" => "filtered".into(),
      "full" => "full".into(),
      _ => "off".into(),
    };
    self.auto_approve = self.auto_approve_mode != "off";
  }
}

fn default_unknown() -> String {
  "unknown".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberKey {
  pub kind: String,
  pub id: String,
}

impl MemberKey {
  pub fn key_id(&self) -> String {
    format!("{}:{}", self.kind, self.id)
  }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupSharedSkill {
  pub id: String,
  pub name: String,
  #[serde(default)]
  pub description: String,
  #[serde(default)]
  pub content: String,
  #[serde(default = "default_true")]
  pub enabled: bool,
  pub global_skill_id: Option<String>,
}

fn default_true() -> bool {
  true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupMemberRole {
  pub member: MemberKey,
  pub role: String,
}

fn deserialize_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
  T: Default + Deserialize<'de>,
  D: serde::Deserializer<'de>,
{
  let opt = Option::deserialize(deserializer)?;
  Ok(opt.unwrap_or_default())
}

fn deserialize_thread_bindings<'de, D>(deserializer: D) -> Result<HashMap<String, String>, D::Error>
where
  D: serde::Deserializer<'de>,
{
  let val = Option::<serde_json::Value>::deserialize(deserializer)?;
  let mut map = HashMap::new();
  match val {
    Some(serde_json::Value::Object(obj)) => {
      for (k, v) in obj {
        if let Some(url) = v.as_str() {
          map.insert(k, url.to_string());
        } else if let Some(url) = v.get("threadUrl").and_then(|u| u.as_str()) {
          map.insert(k, url.to_string());
        }
      }
    }
    Some(serde_json::Value::Array(arr)) => {
      for item in arr {
        let Some(url) = item.get("threadUrl").and_then(|v| v.as_str()) else {
          continue;
        };
        if let Some(member) = item.get("member") {
          let kind = member.get("kind").and_then(|v| v.as_str()).unwrap_or("muse");
          if let Some(id) = member.get("id").and_then(|v| v.as_str()) {
            map.insert(format!("{kind}:{id}"), url.to_string());
          }
        }
      }
    }
    _ => {}
  }
  Ok(map)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupChatMessage {
  pub id: String,
  pub role: String,
  pub sender: Option<MemberKey>,
  pub sender_name: String,
  #[serde(default)]
  pub content: String,
  /// Inline reply images captured from the assistant DOM / reply
  /// text: local file paths (materialized) or remote URLs. Bridges
  /// send these as photos/attachments.
  #[serde(default)]
  pub images: Vec<String>,
  #[serde(default = "now_ms")]
  pub created_at_ms: i64,
  #[serde(default = "default_done")]
  pub status: String,
  #[serde(default)]
  pub targets: Vec<MemberKey>,
  pub error: Option<String>,
  pub stage_label: Option<String>,
  #[serde(default, deserialize_with = "deserialize_null_default")]
  pub hop_depth: i32,
  pub auto_routed_channel: Option<String>,
}

fn default_done() -> String {
  "done".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupChatRecord {
  pub id: String,
  pub name: String,
  #[serde(default)]
  pub members: Vec<MemberKey>,
  #[serde(default = "now_ms")]
  pub created_at_ms: i64,
  #[serde(default)]
  pub messages: Vec<GroupChatMessage>,
  #[serde(default)]
  pub shared_context: String,
  #[serde(default)]
  pub shared_skills: Vec<GroupSharedSkill>,
  #[serde(default)]
  pub member_roles: Vec<GroupMemberRole>,
  #[serde(default = "default_parallel")]
  pub workflow_mode: String,
  #[serde(default = "default_hops")]
  pub max_relay_hops: i32,
  #[serde(default, deserialize_with = "deserialize_thread_bindings")]
  pub thread_bindings: HashMap<String, String>,
}

fn default_parallel() -> String {
  "parallel".to_string()
}
fn default_hops() -> i32 {
  2
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalAgentRecord {
  pub id: String,
  pub kind: String,
  pub name: String,
  #[serde(default = "now_ms")]
  pub created_at_ms: i64,
  pub base_url: Option<String>,
  pub api_key: Option<String>,
  pub model: Option<String>,
  pub command: Option<String>,
  #[serde(default)]
  pub args: Vec<String>,
  pub workdir: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillRecord {
  pub id: String,
  pub name: String,
  pub slug: String,
  #[serde(default)]
  pub description: String,
  #[serde(default)]
  pub category: String,
  #[serde(default)]
  pub content: String,
  #[serde(default = "default_true")]
  pub enabled: bool,
  #[serde(default = "default_global")]
  pub scope: String,
  pub source_path: Option<String>,
  pub plugin_id: Option<String>,
  #[serde(default = "now_ms")]
  pub updated_at_ms: i64,
}

fn default_global() -> String {
  "global".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginSlashCommand {
  pub command: String,
  pub title: String,
  #[serde(default)]
  pub description: String,
  pub template: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginWebhookAction {
  pub id: String,
  pub name: String,
  #[serde(default)]
  pub description: String,
  pub url: String,
  pub method: String,
  pub headers: Option<HashMap<String, String>>,
  pub body_template: Option<String>,
  pub insert_mode: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginBundledSkill {
  pub name: String,
  pub slug: Option<String>,
  #[serde(default)]
  pub description: String,
  pub category: Option<String>,
  pub content: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginRecord {
  pub id: String,
  pub name: String,
  pub version: String,
  #[serde(default)]
  pub description: String,
  #[serde(default)]
  pub author: String,
  #[serde(default)]
  pub builtin: bool,
  #[serde(default = "default_true")]
  pub enabled: bool,
  #[serde(default)]
  pub category: String,
  #[serde(default)]
  pub config: HashMap<String, serde_json::Value>,
  pub custom_css: Option<String>,
  pub slash_commands: Option<Vec<PluginSlashCommand>>,
  pub webhooks: Option<Vec<PluginWebhookAction>>,
  pub bundled_skills: Option<Vec<PluginBundledSkill>>,
  #[serde(default = "now_ms")]
  pub updated_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickPromptRecord {
  pub id: String,
  pub label: String,
  pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteAdapterConfig {
  pub id: String,
  pub name: String,
  #[serde(default)]
  pub host_patterns: Vec<String>,
  #[serde(default)]
  pub composer_selectors: Vec<String>,
  #[serde(default)]
  pub send_button_selectors: Vec<String>,
  #[serde(default)]
  pub stop_button_selectors: Vec<String>,
  #[serde(default)]
  pub message_list_selectors: Vec<String>,
  #[serde(default)]
  pub assistant_message_selectors: Vec<String>,
  #[serde(default)]
  pub new_chat_selectors: Vec<String>,
  pub new_chat_url: Option<String>,
  #[serde(default)]
  pub thread_url_patterns: Vec<String>,
  #[serde(default)]
  pub transient_status_words: Vec<String>,
  #[serde(default)]
  pub chat_api_patterns: Vec<String>,
  #[serde(default)]
  pub prefer_enter_submit: bool,
  #[serde(default)]
  pub async_agent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteAdaptersSnapshot {
  pub adapters: Vec<SiteAdapterConfig>,
  pub has_overrides: bool,
  pub override_json: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebDavConfig {
  #[serde(default)]
  pub url: String,
  #[serde(default)]
  pub username: String,
  #[serde(default)]
  pub password: String,
  #[serde(default = "default_dav_file")]
  pub filename: String,
}

fn default_dav_file() -> String {
  "muse-switcher-sync.musebackup".to_string()
}

impl Default for WebDavConfig {
  fn default() -> Self {
    Self {
      url: String::new(),
      username: String::new(),
      password: String::new(),
      filename: default_dav_file(),
    }
  }
}

pub fn generate_random_hex(byte_count: usize) -> String {
  use rand::RngCore;
  let mut buf = vec![0u8; byte_count];
  rand::rngs::OsRng.fill_bytes(&mut buf);
  buf.iter().map(|b| format!("{:02x}", b)).collect()
}

pub fn generate_relay_e2ee_key() -> String {
  use base64::Engine;
  use rand::RngCore;
  let mut buf = [0u8; 32];
  rand::rngs::OsRng.fill_bytes(&mut buf);
  base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(buf)
}

fn default_relay_port() -> u16 {
  17420
}
fn default_relay_token() -> String {
  generate_random_hex(16)
}
fn default_relay_room() -> String {
  generate_random_hex(12)
}
fn default_relay_key() -> String {
  generate_relay_e2ee_key()
}
fn default_mobile_base_url() -> String {
  "https://fallahibagaskara.github.io/muse-switcher/mobile/".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayConfig {
  #[serde(default)]
  pub enabled: bool,
  #[serde(default = "default_relay_port")]
  pub port: u16,
  #[serde(default = "default_relay_token")]
  pub token: String,
  #[serde(default)]
  pub relay_url: String,
  #[serde(default = "default_relay_room")]
  pub room_id: String,
  #[serde(default = "default_relay_key")]
  pub e2ee_key: String,
  #[serde(default = "default_mobile_base_url")]
  pub mobile_base_url: String,
}

impl Default for RelayConfig {
  fn default() -> Self {
    Self {
      enabled: false,
      port: default_relay_port(),
      token: default_relay_token(),
      relay_url: String::new(),
      room_id: default_relay_room(),
      e2ee_key: default_relay_key(),
      mobile_base_url: default_mobile_base_url(),
    }
  }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayState {
  pub running: bool,
  pub port: u16,
  pub lan_urls: Vec<String>,
  pub pair_url: Option<String>,
  pub remote_connected: bool,
  pub remote_pair_url: Option<String>,
  pub last_client_at_ms: Option<i64>,
  pub connected_peers: usize,
  pub error: Option<String>,
}

impl RelayState {
  pub fn idle(port: u16) -> Self {
    Self {
      running: false,
      port,
      lan_urls: Vec::new(),
      pair_url: None,
      remote_connected: false,
      remote_pair_url: None,
      last_client_at_ms: None,
      connected_peers: 0,
      error: None,
    }
  }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
  #[serde(default = "default_system")]
  pub theme: String,
  #[serde(default = "default_true")]
  pub minimize_to_tray: bool,
  #[serde(default = "default_shortcut")]
  pub global_shortcut: String,
  #[serde(default)]
  pub auto_approve: bool,
  #[serde(default)]
  pub isolate_same_proxy_keep_alive: bool,
  #[serde(default = "default_warm_limit")]
  pub same_proxy_warm_limit: i32,
  #[serde(default = "default_true")]
  pub pause_background_connections: bool,
  #[serde(default = "default_true")]
  pub desktop_notifications: bool,
  #[serde(default = "default_sync_mins")]
  pub silent_sync_interval_mins: i32,
  #[serde(default)]
  pub skills_watch_dir: String,
  #[serde(default)]
  pub webdav: WebDavConfig,
  #[serde(default = "default_true")]
  pub auto_check_updates: bool,
  #[serde(default)]
  pub relay: RelayConfig,
}

fn default_system() -> String {
  "system".to_string()
}
fn default_shortcut() -> String {
  "CommandOrControl+Shift+M".to_string()
}
fn default_warm_limit() -> i32 {
  2
}
fn default_sync_mins() -> i32 {
  15
}

impl Default for AppSettings {
  fn default() -> Self {
    Self {
      theme: default_system(),
      minimize_to_tray: true,
      global_shortcut: default_shortcut(),
      auto_approve: false,
      isolate_same_proxy_keep_alive: false,
      same_proxy_warm_limit: 2,
      pause_background_connections: true,
      desktop_notifications: true,
      silent_sync_interval_mins: 15,
      skills_watch_dir: String::new(),
      webdav: WebDavConfig::default(),
      auto_check_updates: true,
      relay: RelayConfig::default(),
    }
  }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateState {
  pub status: String,
  pub current_version: String,
  pub latest_version: Option<String>,
  pub has_update: bool,
  pub release_title: Option<String>,
  pub release_notes: Option<String>,
  pub release_url: Option<String>,
  pub download_url: Option<String>,
  pub asset_name: Option<String>,
  pub asset_size: Option<i64>,
  pub published_at: Option<String>,
  pub checked_at_ms: Option<i64>,
  pub progress: f64,
  pub message: Option<String>,
}

impl UpdateState {
  pub fn initial(ver: &str) -> Self {
    Self {
      status: "idle".to_string(),
      current_version: ver.to_string(),
      latest_version: None,
      has_update: false,
      release_title: None,
      release_notes: None,
      release_url: None,
      download_url: None,
      asset_name: None,
      asset_size: None,
      published_at: None,
      checked_at_ms: None,
      progress: 0.0,
      message: None,
    }
  }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CookieSpec {
  pub name: String,
  pub value: String,
  pub domain: String,
  pub path: String,
  pub secure: bool,
  pub http_only: bool,
  pub same_site: Option<String>,
  pub expiration_date: Option<f64>,
  pub host_only: Option<bool>,
  pub session: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountPageError {
  pub account_id: String,
  pub message: String,
}

/// Live per-account proxy state for the card/sub-bar badge; `label`
/// is scheme://host:port, never credentials. Mirrors macOS Models.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountProxyState {
  pub account_id: String,
  pub state: String,
  pub label: String,
  pub exit_ip: Option<String>,
  pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountBotState {
  pub account_id: String,
  pub status: String,
}

/// One auto-approved click for the audit log: time + account + button
/// label only, never the approval card's text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoApproveLogEntry {
  pub id: String,
  pub account_id: String,
  pub alias: String,
  pub at_ms: i64,
  pub label: String,
  /// "filtered" | "full" — which mode clicked. Absent in old entries.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub mode: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadItemRecord {
  pub id: String,
  pub filename: String,
  pub path: String,
  pub received_bytes: i64,
  pub total_bytes: i64,
  pub status: String,
  pub error: Option<String>,
  pub updated_at_ms: i64,
}


/// Discord Bridge plugin config. Tokens are stored AES-256-GCM
/// encrypted (enc:v1:...) with a local key file; never exported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscordChannelMapping {
  pub channel_id: String,
  #[serde(default)]
  pub member_aliases: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscordBridgeConfig {
  #[serde(default)]
  pub bot_token_enc: String,
  #[serde(default)]
  pub channel_id: String,
  #[serde(default)]
  pub group_id: String,
  #[serde(default = "default_true")]
  pub streaming: bool,
  #[serde(default = "default_true")]
  pub notify_on_complete: bool,
  #[serde(default = "default_notify_threshold")]
  pub notify_threshold_secs: i64,
  #[serde(default)]
  pub channel_mappings: Vec<DiscordChannelMapping>,
  /// member key_id ("muse:<accountId>") -> encrypted bot token
  #[serde(default)]
  pub member_bot_tokens_enc: HashMap<String, String>,
  /// member key_id (or "semua") -> Discord role id
  #[serde(default)]
  pub role_ids: HashMap<String, String>,
  #[serde(default)]
  pub guild_id: String,
  #[serde(default)]
  pub auto_connect: bool,
  /// Reaction receipts on command messages (⏳/✅/❌).
  #[serde(default = "default_true")]
  pub reaction_receipts: bool,
  /// Sensitive-action approval via Discord buttons.
  #[serde(default = "default_true")]
  pub sensitive_approval: bool,
  /// Discord user id allowed to press approval buttons.
  #[serde(default)]
  pub approver_user_id: String,
}

fn default_notify_threshold() -> i64 { 60 }

impl Default for DiscordBridgeConfig {
  fn default() -> Self {
    Self {
      bot_token_enc: String::new(),
      channel_id: String::new(),
      group_id: String::new(),
      streaming: true,
      notify_on_complete: true,
      notify_threshold_secs: 60,
      channel_mappings: Vec::new(),
      member_bot_tokens_enc: HashMap::new(),
      role_ids: HashMap::new(),
      guild_id: String::new(),
      auto_connect: false,
      reaction_receipts: true,
      sensitive_approval: true,
      approver_user_id: String::new(),
    }
  }
}

/// Telegram Bridge plugin config. Token encrypted like Discord's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TelegramBridgeConfig {
  #[serde(default)]
  pub bot_token_enc: String,
  /// Only messages from this chat id are accepted (access control).
  #[serde(default)]
  pub chat_id: String,
  #[serde(default)]
  pub group_id: String,
  #[serde(default = "default_true")]
  pub streaming: bool,
  #[serde(default = "default_true")]
  pub notify_on_complete: bool,
  #[serde(default = "default_notify_threshold")]
  pub notify_threshold_secs: i64,
  #[serde(default)]
  pub auto_connect: bool,
  /// member key_id ("muse:<accountId>") -> encrypted bot token.
  /// Each member bot is a real Telegram bot, so @username mentions
  /// autocomplete in Telegram clients.
  #[serde(default)]
  pub member_bot_tokens_enc: HashMap<String, String>,
  /// member key_id -> bot @username learned from getMe (persisted so
  /// group dedup works before the member bot finishes connecting).
  #[serde(default)]
  pub member_bot_usernames: HashMap<String, String>,
}

impl Default for TelegramBridgeConfig {
  fn default() -> Self {
    Self {
      bot_token_enc: String::new(),
      chat_id: String::new(),
      group_id: String::new(),
      streaming: true,
      notify_on_complete: true,
      notify_threshold_secs: 60,
      auto_connect: false,
      member_bot_tokens_enc: HashMap::new(),
      member_bot_usernames: HashMap::new(),
    }
  }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TelegramBridgeConfigView {
  pub has_bot_token: bool,
  pub chat_id: String,
  pub group_id: String,
  pub streaming: bool,
  pub notify_on_complete: bool,
  pub notify_threshold_secs: i64,
  pub auto_connect: bool,
  pub member_bot_token_keys: Vec<String>,
  pub member_bot_usernames: HashMap<String, String>,
}

impl TelegramBridgeConfig {
  pub fn view(&self) -> TelegramBridgeConfigView {
    TelegramBridgeConfigView {
      has_bot_token: !self.bot_token_enc.is_empty(),
      chat_id: self.chat_id.clone(),
      group_id: self.group_id.clone(),
      streaming: self.streaming,
      notify_on_complete: self.notify_on_complete,
      notify_threshold_secs: self.notify_threshold_secs,
      auto_connect: self.auto_connect,
      member_bot_token_keys: self.member_bot_tokens_enc.keys().cloned().collect(),
      member_bot_usernames: self.member_bot_usernames.clone(),
    }
  }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TelegramBridgeState {
  pub status: String,
  pub bot_username: Option<String>,
  /// member key_id -> "@username" / status of its own bot.
  #[serde(default)]
  pub member_bots: HashMap<String, String>,
  pub log: Vec<String>,
  pub error: Option<String>,
}

impl Default for TelegramBridgeState {
  fn default() -> Self {
    Self {
      status: "disconnected".into(),
      bot_username: None,
      member_bots: HashMap::new(),
      log: Vec::new(),
      error: None,
    }
  }
}

/// Redacted config view sent to the renderer (no token material).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscordBridgeConfigView {
  pub has_bot_token: bool,
  pub channel_id: String,
  pub group_id: String,
  pub streaming: bool,
  pub notify_on_complete: bool,
  pub notify_threshold_secs: i64,
  pub channel_mappings: Vec<DiscordChannelMapping>,
  pub member_bot_token_keys: Vec<String>,
  pub role_ids: HashMap<String, String>,
  pub guild_id: String,
  pub auto_connect: bool,
  pub reaction_receipts: bool,
  pub sensitive_approval: bool,
  pub approver_user_id: String,
}

impl DiscordBridgeConfig {
  pub fn view(&self) -> DiscordBridgeConfigView {
    DiscordBridgeConfigView {
      has_bot_token: !self.bot_token_enc.is_empty(),
      channel_id: self.channel_id.clone(),
      group_id: self.group_id.clone(),
      streaming: self.streaming,
      notify_on_complete: self.notify_on_complete,
      notify_threshold_secs: self.notify_threshold_secs,
      channel_mappings: self.channel_mappings.clone(),
      member_bot_token_keys: self.member_bot_tokens_enc.keys().cloned().collect(),
      role_ids: self.role_ids.clone(),
      guild_id: self.guild_id.clone(),
      auto_connect: self.auto_connect,
      reaction_receipts: self.reaction_receipts,
      sensitive_approval: self.sensitive_approval,
      approver_user_id: self.approver_user_id.clone(),
    }
  }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscordBridgeState {
  pub status: String, // disconnected | connecting | connected | error
  pub bot_username: Option<String>,
  pub bot_user_id: Option<String>,
  pub member_bots: HashMap<String, String>, // member key_id -> "username (id)" / status
  pub log: Vec<String>,
  pub error: Option<String>,
}

impl Default for DiscordBridgeState {
  fn default() -> Self {
    Self {
      status: "disconnected".into(),
      bot_username: None,
      bot_user_id: None,
      member_bots: HashMap::new(),
      log: Vec::new(),
      error: None,
    }
  }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MuseStoreFile {
  #[serde(default = "default_store_ver")]
  pub version: i32,
  #[serde(default)]
  pub accounts: Vec<MuseAccountRecord>,
  pub last_active_account_id: Option<String>,
  #[serde(default)]
  pub group_chats: Vec<GroupChatRecord>,
  #[serde(default)]
  pub external_agents: Vec<ExternalAgentRecord>,
  #[serde(default)]
  pub skills: Vec<SkillRecord>,
  #[serde(default)]
  pub plugins: Vec<PluginRecord>,
  #[serde(default = "default_quick_prompts")]
  pub quick_prompts: Vec<QuickPromptRecord>,
  #[serde(default)]
  pub site_adapter_overrides: Vec<SiteAdapterConfig>,
  #[serde(default)]
  pub settings: AppSettings,
  /// Audit log of auto-approved clicks (newest last, capped). Local
  /// only: not part of any backup/sync payload.
  #[serde(default)]
  pub auto_approve_log: Vec<AutoApproveLogEntry>,
  /// Discord Bridge config (encrypted tokens). Local only.
  #[serde(default)]
  pub discord_bridge: DiscordBridgeConfig,
  /// Telegram Bridge config (encrypted token). Local only.
  #[serde(default)]
  pub telegram_bridge: TelegramBridgeConfig,
}

fn default_store_ver() -> i32 {
  3
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagerSnapshot {
  pub platform: String,
  pub app_version: String,
  pub active_section: String,
  pub accounts: Vec<MuseAccountRecord>,
  pub active_account_id: Option<String>,
  pub warm_account_ids: Vec<String>,
  pub account_errors: Vec<AccountPageError>,
  pub account_bot_states: Vec<AccountBotState>,
  pub proxy_states: Vec<AccountProxyState>,
  pub syncing_account_ids: Vec<String>,
  pub group_chats: Vec<GroupChatRecord>,
  pub active_group_id: Option<String>,
  pub external_agents: Vec<ExternalAgentRecord>,
  pub skills: Vec<SkillRecord>,
  pub plugins: Vec<PluginRecord>,
  pub quick_prompts: Vec<QuickPromptRecord>,
  pub site_adapters: SiteAdaptersSnapshot,
  pub settings: AppSettings,
  pub global_shortcut_active: bool,
  pub global_shortcut_error: Option<String>,
  pub notice: Option<String>,
  pub user_data_dir: String,
  pub skills_dir: String,
  pub update_state: UpdateState,
  pub downloads: Vec<DownloadItemRecord>,
  pub relay_state: RelayState,
  pub auto_approve_log: Vec<AutoApproveLogEntry>,
  pub discord_config: DiscordBridgeConfigView,
  pub discord_state: DiscordBridgeState,
  pub telegram_config: TelegramBridgeConfigView,
  pub telegram_state: TelegramBridgeState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyTestResult {
  pub ok: bool,
  pub status_code: Option<i32>,
  pub latency_ms: i64,
  pub message: String,
}

fn default_backup_version() -> i32 {
  1
}
fn default_backup_kdf() -> String {
  "pbkdf2-sha256".to_string()
}
fn default_backup_iterations() -> u32 {
  120_000
}
fn default_backup_cipher() -> String {
  "AES-256-GCM".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupPayload {
  #[serde(default = "default_backup_version")]
  pub version: i32,
  #[serde(default = "now_ms")]
  pub exported_at_ms: i64,
  #[serde(default)]
  pub accounts: Vec<MuseAccountRecord>,
  #[serde(default)]
  pub account_cookies: HashMap<String, Vec<CookieSpec>>,
  #[serde(default)]
  pub group_chats: Vec<GroupChatRecord>,
  #[serde(default)]
  pub external_agents: Vec<ExternalAgentRecord>,
  #[serde(default)]
  pub skills: Vec<SkillRecord>,
  #[serde(default)]
  pub plugins: Vec<PluginRecord>,
  #[serde(default)]
  pub site_adapter_overrides: Vec<SiteAdapterConfig>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupSummary {
  #[serde(default)]
  pub account_count: usize,
  #[serde(default)]
  pub cookie_account_count: usize,
  #[serde(default)]
  pub group_count: usize,
  #[serde(default)]
  pub skill_count: usize,
  #[serde(default)]
  pub plugin_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupEnvelope {
  pub format: String,
  #[serde(default = "default_backup_version")]
  pub version: i32,
  #[serde(default = "default_backup_kdf")]
  pub kdf: String,
  #[serde(default = "default_backup_iterations")]
  pub iterations: u32,
  #[serde(default = "default_backup_cipher")]
  pub cipher: String,
  pub salt: String,
  pub iv: String,
  pub tag: String,
  pub ciphertext: String,
  #[serde(default = "now_ms", alias = "createdAtMs")]
  pub exported_at_ms: i64,
  #[serde(default)]
  pub summary: BackupSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncImportSummary {
  pub added_accounts: usize,
  pub updated_accounts: usize,
  pub imported_cookie_accounts: usize,
  pub merged_groups: usize,
  pub merged_external_agents: usize,
  pub merged_skills: usize,
  pub merged_plugins: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebDavTestResult {
  pub ok: bool,
  pub status_code: Option<i32>,
  pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebDavPushResult {
  pub ok: bool,
  pub remote_url: String,
  pub account_count: usize,
  pub size_bytes: usize,
}

pub fn default_quick_prompts() -> Vec<QuickPromptRecord> {
  vec![
    QuickPromptRecord {
      id: "qp-summary".into(),
      label: "Summarize key points".into(),
      content: "Distill the above into 3-5 core conclusions and list the next action items:".into(),
    },
    QuickPromptRecord {
      id: "qp-verify".into(),
      label: "Verify sources".into(),
      content: "Check the key facts and data sources in the above conclusions one by one, and flag anything uncertain:".into(),
    },
    QuickPromptRecord {
      id: "qp-table".into(),
      label: "Convert to table".into(),
      content: "Organize the above information into a structured Markdown comparison table, highlighting differences and conclusions:".into(),
    },
    QuickPromptRecord {
      id: "qp-continue".into(),
      label: "Go deeper".into(),
      content: "Continue developing the current line of thought in detail, adding actionable plans and potential risks:".into(),
    },
  ]
}

pub fn default_skills(ts: i64) -> Vec<SkillRecord> {
  vec![
    SkillRecord {
      id: "skill-research-brief".into(),
      name: "In-depth research brief".into(),
      slug: "research-brief".into(),
      description: "Lead with conclusions, then organize by facts, data sources, competitor comparison, risks, and recommendations.".into(),
      category: "Research".into(),
      content: "# In-depth research brief rules\n- Open with core conclusions in 3 sentences or fewer.\n- Separate [Verified facts] from [Reasonable inferences]; cite sources or evidence for key conclusions.\n- List at least 2 counterpoints or potential risks.\n- End with an actionable next-steps checklist.".into(),
      enabled: true,
      scope: "global".into(),
      source_path: None,
      plugin_id: None,
      updated_at_ms: ts,
    },
    SkillRecord {
      id: "skill-code-reviewer".into(),
      name: "Strict code review".into(),
      slug: "code-reviewer".into(),
      description: "Find security holes, concurrency races, and edge-case defects by P0/P1/P2 priority, with minimal fix patches.".into(),
      category: "Engineering".into(),
      content: "# Strict code review checklist\n- Grade findings P0 (blocking/security), P1 (logic defects/performance), P2 (maintainability).\n- Focus on null/empty boundaries, concurrency locks, auth bypass, swallowed errors, and resource leaks.\n- For each issue give the exact code location and the smallest viable fix.".into(),
      enabled: true,
      scope: "global".into(),
      source_path: None,
      plugin_id: None,
      updated_at_ms: ts,
    },
    SkillRecord {
      id: "skill-concise-cn".into(),
      name: "Concise expression".into(),
      slug: "concise-cn".into(),
      description: "Cut filler and pleasantries, get straight to the point, prefer short sentences and structured lists.".into(),
      category: "Writing".into(),
      content: "# Concise expression rules\n- No opening pleasantries or restating the question.\n- Prefer numbered lists and Markdown tables for complex information.\n- If a key premise is missing, give the best default answer first, then add 1-2 clarifying questions.".into(),
      enabled: true,
      scope: "global".into(),
      source_path: None,
      plugin_id: None,
      updated_at_ms: ts,
    },
  ]
}

pub fn default_builtin_plugins(ts: i64) -> Vec<PluginRecord> {
  let mut p1_cfg = HashMap::new();
  p1_cfg.insert("preferSingleAllow".into(), serde_json::json!(true));
  p1_cfg.insert("cooldownMs".into(), serde_json::json!(4000));
  p1_cfg.insert("extraDangerKeywords".into(), serde_json::json!(""));

  let mut p2_cfg = HashMap::new();
  p2_cfg.insert("triggerPrefix".into(), serde_json::json!("/"));

  let mut p3_cfg = HashMap::new();
  p3_cfg.insert("includeTimestamp".into(), serde_json::json!(true));

  let mut p4_cfg = HashMap::new();
  p4_cfg.insert("wideChat".into(), serde_json::json!(true));

  let mut p5_cfg = HashMap::new();
  p5_cfg.insert("intervalMins".into(), serde_json::json!(15));
  p5_cfg.insert("isolateSameProxy".into(), serde_json::json!(false));

  vec![
    PluginRecord {
      id: "builtin-auto-approve".into(),
      name: "Muse auto-approve guard".into(),
      version: "1.0.0".into(),
      description: "Per-account opt-in (off by default): choose Filtered or Full in an account's settings and only that account auto-clicks one-time tool Allow buttons. Filtered keeps payment, sending mail/messages to people, pure deletes, passwords and anything ambiguous manual; Full allows every standard one-time Allow card. Always allow is never clicked in either mode. This plugin toggle does not enable it; it only carries the cooldown / extra danger-word config.".into(),
      author: "Muse Switcher".into(),
      builtin: true,
      enabled: false,
      category: "automation".into(),
      config: p1_cfg,
      custom_css: None,
      slash_commands: None,
      webhooks: None,
      bundled_skills: None,
      updated_at_ms: ts,
    },
    PluginRecord {
      id: "builtin-quick-skill-palette".into(),
      name: "In-page Skill shortcuts (/slash)".into(),
      version: "1.0.0".into(),
      description: "Type / in the Muse composer to trigger global Skill and plugin shortcut autocomplete, expand skill templates in one click, and inject from the top bar.".into(),
      author: "Muse Switcher".into(),
      builtin: true,
      enabled: true,
      category: "prompt".into(),
      config: p2_cfg,
      custom_css: None,
      slash_commands: Some(vec![
        PluginSlashCommand {
          command: "summary".into(),
          title: "Summarize key points".into(),
          description: "Distill the current content into 3-5 core conclusions".into(),
          template: "Distill the following into 3-5 core conclusions and list the to-dos:\n\n{{input}}".into(),
        },
        PluginSlashCommand {
          command: "translate".into(),
          title: "Translate (faithful & natural)".into(),
          description: "Auto-detect the language and produce a natural, fluent translation".into(),
          template: "Translate the following naturally and fluently (Chinese to English, other languages to English), keeping terminology accurate:\n\n{{input}}".into(),
        },
      ]),
      webhooks: None,
      bundled_skills: None,
      updated_at_ms: ts,
    },
    PluginRecord {
      id: "builtin-conversation-exporter".into(),
      name: "Export Muse chat as Markdown".into(),
      version: "1.0.0".into(),
      description: "Extract the full message history of the current Muse session in one click and export it as a structured Markdown file.".into(),
      author: "Muse Switcher".into(),
      builtin: true,
      enabled: true,
      category: "automation".into(),
      config: p3_cfg,
      custom_css: None,
      slash_commands: None,
      webhooks: None,
      bundled_skills: None,
      updated_at_ms: ts,
    },
    PluginRecord {
      id: "builtin-custom-theme-css".into(),
      name: "Muse page layout & style enhancer".into(),
      version: "1.0.0".into(),
      description: "Safely inject custom CSS into Muse pages (wide chat, compact typography, hide redundant banners, etc.).".into(),
      author: "Muse Switcher".into(),
      builtin: true,
      enabled: false,
      category: "ui".into(),
      config: p4_cfg,
      custom_css: Some("/* Muse wide reading enhancer */\nmain [class*='max-w-'] { max-width: 1080px !important; }".into()),
      slash_commands: None,
      webhooks: None,
      bundled_skills: None,
      updated_at_ms: ts,
    },
    PluginRecord {
      id: "builtin-quota-keepalive".into(),
      name: "Background keepalive & quota patrol".into(),
      version: "1.0.0".into(),
      description: "Periodically check signed-in Muse accounts for session validity and subscription/extra quota, with background warm-up instant switching and optional same-proxy isolation.".into(),
      author: "Muse Switcher".into(),
      builtin: true,
      enabled: true,
      category: "automation".into(),
      config: p5_cfg,
      custom_css: None,
      slash_commands: None,
      webhooks: None,
      bundled_skills: None,
      updated_at_ms: ts,
    },
    PluginRecord {
      id: "builtin-discord-bridge".into(),
      name: "Discord Bridge".into(),
      version: "1.0.0".into(),
      description: "Connect a Discord channel to your Muse group chat. Mention members with @roles, split tasks per mention, stream replies via webhook, control with !commands, multi-channel and per-member bots.".into(),
      author: "Muse Switcher".into(),
      builtin: true,
      enabled: false,
      category: "connector".into(),
      config: HashMap::new(),
      custom_css: None,
      slash_commands: None,
      webhooks: None,
      bundled_skills: None,
      updated_at_ms: ts,
    },
    PluginRecord {
      id: "builtin-telegram-bridge".into(),
      name: "Telegram Bridge".into(),
      version: "1.0.0".into(),
      description: "Connect a Telegram bot to your Muse group chat. Mention members with @shortname, split tasks per mention, stream replies, control with !commands, optional separate bot per Muse for real @username mentions. Only your configured chat ID is accepted.".into(),
      author: "Muse Switcher".into(),
      builtin: true,
      enabled: false,
      category: "connector".into(),
      config: HashMap::new(),
      custom_css: None,
      slash_commands: None,
      webhooks: None,
      bundled_skills: None,
      updated_at_ms: ts,
    },
  ]
}

pub fn ensure_builtin_plugins(existing: Vec<PluginRecord>) -> Vec<PluginRecord> {
  let defaults = default_builtin_plugins(now_ms());
  let mut by_id: HashMap<String, PluginRecord> = HashMap::new();
  for p in &existing {
    by_id.insert(p.id.clone(), p.clone());
  }
  let mut out = Vec::new();
  for def in defaults {
    if let Some(mut prev) = by_id.remove(&def.id) {
      prev.builtin = true;
      prev.name = def.name.clone();
      prev.description = def.description.clone();
      prev.version = def.version.clone();
      prev.author = def.author.clone();
      prev.category = def.category.clone();
      for (k, v) in def.config {
        prev.config.entry(k).or_insert(v);
      }
      out.push(prev);
    } else {
      out.push(def);
    }
  }
  for custom in existing {
    if !custom.builtin {
      out.push(custom);
    }
  }
  out
}

pub fn builtin_site_adapters() -> Vec<SiteAdapterConfig> {
  let sv = |items: &[&str]| items.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
  vec![
    SiteAdapterConfig {
      id: "muse".into(),
      name: "Muse · Meta".into(),
      host_patterns: sv(&["muse.ai", "*.muse.ai"]),
      composer_selectors: sv(&["textarea[placeholder*=\"消息\"]", "textarea[placeholder*=\"Message\" i]", "textarea"]),
      send_button_selectors: sv(&["button[aria-label*=\"发送\"]", "button[title*=\"发送\"]", "button[aria-label*=\"Send\" i]", "button[type=\"submit\"]"]),
      stop_button_selectors: sv(&["button[aria-label*=\"停止\"]", "button[aria-label*=\"Stop\" i]", "button[data-testid*=\"stop\" i]"]),
      message_list_selectors: sv(&["[data-testid=\"message-list\"]"]),
      assistant_message_selectors: sv(&["[data-message-author-role=\"assistant\"]", "[data-testid*=\"assistant\" i]"]),
      new_chat_selectors: sv(&["button[aria-label*=\"新对话\"]", "button[aria-label*=\"New chat\" i]", "a[aria-label*=\"New chat\" i]"]),
      new_chat_url: Some("https://muse.ai/".into()),
      thread_url_patterns: sv(&["/c/", "/chat/", "/thread/", "/s/"]),
      transient_status_words: sv(&[
        "正在预热", "预热中", "空闲中", "已连接", "连接中", "正在连接", "仍在发送中", "发送中",
        "努力工作中", "工作中", "努力思考中", "检索中", "正在检索", "正在回复", "回复中",
        "正在分析", "分析中", "正在查询", "查询中", "正在处理", "处理中", "正在生成", "生成中",
        "正在准备", "准备中", "搜索中", "正在搜索", "正在搜索网页", "正在联网搜索",
        "Researching channels", "Researching", "Searching", "加载中", "待命中",
      ]),
      chat_api_patterns: sv(&["/api/", "/events", "/chat", "/view"]),
      prefer_enter_submit: false,
      async_agent: true,
    },
    SiteAdapterConfig {
      id: "generic".into(),
      name: "Generic fallback adapter".into(),
      host_patterns: sv(&["*"]),
      composer_selectors: sv(&["textarea", "[contenteditable=\"true\"]", "[role=\"textbox\"]"]),
      send_button_selectors: sv(&["button[data-testid*=\"send\" i]", "button[aria-label*=\"Send\" i]", "button[aria-label*=\"发送\"]", "button[type=\"submit\"]"]),
      stop_button_selectors: sv(&["button[aria-label*=\"Stop\" i]", "button[aria-label*=\"停止\"]", "button[data-testid*=\"stop\" i]", "[aria-busy=\"true\"]"]),
      message_list_selectors: sv(&["[data-testid=\"message-list\"]", "[data-testid*=\"chat-messages\" i]"]),
      assistant_message_selectors: sv(&["[data-message-author-role=\"assistant\"]", "[data-role=\"assistant\"]"]),
      new_chat_selectors: sv(&["button[aria-label*=\"New chat\" i]", "button[aria-label*=\"新对话\"]"]),
      new_chat_url: None,
      thread_url_patterns: sv(&["/c/", "/chat/", "/app/", "/s/", "cid="]),
      transient_status_words: vec![],
      chat_api_patterns: sv(&["/api/", "/chat", "/conversation", "/completion", "/stream"]),
      prefer_enter_submit: false,
      async_agent: false,
    },
  ]
}

pub fn merge_site_adapters(overrides: &[SiteAdapterConfig]) -> Vec<SiteAdapterConfig> {
  let mut result = builtin_site_adapters();
  for ov in overrides {
    if let Some(idx) = result.iter().position(|a| a.id == ov.id) {
      result[idx] = ov.clone();
    } else if let Some(g_idx) = result.iter().position(|a| a.id == "generic") {
      result.insert(g_idx, ov.clone());
    } else {
      result.push(ov.clone());
    }
  }
  result
}

pub fn resolve_adapter_for_host(overrides: &[SiteAdapterConfig], host: &str) -> SiteAdapterConfig {
  let h = host.trim().to_lowercase();
  let adapters = merge_site_adapters(overrides);
  for a in &adapters {
    if a.id == "generic" {
      continue;
    }
    for pat in &a.host_patterns {
      let p = pat.trim().to_lowercase();
      if p == "*" {
        return a.clone();
      }
      if let Some(suf) = p.strip_prefix("*.") {
        if h == suf || h.ends_with(&format!(".{suf}")) {
          return a.clone();
        }
      } else if h == p {
        return a.clone();
      }
    }
  }
  adapters
    .into_iter()
    .find(|a| a.id == "generic")
    .unwrap_or_else(|| builtin_site_adapters().remove(1))
}

pub fn create_default_store() -> MuseStoreFile {
  let ts = now_ms();
  MuseStoreFile {
    version: 3,
    accounts: vec![],
    last_active_account_id: None,
    group_chats: vec![],
    external_agents: vec![],
    skills: default_skills(ts),
    plugins: default_builtin_plugins(ts),
    quick_prompts: default_quick_prompts(),
    site_adapter_overrides: vec![],
    settings: AppSettings::default(),
    auto_approve_log: vec![],
    discord_bridge: DiscordBridgeConfig::default(),
    telegram_bridge: TelegramBridgeConfig::default(),
  }
}

pub fn load_store(path: &Path) -> MuseStoreFile {
  let Ok(raw) = fs::read_to_string(path) else {
    return create_default_store();
  };
  let Ok(mut parsed) = serde_json::from_str::<MuseStoreFile>(&raw) else {
    return create_default_store();
  };
  parsed.plugins = ensure_builtin_plugins(parsed.plugins);
  if parsed.skills.is_empty() {
    parsed.skills = default_skills(now_ms());
  }
  if parsed.quick_prompts.is_empty() {
    parsed.quick_prompts = default_quick_prompts();
  }
  // v1.7.6: auto-approve is per-account opt-in only; the retired global
  // switch enables nothing. Plugin config still applies to marked
  // accounts.
  parsed.settings.auto_approve = false;
  // Normalise per-account modes (legacy ON -> Filtered) and keep the
  // boolean mirror in sync.
  for acc in &mut parsed.accounts {
    let mode = acc.auto_approve_mode_effective().to_string();
    acc.set_auto_approve_mode(&mode);
  }
  if let Some(pl) = parsed.plugins.iter_mut().find(|p| p.id == "builtin-auto-approve") {
    pl.enabled = false;
  }
  parsed
}

pub fn save_store_atomic(store: &MuseStoreFile, path: &Path) {
  if let Some(dir) = path.parent() {
    let _ = fs::create_dir_all(dir);
  }
  let Ok(json) = serde_json::to_string_pretty(store) else {
    return;
  };
  let tmp = path.with_extension(format!("tmp.{}", uuid::Uuid::new_v4()));
  if fs::write(&tmp, json).is_ok() {
    if fs::rename(&tmp, path).is_err() {
      let _ = fs::copy(&tmp, path);
      let _ = fs::remove_file(&tmp);
    }
  }
}
