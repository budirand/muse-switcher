use crate::crypto_backup::{
  decrypt_backup_envelope, encrypt_backup_payload, extract_email_hint_from_cookies,
  fetch_exit_ip, format_cookies_export, is_muse_allowed_cookie_domain, masked_proxy_label,
  normalize_account_proxy, parse_cookie_input, parse_legacy_chrome_export, proxy_has_credentials,
  pull_encrypted_webdav, push_encrypted_webdav, summarize_cookie_expiry, test_proxy_connection,
  test_webdav_connection,
};
use crate::group_engine::{
  build_group_member_prompt, build_review_stage_instruction, evaluate_account_quota,
  execute_local_cli_turn, execute_openai_api_turn, execute_plugin_webhook,
  extract_image_refs, parse_at_mentions, split_mention_tasks,
  split_mention_tasks_by_markup, strip_image_markdown, strip_ui_chrome,
  parse_skill_markdown, scan_local_skills_directory, serialize_skill_markdown,
  slugify_skill_name, summarize_latest_round, validate_custom_plugin_manifest, AccountQuotaEval,
  EligibleMember,
};
use crate::models::{
  ensure_builtin_plugins, generate_random_hex, generate_relay_e2ee_key, load_store,
  merge_site_adapters, now_ms, resolve_adapter_for_host, save_store_atomic, AccountBotState,
  AccountPageError, AccountProxyState, AutoApproveLogEntry, BackupPayload, CookieSpec, DownloadItemRecord, ExternalAgentRecord,
  GroupChatMessage, GroupChatRecord, GroupMemberRole, GroupSharedSkill, ManagerSnapshot, MemberKey,
  DiscordBridgeState, DiscordChannelMapping, MuseAccountRecord, MuseStoreFile, PluginSlashCommand, QuickPromptRecord, QuotaDetail, RelayState, TelegramBridgeState,
  SiteAdapterConfig, SiteAdaptersSnapshot, SkillRecord, SyncImportSummary, UpdateState,
  WebDavConfig,
};
use crate::discord::{self, GatewayKind};
use crate::telegram;
use crate::muse_scripts;
use crate::updater::{download_and_launch_windows_installer, fetch_latest_github_release};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager};
use tokio::sync::Mutex;
use url::Url;

const SIDEBAR_WIDTH: f64 = 284.0;
const TOP_BAR_HEIGHT: f64 = 44.0;
const ACCOUNT_SUBBAR_HEIGHT: f64 = 78.0;
const SPLIT_HEADER_HEIGHT: f64 = 32.0;
const SPLIT_DIVIDER_WIDTH: f64 = 6.0;
const MAX_WARM_VIEWS: usize = 8;
const AUTO_ROUTE_COOLDOWN_MS: i64 = 45_000;

struct WarmEntry {
  account_id: String,
  webview_label: String,
  ready: bool,
  is_foreground: bool,
  last_used_ms: i64,
  /// Proxy this webview was actually built with. ensure_account_view
  /// rebuilds on mismatch so an open view never silently keeps the
  /// old route after a proxy Save/import.
  applied_proxy_url: Option<String>,
}

struct InnerState {
  user_data_dir: PathBuf,
  store_path: PathBuf,
  skills_dir: PathBuf,
  store: MuseStoreFile,
  active_section: String,
  active_account_id: Option<String>,
  active_group_id: Option<String>,
  modal_open: bool,
  sidebar_collapsed: bool,
  mini_mode: bool,
  pre_mini_size: Option<(f64, f64)>,
  split_secondary_account_id: Option<String>,
  split_ratio: f64,
  active_zoom: HashMap<String, f64>,
  notice: Option<String>,
  update_state: UpdateState,
  warm_pool: HashMap<String, WarmEntry>,
  account_errors: HashMap<String, String>,
  account_bot_states: HashMap<String, String>,
  proxy_states: HashMap<String, AccountProxyState>,
  syncing_account_ids: HashSet<String>,
  typed_email_hints: HashMap<String, String>,
  busy_members: HashSet<String>,
  in_flight_group_counts: HashMap<String, usize>,
  active_member_turns: HashSet<String>,
  cooldown_until_ms: HashMap<String, i64>,
  last_assigned_ms: HashMap<String, i64>,
  sticky_channel_account: HashMap<String, MemberKey>,
  group_context_synced: HashMap<String, String>,
  discord_state: DiscordBridgeState,
  discord_stop_members: HashSet<String>,
  telegram_state: TelegramBridgeState,
  /// Pending Discord sensitive approvals: approval_id -> record.
  pending_approvals: HashMap<String, PendingApproval>,
  downloads: Vec<DownloadItemRecord>,
  pending_dl_by_url: HashMap<String, VecDeque<(String, PathBuf)>>,
  relay_state: RelayState,
}

pub struct PendingApproval {
  pub account_id: String,
  pub card_id: String,
  pub category: String,
  pub summary: String,
  pub channel_id: String,
  pub message_id: String,
  pub telegram_chat_id: String,
  pub telegram_message_id: i64,
  /// Member key_id whose own Telegram bot posted the approval
  /// buttons (None = main bot); edits must use the same bot.
  pub telegram_bot_key: Option<String>,
  pub created_ms: i64,
}

pub struct AppManager {
  inner: Mutex<InnerState>,
  discord: Mutex<discord::DiscordRuntime>,
  telegram: Mutex<telegram::TelegramRuntime>,
}

impl AppManager {
  pub fn new(app_version: &str) -> Self {
    let base = dirs::data_dir()
      .unwrap_or_else(|| PathBuf::from("."))
      .join("MuseSwitcher");
    let skills_dir = base.join("skills");
    let _ = fs::create_dir_all(&skills_dir);
    let store_path = base.join("muse-switcher-store.json");
    let store = load_store(&store_path);
    let active_account_id = store
      .last_active_account_id
      .clone()
      .filter(|id| store.accounts.iter().any(|a| &a.id == id))
      .or_else(|| store.accounts.first().map(|a| a.id.clone()));
    let active_group_id = store.group_chats.first().map(|g| g.id.clone());

    Self {
      discord: Mutex::new(discord::DiscordRuntime::default()),
      telegram: Mutex::new(telegram::TelegramRuntime::default()),
      inner: Mutex::new(InnerState {
        user_data_dir: base,
        store_path,
        skills_dir,
        store,
        active_section: "accounts".into(),
        active_account_id,
        active_group_id,
        modal_open: false,
        sidebar_collapsed: false,
        mini_mode: false,
        pre_mini_size: None,
        split_secondary_account_id: None,
        split_ratio: 0.5,
        active_zoom: HashMap::new(),
        notice: None,
        update_state: UpdateState::initial(app_version),
        warm_pool: HashMap::new(),
        account_errors: HashMap::new(),
        account_bot_states: HashMap::new(),
        proxy_states: HashMap::new(),
        syncing_account_ids: HashSet::new(),
        typed_email_hints: HashMap::new(),
        busy_members: HashSet::new(),
        in_flight_group_counts: HashMap::new(),
        active_member_turns: HashSet::new(),
        cooldown_until_ms: HashMap::new(),
        last_assigned_ms: HashMap::new(),
        sticky_channel_account: HashMap::new(),
        group_context_synced: HashMap::new(),
        discord_state: DiscordBridgeState::default(),
        discord_stop_members: HashSet::new(),
        telegram_state: TelegramBridgeState::default(),
        pending_approvals: HashMap::new(),
        downloads: Vec::new(),
        pending_dl_by_url: HashMap::new(),
        relay_state: RelayState::idle(17420),
      }),
    }
  }

  pub async fn minimize_to_tray_enabled(&self) -> bool {
    self.inner.lock().await.store.settings.minimize_to_tray
  }

  fn make_snapshot_locked(st: &InnerState) -> ManagerSnapshot {
    let adapters = merge_site_adapters(&st.store.site_adapter_overrides);
    let ov_json = if st.store.site_adapter_overrides.is_empty() {
      String::new()
    } else {
      serde_json::to_string_pretty(&st.store.site_adapter_overrides).unwrap_or_default()
    };
    ManagerSnapshot {
      platform: if cfg!(windows) { "win32" } else { "darwin" }.into(),
      app_version: st.update_state.current_version.clone(),
      active_section: st.active_section.clone(),
      accounts: st.store.accounts.clone(),
      active_account_id: st.active_account_id.clone(),
      warm_account_ids: st
        .warm_pool
        .iter()
        .filter(|(k, e)| e.ready || Some((*k).clone()) == st.active_account_id)
        .map(|(k, _)| k.clone())
        .collect(),
      account_errors: st
        .account_errors
        .iter()
        .map(|(k, v)| AccountPageError {
          account_id: k.clone(),
          message: v.clone(),
        })
        .collect(),
      account_bot_states: st
        .account_bot_states
        .iter()
        .map(|(k, v)| AccountBotState {
          account_id: k.clone(),
          status: v.clone(),
        })
        .collect(),
      proxy_states: Self::current_proxy_states_locked(st),
      syncing_account_ids: st.syncing_account_ids.iter().cloned().collect(),
      group_chats: st.store.group_chats.clone(),
      active_group_id: st.active_group_id.clone(),
      external_agents: st.store.external_agents.clone(),
      skills: st.store.skills.clone(),
      plugins: st.store.plugins.clone(),
      quick_prompts: st.store.quick_prompts.clone(),
      site_adapters: SiteAdaptersSnapshot {
        adapters,
        has_overrides: !st.store.site_adapter_overrides.is_empty(),
        override_json: ov_json,
      },
      settings: st.store.settings.clone(),
      global_shortcut_active: false,
      global_shortcut_error: None,
      notice: st.notice.clone(),
      user_data_dir: st.user_data_dir.to_string_lossy().to_string(),
      skills_dir: st.skills_dir.to_string_lossy().to_string(),
      update_state: st.update_state.clone(),
      downloads: st.downloads.clone(),
      relay_state: st.relay_state.clone(),
      auto_approve_log: st.store.auto_approve_log.clone(),
      discord_config: st.store.discord_bridge.view(),
      discord_state: st.discord_state.clone(),
      telegram_config: st.store.telegram_bridge.view(),
      telegram_state: st.telegram_state.clone(),
    }
  }

  /// Badge state per proxied account (macOS parity): a stored state
  /// is trusted only while its label matches the saved proxy.
  fn current_proxy_states_locked(st: &InnerState) -> Vec<AccountProxyState> {
    st.store
      .accounts
      .iter()
      .filter_map(|acc| {
        let proxy_url = acc.proxy_url.as_deref().filter(|s| !s.trim().is_empty())?;
        let label = masked_proxy_label(Some(proxy_url));
        if let Some(stored) = st.proxy_states.get(&acc.id) {
          if stored.label == label {
            return Some(stored.clone());
          }
        }
        Some(AccountProxyState {
          account_id: acc.id.clone(),
          state: if st.warm_pool.contains_key(&acc.id) { "on" } else { "saved" }.into(),
          label,
          exit_ip: None,
          message: None,
        })
      })
      .collect()
  }

  fn set_proxy_state_locked(
    st: &mut InnerState,
    account_id: &str,
    state: &str,
    exit_ip: Option<String>,
    message: Option<String>,
  ) {
    let Some(acc) = st.store.accounts.iter().find(|a| a.id == account_id) else {
      return;
    };
    let Some(proxy_url) = acc.proxy_url.clone().filter(|s| !s.trim().is_empty()) else {
      st.proxy_states.remove(account_id);
      return;
    };
    st.proxy_states.insert(
      account_id.into(),
      AccountProxyState {
        account_id: account_id.into(),
        state: state.into(),
        label: masked_proxy_label(Some(&proxy_url)),
        exit_ip,
        message,
      },
    );
  }

  fn emit_snapshot_value(app: &AppHandle, snap: &ManagerSnapshot) {
    if let Some(mgr_wv) = app.get_webview("manager") {
      if let Ok(json) = serde_json::to_string(snap) {
        let js = format!("window.__museOnSnapshot && window.__museOnSnapshot({json});");
        let _ = mgr_wv.eval(&js);
      }
    }
  }

  async fn emit_snapshot(&self, app: &AppHandle) -> ManagerSnapshot {
    let snap = {
      let st = self.inner.lock().await;
      Self::make_snapshot_locked(&st)
    };
    Self::emit_snapshot_value(app, &snap);
    snap
  }

  async fn persist_and_emit(&self, app: &AppHandle) -> ManagerSnapshot {
    let snap = {
      let st = self.inner.lock().await;
      save_store_atomic(&st.store, &st.store_path);
      Self::make_snapshot_locked(&st)
    };
    Self::emit_snapshot_value(app, &snap);
    snap
  }

  fn stage_bounds_for_window(app: &AppHandle, sidebar_collapsed: bool, mini_mode: bool) -> (f64, f64, f64, f64) {
    let (win_w, win_h) = app
      .get_window("main")
      .and_then(|w| {
        let sz = w.inner_size().ok()?;
        let sf = w.scale_factor().ok().unwrap_or(1.0).max(0.5);
        Some(((sz.width as f64) / sf, (sz.height as f64) / sf))
      })
      .unwrap_or((1360.0, 880.0));
    let left_w = if sidebar_collapsed || mini_mode { 0.0 } else { SIDEBAR_WIDTH };
    let top_inset = if mini_mode { TOP_BAR_HEIGHT } else { TOP_BAR_HEIGHT + ACCOUNT_SUBBAR_HEIGHT };
    let w = (win_w - left_w).max(200.0);
    let h = (win_h - top_inset).max(200.0);
    (left_w, top_inset, w, h)
  }

  fn apply_layout_locked(app: &AppHandle, st: &mut InnerState) {
    let (win_w, win_h) = app
      .get_window("main")
      .and_then(|w| {
        let sz = w.inner_size().ok()?;
        let sf = w.scale_factor().ok().unwrap_or(1.0).max(0.5);
        Some(((sz.width as f64) / sf, (sz.height as f64) / sf))
      })
      .unwrap_or((1360.0, 880.0));

    if let Some(mgr_wv) = app.get_webview("manager") {
      let _ = mgr_wv.set_bounds(tauri::Rect {
        position: LogicalPosition::new(0.0, 0.0).into(),
        size: LogicalSize::new(win_w, win_h).into(),
      });
    }

    let show_stage =
      st.active_section == "accounts" && !st.modal_open && st.active_account_id.is_some();
    let (left_w, top_inset, stage_w, stage_h) =
      Self::stage_bounds_for_window(app, st.sidebar_collapsed, st.mini_mode);
    let split_active = show_stage
      && !st.mini_mode
      && st.split_secondary_account_id.as_deref().is_some_and(|sid| {
        st.active_account_id.as_deref() != Some(sid)
          && st.store.accounts.iter().any(|a| a.id == sid)
      });

    let (pane_top, pane_h, left_pane_w, right_pane_x, right_pane_w) = if split_active {
      let pt = top_inset + SPLIT_HEADER_HEIGHT;
      let ph = (stage_h - SPLIT_HEADER_HEIGHT).max(160.0);
      let usable_w = (stage_w - SPLIT_DIVIDER_WIDTH).max(240.0);
      let lw = (usable_w * st.split_ratio.clamp(0.28, 0.72)).round();
      let rw = (usable_w - lw).max(120.0);
      (pt, ph, lw, left_w + lw + SPLIT_DIVIDER_WIDTH, rw)
    } else {
      (top_inset, stage_h, stage_w, left_w, stage_w)
    };

    for (acc_id, entry) in st.warm_pool.iter_mut() {
      let is_primary = show_stage && st.active_account_id.as_deref() == Some(acc_id.as_str());
      let is_secondary =
        split_active && st.split_secondary_account_id.as_deref() == Some(acc_id.as_str());
      let should_show = is_primary || is_secondary;
      let Some(wv) = app.get_webview(&entry.webview_label) else {
        continue;
      };
      let was_fg = entry.is_foreground;
      if was_fg != should_show {
        // The watcher may open the Approvals panel only in a view the
        // user is not looking at; keep that flag exact on transitions.
        let _ = wv.eval(if should_show {
          "window.__museAutoApproveBackground = false;"
        } else {
          "window.__museAutoApproveBackground = true;"
        });
      }
      if should_show {
        let became_fg = !entry.is_foreground;
        let (bx, bw) = if is_secondary {
          (right_pane_x, right_pane_w)
        } else {
          (left_w, left_pane_w)
        };
        let _ = wv.set_bounds(tauri::Rect {
          position: LogicalPosition::new(bx, pane_top).into(),
          size: LogicalSize::new(bw, pane_h).into(),
        });
        let _ = wv.show();
        entry.is_foreground = true;
        let _ = wv.eval("window.__museSetBgSuspended && window.__museSetBgSuspended(false);");
        if became_fg && entry.ready {
          let _ = wv.eval(muse_scripts::FOREGROUND_RESUME_REFLOW_JS);
        }
      } else {
        entry.is_foreground = false;
        let _ = wv.hide();
        let is_group_working = st.busy_members.contains(&format!("muse:{acc_id}"));
        // Auto-approve accounts are never hibernated: their page must
        // keep receiving approval cards while hidden (the native 5s
        // scan drives the watcher even if page timers are throttled).
        let is_auto_approve = st
          .store
          .accounts
          .iter()
          .find(|a| &a.id == acc_id)
          .map(|a| a.auto_approve_on())
          .unwrap_or(false);
        if is_auto_approve {
          let _ = wv.eval("window.__museSetBgSuspended && window.__museSetBgSuspended(false);");
        } else if !is_group_working && st.store.settings.pause_background_connections {
          let _ = wv.eval("window.__museSetBgSuspended && window.__museSetBgSuspended(true);");
        }
      }
    }
  }

  pub async fn recompute_bounds(&self, app: &AppHandle) {
    let mut st = self.inner.lock().await;
    Self::apply_layout_locked(app, &mut st);
  }

  async fn eval_json(wv: &tauri::Webview, js: &str) -> Option<Value> {
    let (tx, rx) = tokio::sync::oneshot::channel::<String>();
    let cell = Arc::new(std::sync::Mutex::new(Some(tx)));
    let inner = Arc::clone(&cell);
    wv.eval_with_callback(js, move |raw| {
      if let Some(sender) = inner.lock().unwrap().take() {
        let _ = sender.send(raw);
      }
    })
    .ok()?;
    let raw = tokio::time::timeout(Duration::from_millis(5000), rx)
      .await
      .ok()?
      .ok()?;
    if let Ok(inner_str) = serde_json::from_str::<String>(&raw) {
      if let Ok(v) = serde_json::from_str::<Value>(&inner_str) {
        return Some(v);
      }
    }
    serde_json::from_str::<Value>(&raw).ok()
  }

  fn unique_downloads_dest(suggested: &str) -> PathBuf {
    let dl_dir = dirs::download_dir().unwrap_or_else(|| std::env::temp_dir());
    let _ = fs::create_dir_all(&dl_dir);
    let clean: String = suggested
      .trim()
      .chars()
      .map(|c| match c {
        '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
        _ => c,
      })
      .collect();
    let safe = if clean.is_empty() {
      format!("muse-file-{}", now_ms())
    } else {
      clean
    };
    let mut candidate = dl_dir.join(&safe);
    if !candidate.exists() {
      return candidate;
    }
    let stem = candidate
      .file_stem()
      .and_then(|s| s.to_str())
      .unwrap_or("muse-file")
      .to_string();
    let ext = candidate
      .extension()
      .and_then(|s| s.to_str())
      .map(|s| s.to_string());
    for n in 1..999 {
      let name = match &ext {
        Some(e) => format!("{stem} ({n}).{e}"),
        None => format!("{stem} ({n})"),
      };
      candidate = dl_dir.join(name);
      if !candidate.exists() {
        return candidate;
      }
    }
    candidate
  }

  fn normalized_proxy_key(acc: &MuseAccountRecord) -> String {
    acc
      .proxy_url
      .as_deref()
      .unwrap_or("")
      .trim()
      .to_lowercase()
  }

  fn effective_warm_limit(st: &InnerState) -> usize {
    if st.store.settings.isolate_same_proxy_keep_alive {
      return 1;
    }
    st.store.settings.same_proxy_warm_limit.clamp(1, MAX_WARM_VIEWS as i32) as usize
  }

  fn reclaim_idle_background_views_locked(
    app: &AppHandle,
    st: &mut InnerState,
    force_all: bool,
  ) -> usize {
    if !force_all && !st.store.settings.pause_background_connections {
      return 0;
    }
    let now = now_ms();
    let threshold_ms: i64 = if force_all { 0 } else { 4 * 60 * 1000 };
    let to_evict: Vec<String> = st
      .warm_pool
      .iter()
      .filter(|(acc_id, entry)| {
        if st.active_account_id.as_deref() == Some(acc_id.as_str()) {
          return false;
        }
        if st.split_secondary_account_id.as_deref() == Some(acc_id.as_str()) {
          return false;
        }
        // Fork: auto-approve (Filtered/Full) accounts are never evicted —
        // their hidden view is the watcher; evicting it would silently
        // stop approvals until the rotation tick re-creates it.
        if st
          .store
          .accounts
          .iter()
          .find(|a| a.id.as_str() == acc_id.as_str())
          .map(|a| a.auto_approve_on())
          .unwrap_or(false)
        {
          return false;
        }
        if entry.is_foreground {
          return false;
        }
        if st.busy_members.contains(&format!("muse:{acc_id}")) {
          return false;
        }
        if st.syncing_account_ids.contains(*acc_id) {
          return false;
        }
        if !force_all {
          if let Some(bot) = st.account_bot_states.get(*acc_id) {
            if bot == "working" || bot == "needs_auth" {
              return false;
            }
          }
        }
        force_all || (now - entry.last_used_ms >= threshold_ms)
      })
      .map(|(k, _)| k.clone())
      .collect();
    let count = to_evict.len();
    for id in to_evict {
      if let Some(rem) = st.warm_pool.remove(&id) {
        if let Some(wv) = app.get_webview(&rem.webview_label) {
          let _ = wv.close();
        }
      }
    }
    count
  }

  fn release_same_proxy_peers_locked(
    app: &AppHandle,
    st: &mut InnerState,
    target_id: &str,
    reserving: bool,
  ) {
    let Some(target) = st.store.accounts.iter().find(|a| a.id == target_id).cloned() else {
      return;
    };
    let limit = Self::effective_warm_limit(st);
    let tp = Self::normalized_proxy_key(&target);
    let extra = if reserving && !st.warm_pool.contains_key(target_id) {
      1
    } else {
      0
    };
    loop {
      let same_group: Vec<String> = st
        .warm_pool
        .keys()
        .filter(|id| {
          st.store
            .accounts
            .iter()
            .find(|a| &a.id == *id)
            .map(Self::normalized_proxy_key)
            .unwrap_or_default()
            == tp
        })
        .cloned()
        .collect();
      if same_group.len() + extra <= limit {
        break;
      }
      // Auto-approve accounts are evicted last: they must stay
      // watched. They can still be rotated out when every peer is
      // auto-approve (same-network limit), which the 45s rotation
      // then cycles.
      let victim = same_group
        .into_iter()
        .filter(|id| {
          id != target_id
            && st.active_account_id.as_deref() != Some(id.as_str())
            && !st.busy_members.contains(&format!("muse:{id}"))
        })
        .min_by_key(|id| {
          let on = st
            .store
            .accounts
            .iter()
            .find(|a| &a.id == id)
            .map(|a| a.auto_approve_on())
            .unwrap_or(false);
          (
            if on { 1 } else { 0 },
            st.warm_pool.get(id).map(|e| e.last_used_ms).unwrap_or(0),
          )
        });
      let Some(vid) = victim else { break };
      if let Some(removed) = st.warm_pool.remove(&vid) {
        if let Some(wv) = app.get_webview(&removed.webview_label) {
          let _ = wv.close();
        }
      }
    }
  }

  /// Exit IP inside the account's own container: a throwaway webview
  /// with the same profile folder + proxy as the account view loads
  /// api.ipify.org, so the IP it reports is that container's exit.
  async fn probe_exit_ip_in_container(
    self: &Arc<Self>,
    app: &AppHandle,
    acc: &MuseAccountRecord,
  ) -> Option<String> {
    let (profile_dir, sidebar_collapsed, mini_mode) = {
      let st = self.inner.lock().await;
      (
        st.user_data_dir.join("profiles").join(&acc.id),
        st.sidebar_collapsed,
        st.mini_mode,
      )
    };
    let label = format!("proxy-probe-{}", acc.id);
    if let Some(old) = app.get_webview(&label) {
      let _ = old.close();
      tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let main_win = app.get_window("main")?;
    let (left_w, top_inset, _, _) =
      Self::stage_bounds_for_window(app, sidebar_collapsed, mini_mode);
    let mut builder = tauri::webview::WebviewBuilder::new(
      label.clone(),
      tauri::WebviewUrl::External(Url::parse("https://api.ipify.org?format=json").unwrap()),
    )
    .data_directory(profile_dir)
    .focused(false);
    if let Some(px) = acc.proxy_url.as_deref().filter(|s| !s.trim().is_empty()) {
      builder = builder.proxy_url(Url::parse(px).ok()?);
    }
    let wv = main_win
      .add_child(
        builder,
        LogicalPosition::new(left_w, top_inset),
        LogicalSize::new(320.0, 240.0),
      )
      .ok()?;
    let _ = wv.hide();
    let mut ip: Option<String> = None;
    for _ in 0..25 {
      tokio::time::sleep(Duration::from_millis(400)).await;
      if let Some(v) = Self::eval_json(
        &wv,
        "JSON.stringify({t: document.body ? document.body.innerText : ''})",
      )
      .await
      {
        if let Some(text) = v.get("t").and_then(|t| t.as_str()) {
          if let Ok(obj) = serde_json::from_str::<Value>(text) {
            if let Some(found) = obj.get("ip").and_then(|i| i.as_str()).filter(|s| !s.is_empty()) {
              ip = Some(found.to_string());
              break;
            }
          }
        }
      }
    }
    let _ = wv.close();
    ip
  }

  /// Proves whether the saved proxy is in effect (macOS parity):
  /// exit IP inside the account container vs the proxy's exit IP
  /// measured natively. Updates badge state; mismatch/error shown.
  async fn verify_proxy_exit(
    self: &Arc<Self>,
    app: &AppHandle,
    account_id: &str,
    announce: bool,
  ) -> Value {
    let acc = {
      let st = self.inner.lock().await;
      st.store.accounts.iter().find(|a| a.id == account_id).cloned()
    };
    let Some(acc) = acc else {
      return json!({"ok": false, "state": "error", "label": "", "exitIp": null,
                    "expectedIp": null, "message": "Account not found"});
    };
    let label = masked_proxy_label(acc.proxy_url.as_deref());
    let Some(proxy_url) = acc.proxy_url.clone().filter(|s| !s.trim().is_empty()) else {
      let ip = self.probe_exit_ip_in_container(app, &acc).await;
      let message = match &ip {
        Some(ip) => format!(
          "No proxy for \"{}\" — exit IP inside the account is {ip} (your normal connection).",
          acc.alias
        ),
        None => format!(
          "No proxy for \"{}\"; the exit-IP check itself failed to load.",
          acc.alias
        ),
      };
      if announce {
        let mut st = self.inner.lock().await;
        st.notice = Some(message.clone());
        drop(st);
        self.emit_snapshot(app).await;
      }
      return json!({"ok": ip.is_some(), "state": "off", "label": label,
                    "exitIp": ip, "expectedIp": null, "message": message});
    };
    {
      let mut st = self.inner.lock().await;
      Self::set_proxy_state_locked(
        &mut st,
        account_id,
        "applying",
        None,
        Some("Checking exit IP inside the account…".into()),
      );
    }
    self.emit_snapshot(app).await;
    let (expected, container_ip) = tokio::join!(
      fetch_exit_ip(Some(&proxy_url)),
      self.probe_exit_ip_in_container(app, &acc)
    );
    let (ok, state, message) = match (&expected, &container_ip) {
      (Some(e), Some(c)) if e == c => (
        true,
        "active",
        format!(
          "Proxy active for \"{}\" · {label} · exit IP {c}",
          acc.alias
        ),
      ),
      (Some(e), Some(c)) => (
        false,
        "mismatch",
        format!(
          "Proxy NOT in effect for \"{}\": exit IP inside the account is {c}, but the proxy exit is {e}. Re-save the proxy; if it persists, restart the app and report it.",
          acc.alias
        ),
      ),
      (None, _) => (
        false,
        "error",
        format!(
          "Proxy error · {label} — the proxy itself is unreachable from the app, so \"{}\" cannot load through it (no fallback to your real IP).{}",
          acc.alias,
          if proxy_has_credentials(&proxy_url) {
            " Note: Windows WebView2 also cannot send a proxy username/password."
          } else {
            ""
          }
        ),
      ),
      (Some(_), None) => (
        false,
        "error",
        format!(
          "Proxy error · {label} — the account container could not load through the proxy (no fallback to your real IP).{}",
          if proxy_has_credentials(&proxy_url) {
            " Windows WebView2 cannot send a proxy username/password, so an authenticated proxy fails in the account view even when Test connection says reachable."
          } else {
            " Check the proxy, then re-save."
          }
        ),
      ),
    };
    {
      let mut st = self.inner.lock().await;
      if ok {
        if st
          .account_errors
          .get(account_id)
          .map(|e| e.starts_with("Proxy"))
          .unwrap_or(false)
        {
          st.account_errors.remove(account_id);
        }
      } else {
        st.account_errors.insert(account_id.into(), message.clone());
      }
      Self::set_proxy_state_locked(
        &mut st,
        account_id,
        state,
        container_ip.clone(),
        if ok { None } else { Some(message.clone()) },
      );
      if announce {
        st.notice = Some(message.clone());
      }
    }
    self.emit_snapshot(app).await;
    json!({"ok": ok, "state": state, "label": label, "exitIp": container_ip,
           "expectedIp": expected, "message": message})
  }

  async fn ensure_account_view(
    self: &Arc<Self>,
    app: &AppHandle,
    account_id: &str,
    foreground: bool,
  ) -> Result<String, String> {
    let (stale_label, acc, profile_dir, sidebar_collapsed, mini_mode) = {
      let mut st = self.inner.lock().await;
      let acc = st
        .store
        .accounts
        .iter()
        .find(|a| a.id == account_id)
        .cloned()
        .ok_or_else(|| "Account not found".to_string())?;
      let mut stale_label: Option<String> = None;
      let proxy_mismatch = st
        .warm_pool
        .get(account_id)
        .map(|e| e.applied_proxy_url != acc.proxy_url);
      if proxy_mismatch == Some(false) {
        let lbl = {
          let entry = st.warm_pool.get_mut(account_id).unwrap();
          entry.last_used_ms = now_ms();
          entry.webview_label.clone()
        };
        if foreground {
          Self::apply_layout_locked(app, &mut st);
        }
        return Ok(lbl);
      }
      if proxy_mismatch == Some(true) {
        // Saved proxy changed under an open view (Save/import): the
        // WebView2 environment's proxy is fixed at creation, so this
        // view is on the old route. Close and rebuild it below.
        stale_label = st.warm_pool.remove(account_id).map(|e| e.webview_label);
      }
      Self::release_same_proxy_peers_locked(app, &mut st, account_id, true);
      while st.warm_pool.len() >= MAX_WARM_VIEWS {
        let victim = st
          .warm_pool
          .iter()
          .filter(|(k, _)| {
            k.as_str() != account_id
              && st.active_account_id.as_deref() != Some(k.as_str())
              && st.split_secondary_account_id.as_deref() != Some(k.as_str())
              && !st.busy_members.contains(&format!("muse:{k}"))
          })
          .min_by_key(|(k, e)| {
            let on = st
              .store
              .accounts
              .iter()
              .find(|a| a.id.as_str() == k.as_str())
              .map(|a| a.auto_approve_on())
              .unwrap_or(false);
            (if on { 1 } else { 0 }, e.last_used_ms)
          })
          .map(|(k, _)| k.clone());
        let Some(vid) = victim else { break };
        if let Some(rem) = st.warm_pool.remove(&vid) {
          if let Some(wv) = app.get_webview(&rem.webview_label) {
            let _ = wv.close();
          }
        }
      }
      let prof = st.user_data_dir.join("profiles").join(&acc.id);
      let _ = fs::create_dir_all(&prof);
      (stale_label, acc, prof, st.sidebar_collapsed, st.mini_mode)
    };
    if let Some(stale) = &stale_label {
      if let Some(wv) = app.get_webview(stale) {
        let _ = wv.close();
      }
      // Let the old WebView2 environment (same profile folder, old
      // --proxy-server) fully release before creating the new view
      // with the same label/profile, or it may reuse the old route.
      tokio::time::sleep(Duration::from_millis(400)).await;
    }

    let label = format!("acc-{}", acc.id);
    let main_win = app
      .get_window("main")
      .ok_or_else(|| "Main window not found".to_string())?;
    let (left_w, top_inset, stage_w, stage_h) =
      Self::stage_bounds_for_window(app, sidebar_collapsed, mini_mode);

    let url = Url::parse("https://muse.ai/").unwrap();
    let mut builder = tauri::webview::WebviewBuilder::new(
      label.clone(),
      tauri::WebviewUrl::External(url),
    )
    .data_directory(profile_dir)
    .focused(foreground)
    .initialization_script(muse_scripts::BACKGROUND_RAF_INIT_JS)
    .initialization_script(muse_scripts::BACKGROUND_SUSPEND_INIT_JS)
    .initialization_script(muse_scripts::NET_HOOK_INIT_JS)
    .initialization_script(muse_scripts::RUNTIME_INIT_JS);

    if let Some(tz) = acc.timezone.as_deref().filter(|s| !s.trim().is_empty()) {
      builder = builder.initialization_script(&muse_scripts::timezone_override_js(tz));
    }
    if let Some(px) = acc.proxy_url.as_deref().filter(|s| !s.trim().is_empty()) {
      match Url::parse(px) {
        Ok(parsed_px) => {
          builder = builder.proxy_url(parsed_px);
          if proxy_has_credentials(px) {
            // WebView2 gets the proxy as --proxy-server and cannot
            // send credentials: say so on the badge instead of
            // letting Test-connection success imply it works here.
            let mut st = self.inner.lock().await;
            let msg = format!(
              "Proxy error · {} — Windows WebView2 cannot send a proxy username/password, so this account cannot load through an authenticated proxy on Windows (Test connection uses the credentials and can still say reachable). Use an IP-whitelisted or no-auth proxy, or clear the proxy. The account is NOT falling back to your real IP.",
              masked_proxy_label(Some(px))
            );
            st.account_errors.insert(acc.id.clone(), msg.clone());
            Self::set_proxy_state_locked(&mut st, &acc.id, "error", None, Some(msg));
          }
        }
        Err(_) => {
          // Fail closed: never create the view without the proxy
          // (that would leak the real IP behind a proxy badge).
          let msg = format!(
            "Proxy error · {} — the saved proxy address is not usable, so the account was not opened direct. Fix it in Configure.",
            masked_proxy_label(Some(px))
          );
          {
            let mut st = self.inner.lock().await;
            st.account_errors.insert(acc.id.clone(), msg.clone());
            Self::set_proxy_state_locked(&mut st, &acc.id, "error", None, Some(msg.clone()));
          }
          self.emit_snapshot(app).await;
          return Err(msg);
        }
      }
    }

    let mgr_dl = Arc::clone(self);
    let app_dl = app.clone();
    builder = builder.on_download(move |_wv, event| {
      mgr_dl.handle_download_event(&app_dl, event)
    });

    let mgr_load = Arc::clone(self);
    let app_load = app.clone();
    let acc_id_load = acc.id.clone();
    builder = builder.on_page_load(move |_wv, payload| {
      if matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) {
        let mgr_c = Arc::clone(&mgr_load);
        let app_c = app_load.clone();
        let aid = acc_id_load.clone();
        tauri::async_runtime::spawn(async move {
          {
            let mut st = mgr_c.inner.lock().await;
            if let Some(e) = st.warm_pool.get_mut(&aid) {
              e.ready = true;
            }
            let auth_blocked = st
              .proxy_states
              .get(&aid)
              .map(|s| s.state == "error")
              .unwrap_or(false);
            if !auth_blocked {
              if let Some(err) = st.account_errors.get(&aid).cloned() {
                if err.starts_with("Proxy error") {
                  st.account_errors.remove(&aid);
                }
              }
              let cur = st.proxy_states.get(&aid).map(|s| s.state.clone());
              if matches!(cur.as_deref(), None | Some("error") | Some("applying")) {
                Self::set_proxy_state_locked(&mut st, &aid, "on", None, None);
              }
            }
          }
          mgr_c.sync_plugins_to_account(&app_c, &aid).await;
          mgr_c.probe_account_view(&app_c, &aid).await;
        });
      }
    });

    let wv = main_win
      .add_child(
        builder,
        LogicalPosition::new(left_w, top_inset),
        LogicalSize::new(stage_w, stage_h),
      )
      .map_err(|e| format!("Failed to create account view: {e}"))?;

    if !foreground {
      let _ = wv.hide();
    }

    {
      let mut st = self.inner.lock().await;
      st.warm_pool.insert(
        acc.id.clone(),
        WarmEntry {
          account_id: acc.id.clone(),
          webview_label: label.clone(),
          ready: false,
          is_foreground: foreground,
          last_used_ms: now_ms(),
          applied_proxy_url: acc.proxy_url.clone(),
        },
      );
      Self::apply_layout_locked(app, &mut st);
    }
    self.emit_snapshot(app).await;
    Ok(label)
  }

  fn handle_download_event(
    self: &Arc<Self>,
    app: &AppHandle,
    event: tauri::webview::DownloadEvent<'_>,
  ) -> bool {
    match event {
      tauri::webview::DownloadEvent::Requested { url, destination } => {
        let suggested = destination
          .file_name()
          .and_then(|n| n.to_str())
          .map(|s| s.to_string())
          .or_else(|| {
            url
              .path_segments()
              .and_then(|s| s.last())
              .filter(|s| !s.is_empty())
              .map(|s| s.to_string())
          })
          .unwrap_or_else(|| format!("muse-file-{}", now_ms()));
        let dest = Self::unique_downloads_dest(&suggested);
        *destination = dest.clone();
        let dl_id = uuid::Uuid::new_v4().to_string();
        let url_key = url.as_str().to_string();
        let fname = dest
          .file_name()
          .and_then(|n| n.to_str())
          .unwrap_or("file")
          .to_string();
        let path_str = dest.to_string_lossy().to_string();

        let mgr = Arc::clone(self);
        let app_c = app.clone();
        tauri::async_runtime::spawn(async move {
          {
            let mut st = mgr.inner.lock().await;
            st.pending_dl_by_url
              .entry(url_key)
              .or_default()
              .push_back((dl_id.clone(), dest.clone()));
            st.downloads.insert(
              0,
              DownloadItemRecord {
                id: dl_id.clone(),
                filename: fname,
                path: path_str,
                received_bytes: 0,
                total_bytes: 0,
                status: "downloading".into(),
                error: None,
                updated_at_ms: now_ms(),
              },
            );
            if st.downloads.len() > 12 {
              st.downloads.truncate(12);
            }
          }
          mgr.emit_snapshot(&app_c).await;
          // Poll on-disk file growth every 180ms while downloading so Telegram-style pill updates live!
          loop {
            tokio::time::sleep(Duration::from_millis(180)).await;
            let mut changed = false;
            let still_active = {
              let mut st = mgr.inner.lock().await;
              if let Some(item) = st.downloads.iter_mut().find(|d| d.id == dl_id) {
                if item.status != "downloading" {
                  false
                } else {
                  if let Ok(meta) = fs::metadata(&item.path) {
                    let sz = meta.len() as i64;
                    if sz != item.received_bytes {
                      item.received_bytes = sz;
                      item.updated_at_ms = now_ms();
                      changed = true;
                    }
                  }
                  true
                }
              } else {
                false
              }
            };
            if changed {
              mgr.emit_snapshot(&app_c).await;
            }
            if !still_active {
              break;
            }
          }
        });
        true
      }
      tauri::webview::DownloadEvent::Finished { url, path, success } => {
        let url_key = url.as_str().to_string();
        let mgr = Arc::clone(self);
        let app_c = app.clone();
        tauri::async_runtime::spawn(async move {
          {
            let mut st = mgr.inner.lock().await;
            let popped = st
              .pending_dl_by_url
              .get_mut(&url_key)
              .and_then(VecDeque::pop_front);
            if let Some((dl_id, planned)) = popped {
              let final_path = path.unwrap_or(planned);
              let final_size = fs::metadata(&final_path).map(|m| m.len() as i64).unwrap_or(0);
              if let Some(item) = st.downloads.iter_mut().find(|d| d.id == dl_id) {
                item.path = final_path.to_string_lossy().to_string();
                if success {
                  item.status = "done".into();
                  item.received_bytes = final_size.max(item.received_bytes);
                  item.total_bytes = final_size.max(item.total_bytes);
                  item.error = None;
                } else if item.status != "canceled" {
                  item.status = "error".into();
                  item.error = Some("Download incomplete".into());
                }
                item.updated_at_ms = now_ms();
              }
            }
          }
          mgr.emit_snapshot(&app_c).await;
        });
        true
      }
      _ => true,
    }
  }

  async fn sync_plugins_to_account(&self, app: &AppHandle, account_id: &str) {
    let (label, js) = {
      let st = self.inner.lock().await;
      let Some(entry) = st.warm_pool.get(account_id) else {
        return;
      };
      let auto_pl = st.store.plugins.iter().find(|p| p.id == "builtin-auto-approve");
      // Per-account opt-in only (v1.7.6): the flag follows THIS account.
      let auto_mode = st
        .store
        .accounts
        .iter()
        .find(|a| a.id == account_id)
        .map(|a| a.auto_approve_mode_effective())
        .unwrap_or("off");
      let auto_enabled = auto_mode != "off";
      let is_foreground = entry.is_foreground;
      let cooldown_ms = auto_pl
        .and_then(|p| p.config.get("cooldownMs"))
        .and_then(|v| v.as_i64())
        .unwrap_or(4000);
      let extra_danger = auto_pl
        .and_then(|p| p.config.get("extraDangerKeywords"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
      let discord_approval = st.store.discord_bridge.sensitive_approval
        && st.store.plugins.iter().any(|p| p.id == "builtin-discord-bridge" && p.enabled);
      let slash_enabled = st
        .store
        .plugins
        .iter()
        .find(|p| p.id == "builtin-quick-skill-palette")
        .map(|p| p.enabled)
        .unwrap_or(true);
      let mut slash_items: Vec<PluginSlashCommand> = Vec::new();
      if slash_enabled {
        for sk in &st.store.skills {
          if sk.enabled && sk.scope != "group_chat" {
            slash_items.push(PluginSlashCommand {
              command: sk.slug.clone(),
              title: sk.name.clone(),
              description: sk.description.clone(),
              template: sk.content.clone(),
            });
          }
        }
        for pl in &st.store.plugins {
          if pl.enabled {
            if let Some(cmds) = &pl.slash_commands {
              slash_items.extend(cmds.clone());
            }
          }
        }
      }
      let css_blocks: String = st
        .store
        .plugins
        .iter()
        .filter(|p| p.enabled)
        .filter_map(|p| p.custom_css.as_deref())
        .filter(|c| !c.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n");
      let js = format!(
        "(() => {{ window.__museAutoApprove = {}; window.__museAutoApproveMode = {}; window.__museAutoApproveBackground = {}; window.__museAutoApproveCooldownMs = {}; window.__museAutoApproveExtraDanger = {}; window.__museDiscordApproval = {}; window.__museSlashEnabled = {}; window.__museSlashItems = {}; let st = document.getElementById('__muse_plugin_css__'); if (!st) {{ st = document.createElement('style'); st.id = '__muse_plugin_css__'; (document.head || document.documentElement).appendChild(st); }} st.textContent = {}; }})();",
        if auto_enabled { "true" } else { "false" },
        serde_json::to_string(auto_mode).unwrap_or_else(|_| "\"off\"".into()),
        if is_foreground { "false" } else { "true" },
        cooldown_ms,
        serde_json::to_string(extra_danger).unwrap_or_else(|_| "\"\"".into()),
        if discord_approval { "true" } else { "false" },
        if slash_enabled { "true" } else { "false" },
        serde_json::to_string(&slash_items).unwrap_or_else(|_| "[]".into()),
        serde_json::to_string(&css_blocks).unwrap_or_else(|_| "\"\"".into()),
      );
      (entry.webview_label.clone(), js)
    };
    if let Some(wv) = app.get_webview(&label) {
      let _ = wv.eval(&js);
    }
  }

  async fn sync_plugins_to_all(&self, app: &AppHandle) {
    let ids: Vec<String> = self.inner.lock().await.warm_pool.keys().cloned().collect();
    for id in ids {
      self.sync_plugins_to_account(app, &id).await;
    }
  }

  pub async fn probe_account_view(&self, app: &AppHandle, account_id: &str) {
    let label = {
      let st = self.inner.lock().await;
      match st.warm_pool.get(account_id) {
        Some(e) => e.webview_label.clone(),
        None => return,
      }
    };
    let Some(wv) = app.get_webview(&label) else {
      return;
    };
    let Some(obj) = Self::eval_json(&wv, muse_scripts::IDENTITY_PROBE_JS).await else {
      return;
    };

    let mut changed = false;
    {
      let mut st = self.inner.lock().await;
      let Some(idx) = st.store.accounts.iter().position(|a| a.id == account_id) else {
        return;
      };
      if let Some(typed) = obj.get("typed").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        st.typed_email_hints.insert(account_id.into(), typed.into());
      }
      if let Some(pe) = obj.get("pageError").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        if st.account_errors.get(account_id).map(String::as_str) != Some(pe) {
          st.account_errors.insert(account_id.into(), pe.into());
          changed = true;
        }
      } else if !st
        .account_errors
        .get(account_id)
        .map(|e| e.starts_with("Proxy"))
        .unwrap_or(false)
        && st.account_errors.remove(account_id).is_some()
      {
        changed = true;
      }

      let bot_status = obj
        .get("botStatus")
        .and_then(|v| v.as_str())
        .unwrap_or("idle");
      if st.account_bot_states.get(account_id).map(String::as_str) != Some(bot_status) {
        st.account_bot_states.insert(account_id.into(), bot_status.into());
        changed = true;
      }

      if obj.get("loggedOut").and_then(|v| v.as_bool()) == Some(true) {
        if st.store.accounts[idx].auth_state != "logged_out" {
          st.store.accounts[idx].auth_state = "logged_out".into();
          changed = true;
        }
      } else if obj.get("auth").and_then(|v| v.as_bool()) == Some(true) {
        if st.store.accounts[idx].auth_state != "authenticated" {
          st.store.accounts[idx].auth_state = "authenticated".into();
          changed = true;
        }
      }

      let email_auth = obj.get("emailAuthoritative").and_then(|v| v.as_bool()) == Some(true);
      let typed = if obj.get("auth").and_then(|v| v.as_bool()) == Some(true) {
        st.typed_email_hints.get(account_id).cloned()
      } else {
        None
      };
      let detected_email = obj
        .get("email")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(String::from)
        .or_else(|| typed.clone());
      if let Some(email) = detected_email {
        let is_authoritative = email_auth || (typed.as_deref() == Some(email.as_str()));
        let can_update = st.store.accounts[idx].email.is_none()
          || (is_authoritative && !st.store.accounts[idx].email_locked);
        if can_update && st.store.accounts[idx].email.as_deref() != Some(email.as_str()) {
          st.store.accounts[idx].email = Some(email.clone());
          if st.store.accounts[idx].auto_alias
            || st.store.accounts[idx].alias.starts_with("待登录账号")
            || st.store.accounts[idx].alias.starts_with("Muse 账号")
            || st.store.accounts[idx].alias.starts_with("Account pending login")
            || st.store.accounts[idx].alias.starts_with("Muse account")
          {
            st.store.accounts[idx].alias = email;
            st.store.accounts[idx].auto_alias = true;
          }
          changed = true;
        }
      }

      if let Some(dn) = obj.get("displayName").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        if st.store.accounts[idx].display_name.as_deref() != Some(dn) {
          st.store.accounts[idx].display_name = Some(dn.into());
          changed = true;
        }
      }
      if let Some(av) = obj.get("avatar").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        if st.store.accounts[idx].avatar_url.as_deref() != Some(av) {
          st.store.accounts[idx].avatar_url = Some(av.into());
          changed = true;
        }
      }
      if let Some(qd_val) = obj.get("quotaDetail").filter(|v| !v.is_null()) {
        if let Ok(qd) = serde_json::from_value::<QuotaDetail>(qd_val.clone()) {
          if st.store.accounts[idx].quota_detail.as_ref() != Some(&qd) {
            st.store.accounts[idx].quota_text = obj
              .get("quotaText")
              .and_then(|v| v.as_str())
              .map(String::from)
              .or_else(|| Some(qd.plan_value.clone()));
            st.store.accounts[idx].quota_percent =
              obj.get("quotaPct").and_then(|v| v.as_i64()).map(|n| n as i32);
            st.store.accounts[idx].quota_detail = Some(qd);
            st.store.accounts[idx].last_synced_at_ms = Some(now_ms());
            changed = true;
          }
        }
      }
    }
    if changed {
      self.persist_and_emit(app).await;
    }
  }

  /// Drains the page-side auto-approve click queue into the audit log.
  /// Entries carry time + button label only; the account is added here.
  pub async fn drain_auto_approve_log(&self, app: &AppHandle, account_id: &str) {
    let label = {
      let st = self.inner.lock().await;
      let marked = st
        .store
        .accounts
        .iter()
        .find(|a| a.id == account_id)
        .map(|a| a.auto_approve_on())
        .unwrap_or(false);
      if !marked {
        return;
      }
      match st.warm_pool.get(account_id) {
        Some(e) if e.ready => e.webview_label.clone(),
        _ => return,
      }
    };
    let Some(wv) = app.get_webview(&label) else {
      return;
    };
    let js = "JSON.stringify((typeof window.__museAutoApproveDrainLog === 'function') ? window.__museAutoApproveDrainLog() : [])";
    let Some(val) = Self::eval_json(&wv, js).await else {
      return;
    };
    // eval_json returns the JS string value; it holds a JSON array.
    let items: Vec<Value> = match val.as_str() {
      Some(raw) => serde_json::from_str(raw).unwrap_or_default(),
      None => val.as_array().cloned().unwrap_or_default(),
    };
    if items.is_empty() {
      return;
    }
    {
      let mut st = self.inner.lock().await;
      let alias = st
        .store
        .accounts
        .iter()
        .find(|a| a.id == account_id)
        .map(|a| a.alias.clone())
        .unwrap_or_else(|| account_id.to_string());
      for item in &items {
        let at = item.get("at").and_then(|v| v.as_i64()).unwrap_or_else(now_ms);
        let lbl: String = item
          .get("label")
          .and_then(|v| v.as_str())
          .unwrap_or("Allow")
          .chars()
          .take(32)
          .collect();
        let mode = item
          .get("mode")
          .and_then(|v| v.as_str())
          .filter(|m| *m == "filtered" || *m == "full")
          .map(String::from);
        st.store.auto_approve_log.push(AutoApproveLogEntry {
          id: uuid::Uuid::new_v4().to_string(),
          account_id: account_id.to_string(),
          alias: alias.clone(),
          at_ms: at,
          label: lbl,
          mode,
        });
      }
      let len = st.store.auto_approve_log.len();
      if len > 100 {
        st.store.auto_approve_log.drain(0..len - 100);
      }
    }
    self.persist_and_emit(app).await;
  }

  pub async fn probe_background_bot_status(&self, app: &AppHandle, account_id: &str) {
    let label = {
      let st = self.inner.lock().await;
      match st.warm_pool.get(account_id) {
        Some(e) if e.ready => e.webview_label.clone(),
        _ => return,
      }
    };
    let Some(wv) = app.get_webview(&label) else {
      return;
    };
    let Some(val) = Self::eval_json(&wv, muse_scripts::LIGHT_BOT_STATUS_PROBE_JS).await else {
      return;
    };
    let Some(status) = val.as_str() else { return };
    let changed = {
      let mut st = self.inner.lock().await;
      if st.account_bot_states.get(account_id).map(String::as_str) != Some(status) {
        st.account_bot_states.insert(account_id.into(), status.into());
        true
      } else {
        false
      }
    };
    if changed {
      self.emit_snapshot(app).await;
    }
  }

  /// Keeps every auto-approve (Filtered/Full) account watched without
  /// the user opening its chat: cold ON accounts get a hidden warm
  /// view (never foreground, never navigating the user's page).
  /// Bounds are the existing ones — at most MAX_WARM_VIEWS (8) warm
  /// views total and the user's same-network prewarm limit — so when
  /// more ON accounts exist than fit, they rotate: each 45s tick
  /// (force_rotate) brings the next cold ON account in, evicting the
  /// least-recently-used peer. Within the bounds every ON account is
  /// watched continuously.
  pub async fn ensure_auto_approve_views(
    self: &Arc<Self>,
    app: &AppHandle,
    force_rotate: bool,
  ) {
    let on_ids: Vec<String> = {
      let st = self.inner.lock().await;
      let approval_watch = st.store.discord_bridge.sensitive_approval
        && st.store.plugins.iter().any(|p| p.id == "builtin-discord-bridge" && p.enabled)
        && !st.store.discord_bridge.approver_user_id.is_empty();
      st.store
        .accounts
        .iter()
        .filter(|a| (a.auto_approve_on() || approval_watch) && a.auth_state != "logged_out")
        .map(|a| a.id.clone())
        .collect()
    };
    if on_ids.is_empty() {
      return;
    }
    for id in &on_ids {
      let (is_warm, warm_on_before): (bool, Vec<String>) = {
        let st = self.inner.lock().await;
        (
          st.warm_pool.contains_key(id),
          on_ids
            .iter()
            .filter(|oid| st.warm_pool.contains_key(*oid))
            .cloned()
            .collect(),
        )
      };
      if is_warm {
        continue;
      }
      let _ = self.ensure_account_view(app, id, false).await;
      // If fitting this account rotated another ON account out, stop:
      // the rest are over the bound and take their turn on rotation
      // ticks instead of thrashing every view in one pass.
      let evicted_on = {
        let st = self.inner.lock().await;
        warm_on_before.iter().any(|oid| !st.warm_pool.contains_key(oid))
      };
      if evicted_on {
        break;
      }
      tokio::time::sleep(Duration::from_millis(600)).await;
    }
    if force_rotate {
      let next_cold = {
        let st = self.inner.lock().await;
        on_ids
          .iter()
          .find(|oid| !st.warm_pool.contains_key(*oid))
          .cloned()
      };
      if let Some(next) = next_cold {
        let _ = self.ensure_account_view(app, &next, false).await;
      }
    }
  }

  pub async fn run_startup_tasks(self: &Arc<Self>, app: &AppHandle) {
    let (active, relay_cfg) = {
      let st = self.inner.lock().await;
      (st.active_account_id.clone(), st.store.settings.relay.clone())
    };
    if let Some(aid) = active {
      let _ = self.ensure_account_view(app, &aid, true).await;
    }
    // Auto-approve accounts are watched from launch, chat opened or not.
    self.ensure_auto_approve_views(app, false).await;
    if relay_cfg.enabled {
      crate::relay::apply_relay_config(Arc::clone(self), app.clone(), relay_cfg);
    }
    {
      let should = {
        let st = self.inner.lock().await;
        st.store.discord_bridge.auto_connect
          && st.store.plugins.iter().any(|p| p.id == "builtin-discord-bridge" && p.enabled)
      };
      if should {
        let _ = self.discord_connect(app).await;
      }
    }
    {
      let should = {
        let st = self.inner.lock().await;
        st.store.telegram_bridge.auto_connect
          && st.store.plugins.iter().any(|p| p.id == "builtin-telegram-bridge" && p.enabled)
      };
      if should {
        let _ = self.telegram_connect(app).await;
      }
    }

    // 5s live probe loop (foreground + lightweight background needs_auth check)
    let mgr_probe = Arc::clone(self);
    let app_probe = app.clone();
    tauri::async_runtime::spawn(async move {
      let mut tick: u64 = 0;
      loop {
        tokio::time::sleep(Duration::from_secs(5)).await;
        tick += 1;
        let (fg, bg_ids, scan_targets) = {
          let st = mgr_probe.inner.lock().await;
          let fg = st.active_account_id.clone();
          let bgs: Vec<String> = st
            .warm_pool
            .iter()
            .filter(|(k, e)| Some((*k).clone()) != fg && e.ready)
            .map(|(k, _)| k.clone())
            .collect();
          // (webview label, is_foreground) for ready auto-approve views
          let scans: Vec<(String, bool)> = st
            .warm_pool
            .iter()
            .filter(|(k, e)| {
              e.ready
                && st
                  .store
                  .accounts
                  .iter()
                  .find(|a| a.id.as_str() == k.as_str())
                  .map(|a| a.auto_approve_on())
                  .unwrap_or(false)
            })
            .map(|(_, e)| (e.webview_label.clone(), e.is_foreground))
            .collect();
          (fg, bgs, scans)
        };
        let mut drain_ids: Vec<String> = bg_ids.clone();
        if let Some(id) = fg {
          drain_ids.push(id.clone());
          mgr_probe.probe_account_view(&app_probe, &id).await;
        }
        for bg in bg_ids {
          mgr_probe.probe_background_bot_status(&app_probe, &bg).await;
        }
        // Drive the auto-approve scan natively every tick as well as
        // from the page interval, so a throttled hidden-view timer
        // can never leave a pending card unclicked. Background views
        // may open the Approvals panel; the visible page never does.
        for (label, is_fg) in scan_targets {
          if let Some(wv) = app_probe.get_webview(&label) {
            let _ = wv.eval(if is_fg {
              "window.__museAutoApproveBackground = false; window.__museScanAutoApprove && window.__museScanAutoApprove();"
            } else {
              "window.__museAutoApproveBackground = true; window.__museScanAutoApprove && window.__museScanAutoApprove();"
            });
          }
        }
        for id in drain_ids {
          mgr_probe.drain_auto_approve_log(&app_probe, &id).await;
        }
        mgr_probe.drain_sensitive_approvals(&app_probe).await;
        // Rotate over-bound auto-approve accounts in every ~45s.
        if tick % 9 == 0 {
          mgr_probe.ensure_auto_approve_views(&app_probe, true).await;
        }
        let freed = {
          let mut st = mgr_probe.inner.lock().await;
          Self::reclaim_idle_background_views_locked(&app_probe, &mut st, false)
        };
        if freed > 0 {
          let _ = mgr_probe.emit_snapshot(&app_probe).await;
        }
      }
    });

    // Startup 3.5s silent update check + 30-minute background polling
    let mgr_upd = Arc::clone(self);
    let app_upd = app.clone();
    tauri::async_runtime::spawn(async move {
      tokio::time::sleep(Duration::from_millis(3500)).await;
      loop {
        let enabled = mgr_upd.inner.lock().await.store.settings.auto_check_updates;
        if enabled {
          let _ = mgr_upd.perform_update_check(&app_upd, true).await;
        }
        tokio::time::sleep(Duration::from_secs(1800)).await;
      }
    });
  }

  pub async fn perform_update_check(&self, app: &AppHandle, silent: bool) -> ManagerSnapshot {
    let ver = {
      let mut st = self.inner.lock().await;
      if st.update_state.status == "downloading" || st.update_state.status == "installing" {
        return Self::make_snapshot_locked(&st);
      }
      st.update_state.status = "checking".into();
      st.update_state.message = Some("Checking GitHub for the latest version…".into());
      st.update_state.current_version.clone()
    };
    self.emit_snapshot(app).await;
    let res = fetch_latest_github_release(&ver).await;
    {
      let mut st = self.inner.lock().await;
      st.update_state = res.clone();
      if !silent {
        if res.has_update {
          st.notice = Some(format!(
            "New version v{} found — click \"Update\" at the top right to install it automatically",
            res.latest_version.as_deref().unwrap_or("")
          ));
        } else if let Some(msg) = &res.message {
          st.notice = Some(msg.clone());
        }
      }
    }
    self.emit_snapshot(app).await
  }

  pub async fn dispatch(
    self: &Arc<Self>,
    app: &AppHandle,
    method: &str,
    args: Vec<Value>,
  ) -> Result<Value, String> {
    let arg0 = args.first().cloned().unwrap_or(Value::Null);
    let arg1 = args.get(1).cloned().unwrap_or(Value::Null);
    let arg2 = args.get(2).cloned().unwrap_or(Value::Null);

    match method {
      "getSnapshot" => {
        let st = self.inner.lock().await;
        Ok(serde_json::to_value(Self::make_snapshot_locked(&st)).unwrap_or(Value::Null))
      }

      "setSection" => {
        let sec = arg0.as_str().unwrap_or("accounts").to_string();
        let active_to_open = {
          let mut st = self.inner.lock().await;
          st.active_section = sec.clone();
          if sec == "accounts" {
            st.active_account_id.clone()
          } else {
            None
          }
        };
        if let Some(aid) = active_to_open {
          let _ = self.ensure_account_view(app, &aid, true).await;
        }
        {
          let mut st = self.inner.lock().await;
          Self::apply_layout_locked(app, &mut st);
        }
        Ok(serde_json::to_value(self.emit_snapshot(app).await).unwrap())
      }

      "setModalOpen" => {
        let open = arg0.as_bool().unwrap_or(false);
        {
          let mut st = self.inner.lock().await;
          st.modal_open = open;
          Self::apply_layout_locked(app, &mut st);
        }
        Ok(Value::Bool(true))
      }

      "setSidebarCollapsed" => {
        let collapsed = arg0.as_bool().unwrap_or(false);
        {
          let mut st = self.inner.lock().await;
          st.sidebar_collapsed = collapsed;
          Self::apply_layout_locked(app, &mut st);
        }
        Ok(Value::Bool(true))
      }

      "startWindowDrag" => {
        if let Some(win) = app.get_window("main") {
          let _ = win.start_dragging();
        }
        Ok(Value::Bool(true))
      }

      "toggleWindowZoom" => {
        if let Some(win) = app.get_window("main") {
          if win.is_maximized().unwrap_or(false) {
            let _ = win.unmaximize();
          } else {
            let _ = win.maximize();
          }
        }
        Ok(Value::Bool(true))
      }

      "setMiniMode" => {
        let next = arg0.as_bool().unwrap_or(false);
        let mut st = self.inner.lock().await;
        if next != st.mini_mode {
          st.mini_mode = next;
          if let Some(win) = app.get_window("main") {
            if next {
              if let (Ok(sz), Ok(sf)) = (win.inner_size(), win.scale_factor()) {
                let sf = sf.max(0.5);
                st.pre_mini_size = Some(((sz.width as f64) / sf, (sz.height as f64) / sf));
              }
              let _ = win.unmaximize();
              let _ = win.set_min_size(Some(tauri::Size::Logical(LogicalSize::new(360.0, 500.0))));
              let _ = win.set_size(tauri::Size::Logical(LogicalSize::new(420.0, 680.0)));
              let _ = win.set_always_on_top(true);
            } else {
              let _ = win.set_always_on_top(false);
              let _ = win.set_min_size(Some(tauri::Size::Logical(LogicalSize::new(980.0, 640.0))));
              let (rw, rh) = st.pre_mini_size.unwrap_or((1360.0, 880.0));
              let _ = win.set_size(tauri::Size::Logical(LogicalSize::new(rw, rh)));
            }
          }
          Self::apply_layout_locked(app, &mut st);
        }
        Ok(json!({ "mini": st.mini_mode }))
      }

      "setSplitView" => {
        let raw_id = arg0.as_str().unwrap_or("").trim().to_string();
        let raw_ratio = arg1.as_f64().unwrap_or(-1.0);
        let ensure_id: Option<String> = {
          let mut st = self.inner.lock().await;
          if raw_ratio > 0.0 {
            st.split_ratio = raw_ratio.clamp(0.28, 0.72);
          }
          if raw_id.is_empty() {
            st.split_secondary_account_id = None;
            None
          } else if st.store.accounts.iter().any(|a| a.id == raw_id)
            && st.active_account_id.as_deref() != Some(raw_id.as_str())
          {
            st.split_secondary_account_id = Some(raw_id.clone());
            Some(raw_id)
          } else {
            None
          }
        };
        if let Some(sec_id) = ensure_id {
          let _ = self.ensure_account_view(app, &sec_id, true).await;
        }
        let mut st = self.inner.lock().await;
        Self::apply_layout_locked(app, &mut st);
        Ok(json!({
          "secondaryAccountId": st.split_secondary_account_id,
          "ratio": st.split_ratio
        }))
      }

      "setActiveMuseZoom" => {
        let delta = arg0.as_f64().unwrap_or(0.0);
        let (acc_id, next_zoom) = {
          let mut st = self.inner.lock().await;
          let Some(id) = st.active_account_id.clone() else {
            return Ok(json!({ "zoomPercent": 100 }));
          };
          let cur = st.active_zoom.get(&id).copied().unwrap_or(1.0);
          let next = if delta == 0.0 { 1.0 } else { (cur + delta).clamp(0.6, 1.8) };
          st.active_zoom.insert(id.clone(), next);
          (id, next)
        };
        if let Some(wv) = self.active_muse_webview(app).await {
          let _ = wv.eval(&format!("document.documentElement.style.zoom = '{next_zoom:.2}';"));
        }
        let _ = acc_id;
        Ok(json!({ "zoomPercent": (next_zoom * 100.0).round() as i64 }))
      }

      "freeBackgroundMemory" => {
        let (freed, warm_count) = {
          let mut st = self.inner.lock().await;
          let f = Self::reclaim_idle_background_views_locked(app, &mut st, true);
          (f, st.warm_pool.len())
        };
        if freed > 0 {
          let _ = self.emit_snapshot(app).await;
        }
        Ok(json!({ "freed": freed, "warmCount": warm_count }))
      }

      "scanScheduledTasks" => {
        let targets: Vec<(String, String, String)> = {
          let st = self.inner.lock().await;
          st.store
            .accounts
            .iter()
            .filter_map(|acc| {
              let entry = st.warm_pool.get(&acc.id)?;
              if !entry.ready {
                return None;
              }
              Some((acc.id.clone(), acc.alias.clone(), entry.webview_label.clone()))
            })
            .collect()
        };
        let mut results: Vec<Value> = Vec::new();
        for (acc_id, alias, label) in targets {
          let Some(wv) = app.get_webview(&label) else { continue };
          let val = Self::eval_json(&wv, muse_scripts::SCAN_SCHEDULED_TASKS_JS)
            .await
            .unwrap_or(Value::Null);
          let Some(arr) = val.get("tasks").and_then(|v| v.as_array()) else { continue };
          for (idx, item) in arr.iter().enumerate() {
            results.push(json!({
              "id": format!("{acc_id}_{idx}"),
              "accountId": acc_id,
              "accountAlias": alias,
              "title": item.get("title").and_then(|v| v.as_str()).unwrap_or(""),
              "schedule": item.get("schedule").and_then(|v| v.as_str()).unwrap_or(""),
              "status": item.get("status").and_then(|v| v.as_str()).unwrap_or(""),
            }));
          }
        }
        Ok(Value::Array(results))
      }

      "createAccount" => {
        let raw_alias = arg0.get("alias").and_then(|v| v.as_str()).unwrap_or("").trim();
        let note = arg0.get("note").and_then(|v| v.as_str()).unwrap_or("").chars().take(120).collect::<String>();
        let proxy_url = normalize_account_proxy(arg0.get("proxyUrl").and_then(|v| v.as_str()))?;
        let timezone = arg0
          .get("timezone")
          .and_then(|v| v.as_str())
          .map(str::trim)
          .filter(|s| !s.is_empty())
          .map(String::from);
        let tags: Vec<String> = arg0
          .get("tags")
          .and_then(|v| v.as_array())
          .map(|arr| arr.iter().filter_map(|x| x.as_str().map(|s| s.trim().to_string())).filter(|s| !s.is_empty()).collect())
          .unwrap_or_default();
        let pinned = arg0.get("pinned").and_then(|v| v.as_bool()).unwrap_or(false);
        let auto_approve = arg0.get("autoApprove").and_then(|v| v.as_bool()).unwrap_or(false);
        let auto_approve_mode = match arg0.get("autoApproveMode").and_then(|v| v.as_str()) {
          Some("filtered") => "filtered".to_string(),
          Some("full") => "full".to_string(),
          Some(_) => "off".to_string(),
          None => {
            if auto_approve {
              "filtered".into()
            } else {
              "off".into()
            }
          }
        };
        let ck_raw = arg0.get("cookieText").and_then(|v| v.as_str()).unwrap_or("").trim();
        let cookies = if ck_raw.is_empty() { vec![] } else { parse_cookie_input(ck_raw)? };
        let email_hint = if cookies.is_empty() { None } else { extract_email_hint_from_cookies(&cookies) };
        let (exp_ms, sess_only) = summarize_cookie_expiry(&cookies);

        let id = uuid::Uuid::new_v4().to_string();
        let new_id = {
          let mut st = self.inner.lock().await;
          let count = st.store.accounts.len() + 1;
          let alias = if !raw_alias.is_empty() {
            raw_alias.chars().take(48).collect()
          } else if let Some(em) = &email_hint {
            em.clone()
          } else if cookies.is_empty() {
            format!("Account pending login {count}")
          } else {
            format!("Muse account {count}")
          };
          st.store.accounts.push(MuseAccountRecord {
            id: id.clone(),
            alias,
            email: email_hint,
            display_name: None,
            note,
            created_at_ms: now_ms(),
            auto_alias: raw_alias.is_empty(),
            proxy_url,
            timezone,
            avatar_url: None,
            quota_text: None,
            quota_percent: None,
            quota_detail: None,
            auth_state: if cookies.is_empty() { "unknown".into() } else { "authenticated".into() },
            cookie_expires_at_ms: exp_ms,
            cookie_session_only: sess_only,
            last_synced_at_ms: None,
            pinned,
            tags,
            email_locked: false,
            auto_approve: auto_approve_mode != "off",
            auto_approve_mode,
          });
          st.active_account_id = Some(id.clone());
          st.store.last_active_account_id = Some(id.clone());
          st.active_section = "accounts".into();
          st.notice = Some("Created an isolated Muse account container".into());
          id
        };
        let _ = self.ensure_account_view(app, &new_id, true).await;
        if !cookies.is_empty() {
          self.inject_cookies_via_js(app, &new_id, &cookies).await;
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "selectAccount" => {
        let id = arg0.as_str().ok_or("Missing account ID")?.to_string();
        {
          let mut st = self.inner.lock().await;
          if !st.store.accounts.iter().any(|a| a.id == id) {
            return Err("Account not found".into());
          }
          let prev_active = st.active_account_id.clone();
          if st.split_secondary_account_id.as_deref() == Some(id.as_str()) {
            st.split_secondary_account_id = prev_active.filter(|p| p != &id);
          }
          st.active_account_id = Some(id.clone());
          st.store.last_active_account_id = Some(id.clone());
          st.active_section = "accounts".into();
        }
        let _ = self.ensure_account_view(app, &id, true).await;
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "updateAccount" => {
        let id = arg0.get("accountId").and_then(|v| v.as_str()).ok_or("Missing accountId")?.to_string();
        let mut needs_recreate = false;
        let mut proxy_changed = false;
        let mut imported_cookies: Vec<CookieSpec> = vec![];
        {
          let mut st = self.inner.lock().await;
          let idx = st.store.accounts.iter().position(|a| a.id == id).ok_or("Account not found")?;
          if let Some(a) = arg0.get("alias").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()) {
            let next: String = a.chars().take(48).collect();
            if next != st.store.accounts[idx].alias && !next.starts_with("待登录账号") && !next.starts_with("Account pending login") {
              st.store.accounts[idx].alias = next;
              st.store.accounts[idx].auto_alias = false;
            }
          }
          if let Some(n) = arg0.get("note").and_then(|v| v.as_str()) {
            st.store.accounts[idx].note = n.chars().take(120).collect();
          }
          if arg0.get("email").is_some() {
            let raw_em = arg0.get("email").and_then(|v| v.as_str()).unwrap_or("").trim().to_lowercase();
            if raw_em.is_empty() {
              st.store.accounts[idx].email = None;
              st.store.accounts[idx].email_locked = false;
            } else if st.store.accounts[idx].email.as_deref() != Some(raw_em.as_str()) {
              st.store.accounts[idx].email = Some(raw_em.chars().take(120).collect());
              st.store.accounts[idx].email_locked = true;
            }
          }
          if let Some(tags_arr) = arg0.get("tags").and_then(|v| v.as_array()) {
            st.store.accounts[idx].tags = tags_arr
              .iter()
              .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
              .filter(|s| !s.is_empty())
              .collect();
          }
          if let Some(pin) = arg0.get("pinned").and_then(|v| v.as_bool()) {
            st.store.accounts[idx].pinned = pin;
          }
          if let Some(mode) = arg0.get("autoApproveMode").and_then(|v| v.as_str()) {
            let mode = mode.to_string();
            st.store.accounts[idx].set_auto_approve_mode(&mode);
          } else if let Some(aa) = arg0.get("autoApprove").and_then(|v| v.as_bool()) {
            if !aa {
              st.store.accounts[idx].set_auto_approve_mode("off");
            } else if !st.store.accounts[idx].auto_approve_on() {
              st.store.accounts[idx].set_auto_approve_mode("filtered");
            }
          }
          if arg0.get("proxyUrl").is_some() {
            let np = normalize_account_proxy(arg0.get("proxyUrl").and_then(|v| v.as_str()))?;
            if st.store.accounts[idx].proxy_url != np {
              st.store.accounts[idx].proxy_url = np;
              needs_recreate = true;
              proxy_changed = true;
            }
          }
          if arg0.get("timezone").is_some() {
            let ntz = arg0
              .get("timezone")
              .and_then(|v| v.as_str())
              .map(str::trim)
              .filter(|s| !s.is_empty())
              .map(String::from);
            if st.store.accounts[idx].timezone != ntz {
              st.store.accounts[idx].timezone = ntz;
              needs_recreate = true;
            }
          }
          if let Some(ck) = arg0.get("cookieText").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()) {
            let parsed = parse_cookie_input(ck)?;
            let (exp, sess) = summarize_cookie_expiry(&parsed);
            st.store.accounts[idx].cookie_expires_at_ms = exp;
            st.store.accounts[idx].cookie_session_only = sess;
            st.store.accounts[idx].auth_state = "authenticated".into();
            st.store.accounts[idx].set_auto_approve_mode("off");
            if st.store.accounts[idx].email.is_none() {
              st.store.accounts[idx].email = extract_email_hint_from_cookies(&parsed);
            }
            imported_cookies = parsed;
          }
          if needs_recreate {
            if let Some(rem) = st.warm_pool.remove(&id) {
              if let Some(wv) = app.get_webview(&rem.webview_label) {
                let _ = wv.close();
              }
            }
          }
          if proxy_changed {
            let alias = st.store.accounts[idx].alias.clone();
            match st.store.accounts[idx].proxy_url.clone() {
              Some(px) => {
                Self::set_proxy_state_locked(
                  &mut st,
                  &id,
                  "applying",
                  None,
                  Some("Applying proxy and reloading the account…".into()),
                );
                st.notice = Some(format!(
                  "Proxy saved for \"{alias}\" ({}) — reloading the account through it now; no app restart needed. Checking the exit IP inside the account…",
                  masked_proxy_label(Some(&px))
                ));
              }
              None => {
                st.proxy_states.remove(&id);
                st.notice = Some(format!(
                  "Proxy cleared for \"{alias}\" — reloading the account on your normal connection now; no app restart needed."
                ));
              }
            }
            if st
              .account_errors
              .get(&id)
              .map(|e| e.starts_with("Proxy"))
              .unwrap_or(false)
            {
              st.account_errors.remove(&id);
            }
          } else {
            st.notice = Some("Account settings saved".into());
          }
        }
        if needs_recreate || !imported_cookies.is_empty() {
          // Give the closed WebView2 environment (old --proxy-server,
          // same profile folder) time to release before recreating
          // with the same label/profile, or it may reuse the old route.
          tokio::time::sleep(Duration::from_millis(400)).await;
          let is_fg = self.inner.lock().await.active_account_id.as_deref() == Some(id.as_str());
          let _ = self.ensure_account_view(app, &id, is_fg).await;
          if proxy_changed {
            let has_proxy = self
              .inner
              .lock()
              .await
              .store
              .accounts
              .iter()
              .find(|a| a.id == id)
              .map(|a| a.proxy_url.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false))
              .unwrap_or(false);
            if has_proxy {
              let mgr = Arc::clone(self);
              let app_c = app.clone();
              let aid = id.clone();
              tauri::async_runtime::spawn(async move {
                mgr.verify_proxy_exit(&app_c, &aid, true).await;
              });
            }
          }
          if !imported_cookies.is_empty() {
            self.inject_cookies_via_js(app, &id, &imported_cookies).await;
          }
        }
        self.sync_plugins_to_account(app, &id).await;
        // Turning auto-approve on starts watching immediately, even
        // if this account's chat has never been opened.
        let is_on = self
          .inner
          .lock()
          .await
          .store
          .accounts
          .iter()
          .find(|a| a.id == id)
          .map(|a| a.auto_approve_on())
          .unwrap_or(false);
        if is_on {
          self.ensure_auto_approve_views(app, false).await;
          self.sync_plugins_to_account(app, &id).await;
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "togglePinAccount" => {
        let id = arg0.as_str().ok_or("Missing account ID")?;
        {
          let mut st = self.inner.lock().await;
          if let Some(a) = st.store.accounts.iter_mut().find(|a| a.id == id) {
            a.pinned = !a.pinned;
          }
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "deleteAccount" => {
        let id = arg0.as_str().ok_or("Missing account ID")?.to_string();
        let prof_dir = {
          let mut st = self.inner.lock().await;
          if let Some(rem) = st.warm_pool.remove(&id) {
            if let Some(wv) = app.get_webview(&rem.webview_label) {
              let _ = wv.close();
            }
          }
          st.store.accounts.retain(|a| a.id != id);
          for g in &mut st.store.group_chats {
            g.members.retain(|m| !(m.kind == "muse" && m.id == id));
          }
          if st.split_secondary_account_id.as_deref() == Some(id.as_str()) {
            st.split_secondary_account_id = None;
          }
          if st.active_account_id.as_deref() == Some(id.as_str()) {
            st.active_account_id = st.store.accounts.first().map(|a| a.id.clone());
            st.store.last_active_account_id = st.active_account_id.clone();
          }
          st.account_errors.remove(&id);
          st.account_bot_states.remove(&id);
          st.proxy_states.remove(&id);
          st.notice = Some("Deleted the account and its isolated data folder".into());
          st.user_data_dir.join("profiles").join(&id)
        };
        let _ = fs::remove_dir_all(prof_dir);
        {
          let mut st = self.inner.lock().await;
          Self::apply_layout_locked(app, &mut st);
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "reorderAccounts" => {
        if let Some(ids) = arg0.as_array() {
          let order: Vec<String> = ids.iter().filter_map(|v| v.as_str().map(String::from)).collect();
          let mut st = self.inner.lock().await;
          let mut map: HashMap<String, MuseAccountRecord> = st
            .store
            .accounts
            .drain(..)
            .map(|a| (a.id.clone(), a))
            .collect();
          for id in order {
            if let Some(a) = map.remove(&id) {
              st.store.accounts.push(a);
            }
          }
          for (_, rem) in map {
            st.store.accounts.push(rem);
          }
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "clearAccountSession" => {
        let id = arg0.as_str().ok_or("Missing account ID")?.to_string();
        let prof_dir = {
          let mut st = self.inner.lock().await;
          if let Some(rem) = st.warm_pool.remove(&id) {
            if let Some(wv) = app.get_webview(&rem.webview_label) {
              let _ = wv.close();
            }
          }
          if let Some(a) = st.store.accounts.iter_mut().find(|a| a.id == id) {
            a.email = None;
            a.email_locked = false;
            a.avatar_url = None;
            a.quota_text = None;
            a.quota_percent = None;
            a.quota_detail = None;
            a.auth_state = "logged_out".into();
            a.set_auto_approve_mode("off");
            a.cookie_expires_at_ms = None;
            a.cookie_session_only = false;
          }
          st.notice = Some("Cleared this account's session — please sign in again".into());
          st.user_data_dir.join("profiles").join(&id)
        };
        let _ = fs::remove_dir_all(&prof_dir);
        let is_fg = self.inner.lock().await.active_account_id.as_deref() == Some(id.as_str());
        let _ = self.ensure_account_view(app, &id, is_fg).await;
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "refreshAccountQuota" => {
        let target_id = arg0.as_str().filter(|s| !s.is_empty()).map(String::from);
        let ids: Vec<String> = {
          let st = self.inner.lock().await;
          if let Some(t) = target_id {
            vec![t]
          } else {
            st.warm_pool.keys().cloned().collect()
          }
        };
        for id in ids {
          if let Some(lbl) = self.inner.lock().await.warm_pool.get(&id).map(|e| e.webview_label.clone()) {
            if let Some(wv) = app.get_webview(&lbl) {
              let _ = wv.eval("window.__museRefreshBackendQuota && window.__museRefreshBackendQuota(true);");
            }
          }
          tokio::time::sleep(Duration::from_millis(400)).await;
          self.probe_account_view(app, &id).await;
        }
        Ok(serde_json::to_value(self.emit_snapshot(app).await).unwrap())
      }

      "copyAccountCookies" => {
        let id = arg0.as_str().ok_or("Missing account ID")?;
        let fmt = arg1.as_str().unwrap_or("netscape");
        let label = self.ensure_account_view(app, id, false).await?;
        let mut specs: Vec<CookieSpec> = Vec::new();
        if let Some(wv) = app.get_webview(&label) {
          if let Some(val) = Self::eval_json(&wv, "JSON.stringify(document.cookie || '')").await {
            if let Some(raw) = val.as_str() {
              if let Ok(parsed) = parse_cookie_input(raw) {
                specs = parsed;
              }
            }
          }
        }
        let formatted = format_cookies_export(&specs, fmt);
        if let Ok(mut cb) = arboard::Clipboard::new() {
          let _ = cb.set_text(formatted);
        }
        {
          let mut st = self.inner.lock().await;
          st.notice = Some(format!("Copied {} cookies ({fmt})", specs.len()));
        }
        self.emit_snapshot(app).await;
        Ok(json!({ "count": specs.len(), "format": fmt }))
      }

      "testProxy" => {
        let raw = arg0.as_str().unwrap_or("");
        let res = test_proxy_connection(raw).await;
        Ok(serde_json::to_value(res).unwrap())
      }

      "checkProxyExit" => {
        let id = arg0.as_str().ok_or("missing account ID")?.to_string();
        let is_active = self.inner.lock().await.active_account_id.as_deref() == Some(id.as_str());
        let _ = self.ensure_account_view(app, &id, is_active).await;
        Ok(self.verify_proxy_exit(app, &id, false).await)
      }

      "reloadActiveMuse" => {
        if let Some(wv) = self.active_muse_webview(app).await {
          let _ = wv.eval("location.reload();");
        }
        Ok(Value::Bool(true))
      }

      "navigateActiveMuse" => {
        let action = arg0.as_str().unwrap_or("home");
        if let Some(wv) = self.active_muse_webview(app).await {
          match action {
            "back" => { let _ = wv.eval("history.back();"); }
            "forward" => { let _ = wv.eval("history.forward();"); }
            _ => { let _ = wv.eval("location.href = 'https://muse.ai/';"); }
          }
        }
        Ok(Value::Bool(true))
      }

      "copyActiveMuseUrl" => {
        let url_str = self
          .active_muse_webview(app)
          .await
          .and_then(|wv| wv.url().ok())
          .map(|u| u.to_string())
          .unwrap_or_else(|| "https://muse.ai/".into());
        if let Ok(mut cb) = arboard::Clipboard::new() {
          let _ = cb.set_text(url_str.clone());
        }
        {
          let mut st = self.inner.lock().await;
          st.notice = Some("Copied the current Muse page link".into());
        }
        self.emit_snapshot(app).await;
        Ok(json!({ "url": url_str }))
      }

      "switchToBestQuotaAccount" => {
        let best_id = {
          let st = self.inner.lock().await;
          self.pick_best_quota_locked(&st, st.active_account_id.as_deref())
        };
        let Some(target) = best_id else {
          return Err("No other account available".into());
        };
        {
          let mut st = self.inner.lock().await;
          st.active_account_id = Some(target.clone());
          st.store.last_active_account_id = Some(target.clone());
          st.active_section = "accounts".into();
          st.notice = Some("Switched to the account with the most quota left".into());
        }
        let _ = self.ensure_account_view(app, &target, true).await;
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "continueConversationOnBestAccount" => {
        let mut excerpt = String::new();
        if let Some(wv) = self.active_muse_webview(app).await {
          let mut msgs: Vec<Value> = Self::eval_json(&wv, muse_scripts::RELAY_READ_CHAT_JS)
            .await
            .and_then(|v| v.get("messages").and_then(|m| m.as_array()).cloned())
            .unwrap_or_default();
          if msgs.is_empty() {
            msgs = Self::eval_json(&wv, muse_scripts::EXPORT_CONVERSATION_JS)
              .await
              .and_then(|v| v.get("messages").and_then(|m| m.as_array()).cloned())
              .unwrap_or_default();
          }
          let recent: Vec<String> = msgs
            .iter()
            .rev()
            .take(8)
            .rev()
            .filter_map(|m| {
              let role_raw = m.get("role").and_then(|r| r.as_str()).unwrap_or("message");
              let role = match role_raw {
                "user" => "User",
                "assistant" => "Muse",
                other => other,
              };
              let txt = m
                .get("content")
                .or_else(|| m.get("text"))
                .and_then(|t| t.as_str())
                .unwrap_or("")
                .trim();
              if txt.is_empty() {
                None
              } else {
                Some(format!("【{role}】{}", txt.chars().take(900).collect::<String>()))
              }
            })
            .collect();
          excerpt = recent.join("\n\n").chars().take(3600).collect();
        }
        if excerpt.trim().is_empty() {
          return Err("No conversation found on the current page — open a chat first, then continue on the best-quota account".into());
        }
        let best_id = {
          let st = self.inner.lock().await;
          self.pick_best_quota_locked(&st, st.active_account_id.as_deref())
        }
        .ok_or("No other account available for handoff")?;
        let handoff = format!(
          "Please continue from the context below (handed over from another Muse account):\n\n{excerpt}\n\nBriefly confirm you understand the context, then wait for my next instruction."
        );
        if let Ok(mut cb) = arboard::Clipboard::new() {
          let _ = cb.set_text(handoff.clone());
        }
        {
          let mut st = self.inner.lock().await;
          st.active_account_id = Some(best_id.clone());
          st.store.last_active_account_id = Some(best_id.clone());
          st.active_section = "accounts".into();
          st.notice = Some("Switched to the best-quota account and filled in the handoff context (also copied to clipboard)".into());
        }
        let lbl = self.ensure_account_view(app, &best_id, true).await?;
        for _ in 0..24 {
          let is_ready = {
            let st = self.inner.lock().await;
            st.warm_pool.get(&best_id).map(|e| e.ready).unwrap_or(false)
          };
          if is_ready {
            break;
          }
          tokio::time::sleep(Duration::from_millis(250)).await;
        }
        tokio::time::sleep(Duration::from_millis(350)).await;
        if let Some(wv) = app.get_webview(&lbl) {
          let inject_js = muse_scripts::build_inject_composer_js(&handoff, false);
          for _ in 0..8 {
            if let Some(res) = Self::eval_json(&wv, &inject_js).await {
              if res.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                break;
              }
            }
            tokio::time::sleep(Duration::from_millis(350)).await;
          }
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "upsertQuickPrompt" => {
        let id = arg0.get("id").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(String::from);
        let label = arg0.get("label").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        let content = arg0.get("content").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        if label.is_empty() || content.is_empty() {
          return Err("Title and content cannot be empty".into());
        }
        {
          let mut st = self.inner.lock().await;
          if let Some(eid) = id {
            if let Some(p) = st.store.quick_prompts.iter_mut().find(|x| x.id == eid) {
              p.label = label;
              p.content = content;
            }
          } else {
            st.store.quick_prompts.push(QuickPromptRecord {
              id: uuid::Uuid::new_v4().to_string(),
              label,
              content,
            });
          }
          st.notice = Some("Saved quick prompt".into());
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "deleteQuickPrompt" => {
        let id = arg0.as_str().ok_or("Missing quick prompt ID")?;
        {
          let mut st = self.inner.lock().await;
          st.store.quick_prompts.retain(|p| p.id != id);
          st.notice = Some("Deleted quick prompt".into());
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "openMetaAccountCenter" => {
        let id = arg0.as_str().ok_or("Missing account ID")?.to_string();
        {
          let mut st = self.inner.lock().await;
          if let Some(a) = st.store.accounts.iter_mut().find(|a| a.id == id) {
            a.email_locked = false;
          }
          st.active_account_id = Some(id.clone());
          st.active_section = "accounts".into();
          st.notice = Some("Opened Meta Accounts Center (the real sign-in email will sync automatically)".into());
        }
        let lbl = self.ensure_account_view(app, &id, true).await?;
        if let Some(wv) = app.get_webview(&lbl) {
          let _ = wv.eval("location.href = 'https://accountscenter.meta.com/';");
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "openMuseSpaces" => {
        let id = arg0.as_str().ok_or("Missing account ID")?.to_string();
        {
          let mut st = self.inner.lock().await;
          st.active_account_id = Some(id.clone());
          st.active_section = "accounts".into();
        }
        let lbl = self.ensure_account_view(app, &id, true).await?;
        if let Some(wv) = app.get_webview(&lbl) {
          let _ = wv.eval("location.href = 'https://muse.ai/spaces';");
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "openExternalUrl" => {
        if let Some(u) = arg0.as_str().filter(|s| !s.is_empty()) {
          let _ = open::that(u);
        }
        Ok(Value::Bool(true))
      }

      "revealDownload" => {
        let p = arg0.as_str().unwrap_or("").trim();
        if !p.is_empty() && PathBuf::from(p).exists() {
          #[cfg(windows)]
          {
            let _ = std::process::Command::new("explorer")
              .arg(format!("/select,{p}"))
              .spawn();
          }
          #[cfg(not(windows))]
          {
            let _ = open::that(PathBuf::from(p).parent().unwrap_or(std::path::Path::new(".")));
          }
        } else {
          let dl = dirs::download_dir().unwrap_or_else(|| PathBuf::from("."));
          let _ = open::that(dl);
        }
        Ok(Value::Bool(true))
      }

      "cancelDownload" => {
        let id = arg0.as_str().unwrap_or("");
        {
          let mut st = self.inner.lock().await;
          if let Some(d) = st.downloads.iter_mut().find(|x| x.id == id) {
            d.status = "canceled".into();
            d.updated_at_ms = now_ms();
          }
        }
        Ok(serde_json::to_value(self.emit_snapshot(app).await).unwrap())
      }

      "clearFinishedDownloads" => {
        {
          let mut st = self.inner.lock().await;
          st.downloads.retain(|d| d.status == "downloading");
        }
        Ok(serde_json::to_value(self.emit_snapshot(app).await).unwrap())
      }

      "updateRelayConfig" => {
        let cfg = {
          let mut st = self.inner.lock().await;
          if let Some(en) = arg0.get("enabled").and_then(|v| v.as_bool()) {
            st.store.settings.relay.enabled = en;
          }
          if let Some(p) = arg0.get("port").and_then(|v| v.as_u64()) {
            if (1024..=65535).contains(&p) {
              st.store.settings.relay.port = p as u16;
            }
          }
          if let Some(u) = arg0.get("relayUrl").and_then(|v| v.as_str()) {
            let trimmed = u.trim();
            if trimmed.is_empty() {
              st.store.settings.relay.relay_url.clear();
            } else if let Some((ws_base, _)) = crate::relay::normalize_relay_base_url(trimmed) {
              st.store.settings.relay.relay_url = ws_base;
            } else {
              st.store.settings.relay.relay_url = trimmed.to_string();
            }
          }
          if let Some(m) = arg0.get("mobileBaseUrl").and_then(|v| v.as_str()) {
            let trimmed = m.trim();
            st.store.settings.relay.mobile_base_url = if trimmed.is_empty() {
              "https://fallahibagaskara.github.io/muse-switcher/mobile/".into()
            } else {
              trimmed.to_string()
            };
          }
          st.notice = Some(if st.store.settings.relay.enabled {
            "Phone Link (Muse Relay) enabled".into()
          } else {
            "Phone Link disabled".into()
          });
          st.store.settings.relay.clone()
        };
        crate::relay::apply_relay_config(Arc::clone(self), app.clone(), cfg);
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "testRelayEndpoint" => {
        let raw_url = arg0
          .as_str()
          .map(|s| s.trim().to_string())
          .filter(|s| !s.is_empty())
          .unwrap_or_else(|| {
            // fallback handled below if empty
            String::new()
          });
        let target = if raw_url.is_empty() {
          self.inner.lock().await.store.settings.relay.relay_url.clone()
        } else {
          raw_url
        };
        Ok(crate::relay::test_relay_endpoint(&target).await)
      }

      "resetRelaySecrets" => {
        let cfg = {
          let mut st = self.inner.lock().await;
          st.store.settings.relay.token = generate_random_hex(16);
          st.store.settings.relay.room_id = generate_random_hex(12);
          st.store.settings.relay.e2ee_key = generate_relay_e2ee_key();
          st.notice = Some("Pairing key reset — old devices must scan the QR code again".into());
          st.store.settings.relay.clone()
        };
        crate::relay::apply_relay_config(Arc::clone(self), app.clone(), cfg);
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "injectTextToActiveMuse" => {
        let text = arg0.as_str().unwrap_or("");
        let auto_sub = arg1.as_bool().unwrap_or(false);
        let Some(wv) = self.active_muse_webview(app).await else {
          return Ok(json!({ "ok": false, "error": "No Muse account selected" }));
        };
        let js = muse_scripts::build_inject_composer_js(text, auto_sub);
        let res = Self::eval_json(&wv, &js)
          .await
          .unwrap_or_else(|| json!({ "ok": false, "error": "Injection failed" }));
        Ok(res)
      }

      "injectTextToAccount" => {
        let target_id = arg0.as_str().unwrap_or("").trim().to_string();
        let text = arg1.as_str().unwrap_or("");
        let auto_sub = arg2.as_bool().unwrap_or(false);
        if target_id.is_empty() {
          return Ok(json!({ "ok": false, "error": "Missing target account ID" }));
        }
        let is_fg = {
          let st = self.inner.lock().await;
          st.active_account_id.as_deref() == Some(target_id.as_str())
            || st.split_secondary_account_id.as_deref() == Some(target_id.as_str())
        };
        let _ = self.ensure_account_view(app, &target_id, is_fg).await;
        let label_opt = {
          let st = self.inner.lock().await;
          st.warm_pool.get(&target_id).map(|e| e.webview_label.clone())
        };
        let Some(label) = label_opt else {
          return Ok(json!({ "ok": false, "error": "Account container not ready" }));
        };
        let Some(wv) = app.get_webview(&label) else {
          return Ok(json!({ "ok": false, "error": "Account view unavailable" }));
        };
        let js = muse_scripts::build_inject_composer_js(text, auto_sub);
        let res = Self::eval_json(&wv, &js)
          .await
          .unwrap_or_else(|| json!({ "ok": false, "error": "Injection failed" }));
        Ok(res)
      }

      "readActiveMuseLatestReply" => {
        let active_id = { self.inner.lock().await.active_account_id.clone() };
        let Some(wv) = self.active_muse_webview(app).await else {
          return Ok(json!({ "ok": false, "text": "", "error": "No Muse account selected" }));
        };
        let val = Self::eval_json(&wv, muse_scripts::RELAY_READ_CHAT_JS)
          .await
          .unwrap_or(Value::Null);
        let msgs = val.get("messages").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        let latest = msgs
          .iter()
          .rev()
          .find(|m| m.get("role").and_then(|v| v.as_str()) == Some("assistant"))
          .or_else(|| msgs.last());
        let text = latest
          .and_then(|m| m.get("content").and_then(|v| v.as_str()))
          .unwrap_or("")
          .trim()
          .to_string();
        Ok(json!({ "ok": !text.is_empty(), "text": text, "accountId": active_id }))
      }

      "exportActiveConversation" => {
        let Some(wv) = self.active_muse_webview(app).await else {
          return Err("Open a Muse account session first".into());
        };
        let mut val = Self::eval_json(&wv, muse_scripts::RELAY_READ_CHAT_JS)
          .await
          .unwrap_or(Value::Null);
        let mut msgs = val.get("messages").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        if msgs.is_empty() {
          val = Self::eval_json(&wv, muse_scripts::EXPORT_CONVERSATION_JS)
            .await
            .unwrap_or(Value::Null);
          msgs = val.get("messages").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        }
        let clean_msgs: Vec<(String, String)> = msgs
          .iter()
          .filter_map(|m| {
            let role = m.get("role").and_then(|v| v.as_str()).unwrap_or("MESSAGE").to_uppercase();
            let txt = m
              .get("content")
              .or_else(|| m.get("text"))
              .and_then(|v| v.as_str())
              .unwrap_or("")
              .trim()
              .to_string();
            if txt.is_empty() { None } else { Some((role, txt)) }
          })
          .collect();
        if clean_msgs.is_empty() {
          return Err("No exportable conversation messages found on this page".into());
        }
        let title = val
          .get("title")
          .and_then(|v| v.as_str())
          .filter(|s| !s.trim().is_empty())
          .unwrap_or("Muse Conversation");
        let url = val
          .get("url")
          .and_then(|v| v.as_str())
          .filter(|s| !s.trim().is_empty())
          .unwrap_or("https://muse.ai/");
        let mut md = format!("# {title}\n\n- Page: {url}\n\n---\n\n");
        for (role, txt) in &clean_msgs {
          md.push_str(&format!("### {role}\n\n{txt}\n\n"));
        }
        if let Some(save_path) = rfd::FileDialog::new()
          .set_file_name("muse-conversation.md")
          .add_filter("Markdown", &["md"])
          .save_file()
        {
          fs::write(&save_path, md).map_err(|e| format!("Save failed: {e}"))?;
          {
            let mut st = self.inner.lock().await;
            st.notice = Some(format!("Exported {} messages", clean_msgs.len()));
          }
          self.emit_snapshot(app).await;
          return Ok(json!({ "savedPath": save_path.to_string_lossy(), "messageCount": clean_msgs.len() }));
        }
        Ok(json!({ "savedPath": Value::Null, "messageCount": clean_msgs.len() }))
      }

      // ---- Group Chat ----
      "selectGroupChat" => {
        let gid = arg0.as_str().map(String::from);
        {
          let mut st = self.inner.lock().await;
          st.active_group_id = gid;
          st.active_section = "groups".into();
          Self::apply_layout_locked(app, &mut st);
        }
        Ok(serde_json::to_value(self.emit_snapshot(app).await).unwrap())
      }

      "createGroupChat" => {
        let name = arg0.as_str().unwrap_or("").trim().to_string();
        let members: Vec<MemberKey> = serde_json::from_value(arg1).unwrap_or_default();
        if name.is_empty() {
          return Err("Group name cannot be empty — type a name for the group first".into());
        }
        if members.is_empty() {
          return Err("Select at least one group member".into());
        }
        {
          let mut st = self.inner.lock().await;
          let gid = uuid::Uuid::new_v4().to_string();
          st.store.group_chats.insert(
            0,
            GroupChatRecord {
              id: gid.clone(),
              name,
              members,
              created_at_ms: now_ms(),
              messages: vec![],
              shared_context: String::new(),
              shared_skills: vec![],
              member_roles: vec![],
              workflow_mode: "parallel".into(),
              max_relay_hops: 2,
              thread_bindings: HashMap::new(),
            },
          );
          st.active_group_id = Some(gid);
          st.active_section = "groups".into();
          Self::apply_layout_locked(app, &mut st);
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "updateGroupChat" => {
        let gid = arg0.as_str().ok_or("Missing group chat ID")?;
        let name = arg1.as_str().unwrap_or("").trim().to_string();
        let members: Vec<MemberKey> = serde_json::from_value(arg2).unwrap_or_default();
        {
          let mut st = self.inner.lock().await;
          let g = st.store.group_chats.iter_mut().find(|x| x.id == gid).ok_or("Group chat not found")?;
          if !name.is_empty() { g.name = name; }
          if !members.is_empty() { g.members = members; }
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "deleteGroupChat" => {
        let gid = arg0.as_str().ok_or("Missing group chat ID")?;
        {
          let mut st = self.inner.lock().await;
          st.store.group_chats.retain(|g| g.id != gid);
          if st.active_group_id.as_deref() == Some(gid) {
            st.active_group_id = st.store.group_chats.first().map(|g| g.id.clone());
          }
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "updateGroupKnowledge" => {
        let gid = arg0.get("groupId").and_then(|v| v.as_str()).ok_or("Missing groupId")?;
        let ctx = arg0.get("sharedContext").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let skills: Vec<GroupSharedSkill> = serde_json::from_value(arg0.get("sharedSkills").cloned().unwrap_or(json!([]))).unwrap_or_default();
        let roles: Vec<GroupMemberRole> = serde_json::from_value(arg0.get("memberRoles").cloned().unwrap_or(json!([]))).unwrap_or_default();
        {
          let mut st = self.inner.lock().await;
          let g = st.store.group_chats.iter_mut().find(|x| x.id == gid).ok_or("Group chat not found")?;
          g.shared_context = ctx;
          g.shared_skills = skills;
          g.member_roles = roles;
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "appendGroupSharedContext" => {
        let gid = arg0.as_str().ok_or("Missing group chat ID")?;
        let snippet = arg1.as_str().unwrap_or("").trim();
        if !snippet.is_empty() {
          let mut st = self.inner.lock().await;
          if let Some(g) = st.store.group_chats.iter_mut().find(|x| x.id == gid) {
            if !g.shared_context.trim().is_empty() {
              g.shared_context.push_str("\n\n");
            }
            g.shared_context.push_str(snippet);
          }
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "pinLatestRoundConclusion" => {
        let gid = arg0.as_str().ok_or("Missing group chat ID")?;
        {
          let mut st = self.inner.lock().await;
          let g = st.store.group_chats.iter_mut().find(|x| x.id == gid).ok_or("Group chat not found")?;
          let summary = summarize_latest_round(g).ok_or("No complete reply to save yet")?;
          if !g.shared_context.trim().is_empty() {
            g.shared_context.push_str("\n\n");
          }
          g.shared_context.push_str(&summary);
          st.notice = Some("Saved this round's conclusion to the group's shared context".into());
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "updateGroupWorkflow" => {
        let gid = arg0.as_str().ok_or("Missing group chat ID")?;
        let mode = arg1.as_str().unwrap_or("parallel").to_string();
        let hops = arg2.as_i64().unwrap_or(2).clamp(1, 5) as i32;
        {
          let mut st = self.inner.lock().await;
          let g = st.store.group_chats.iter_mut().find(|x| x.id == gid).ok_or("Group chat not found")?;
          g.workflow_mode = mode;
          g.max_relay_hops = hops;
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "startGroupNewTopic" => {
        let gid = arg0.as_str().ok_or("Missing group chat ID")?;
        let keep_ctx = arg1.as_bool().unwrap_or(true);
        {
          let mut st = self.inner.lock().await;
          let g = st.store.group_chats.iter_mut().find(|x| x.id == gid).ok_or("Group chat not found")?;
          g.messages.clear();
          g.thread_bindings.clear();
          if !keep_ctx {
            g.shared_context.clear();
          }
          st.group_context_synced.retain(|k, _| !k.starts_with(&format!("{gid}|")));
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "sendGroupMessage" => {
        let gid = arg0.get("groupId").and_then(|v| v.as_str()).ok_or("Missing groupId")?.to_string();
        let content = arg0.get("content").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        let targets: Option<Vec<MemberKey>> = arg0.get("targetMembers").and_then(|v| serde_json::from_value(v.clone()).ok());
        let auto_ch: Option<Vec<String>> = arg0.get("autoChannels").and_then(|v| serde_json::from_value(v.clone()).ok());
        let split_by_mention = arg0.get("splitByMention").and_then(|v| v.as_bool()).unwrap_or(false);
        let snap = self.send_group_message(app, gid, content, targets, auto_ch, split_by_mention).await?;
        Ok(serde_json::to_value(snap).unwrap())
      }

      "retryGroupMessage" => {
        let gid = arg0.as_str().ok_or("Missing groupId")?.to_string();
        let mid = arg1.as_str().ok_or("Missing messageId")?.to_string();
        let snap = self.retry_group_message(app, gid, mid).await?;
        Ok(serde_json::to_value(snap).unwrap())
      }

      // ---- External Agents ----
      "upsertExternalAgent" => {
        let id = arg0.get("id").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(String::from);
        let kind = arg0.get("kind").and_then(|v| v.as_str()).unwrap_or("openai_api").to_string();
        let name = arg0.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        if name.is_empty() { return Err("Name cannot be empty".into()); }
        let rec = ExternalAgentRecord {
          id: id.clone().unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
          kind,
          name,
          created_at_ms: now_ms(),
          base_url: arg0.get("baseUrl").and_then(|v| v.as_str()).map(String::from),
          api_key: arg0.get("apiKey").and_then(|v| v.as_str()).map(String::from),
          model: arg0.get("model").and_then(|v| v.as_str()).map(String::from),
          command: arg0.get("command").and_then(|v| v.as_str()).map(String::from),
          args: arg0.get("args").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default(),
          workdir: arg0.get("workdir").and_then(|v| v.as_str()).map(String::from),
        };
        {
          let mut st = self.inner.lock().await;
          if let Some(idx) = st.store.external_agents.iter().position(|e| e.id == rec.id) {
            st.store.external_agents[idx] = rec;
          } else {
            st.store.external_agents.insert(0, rec);
          }
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "deleteExternalAgent" => {
        let id = arg0.as_str().ok_or("Missing external member ID")?;
        {
          let mut st = self.inner.lock().await;
          st.store.external_agents.retain(|e| e.id != id);
          for g in &mut st.store.group_chats {
            g.members.retain(|m| m.id != id);
          }
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      // ---- Skills & Plugins ----
      "upsertSkill" => {
        let id = arg0.get("id").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(String::from);
        let name = arg0.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        if name.is_empty() { return Err("Skill name cannot be empty".into()); }
        let raw_slug = arg0.get("slug").and_then(|v| v.as_str()).unwrap_or("").trim();
        let slug = if raw_slug.is_empty() { slugify_skill_name(&name) } else { slugify_skill_name(raw_slug) };
        let rec = SkillRecord {
          id: id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
          name,
          slug,
          description: arg0.get("description").and_then(|v| v.as_str()).unwrap_or("").to_string(),
          category: arg0.get("category").and_then(|v| v.as_str()).unwrap_or("Custom").to_string(),
          content: arg0.get("content").and_then(|v| v.as_str()).unwrap_or("").to_string(),
          enabled: arg0.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true),
          scope: arg0.get("scope").and_then(|v| v.as_str()).unwrap_or("global").to_string(),
          source_path: None,
          plugin_id: None,
          updated_at_ms: now_ms(),
        };
        {
          let mut st = self.inner.lock().await;
          if let Some(idx) = st.store.skills.iter().position(|s| s.id == rec.id) {
            st.store.skills[idx] = rec;
          } else {
            st.store.skills.insert(0, rec);
          }
        }
        self.sync_plugins_to_all(app).await;
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "toggleSkill" => {
        let id = arg0.as_str().ok_or("Missing Skill ID")?;
        let en = arg1.as_bool().unwrap_or(true);
        {
          let mut st = self.inner.lock().await;
          if let Some(s) = st.store.skills.iter_mut().find(|x| x.id == id) {
            s.enabled = en;
          }
        }
        self.sync_plugins_to_all(app).await;
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "deleteSkill" => {
        let id = arg0.as_str().ok_or("Missing Skill ID")?;
        {
          let mut st = self.inner.lock().await;
          st.store.skills.retain(|s| s.id != id);
        }
        self.sync_plugins_to_all(app).await;
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "importSkillMarkdownFiles" => {
        let mut imported = 0usize;
        if let Some(files) = rfd::FileDialog::new()
          .add_filter("Markdown", &["md", "markdown"])
          .pick_files()
        {
          let mut st = self.inner.lock().await;
          for f in files {
            if let Ok(raw) = fs::read_to_string(&f) {
              let fb = f.file_stem().and_then(|s| s.to_str()).unwrap_or("skill");
              let rec = parse_skill_markdown(&raw, fb, Some(f.to_string_lossy().to_string()));
              if let Some(idx) = st.store.skills.iter().position(|s| s.slug == rec.slug) {
                st.store.skills[idx] = rec;
              } else {
                st.store.skills.insert(0, rec);
              }
              imported += 1;
            }
          }
          st.notice = Some(format!("Imported {imported} SKILL.md files"));
        }
        self.sync_plugins_to_all(app).await;
        let snap = self.persist_and_emit(app).await;
        Ok(json!({ "snapshot": snap, "imported": imported }))
      }

      "scanLocalSkillsFolder" => {
        let target_dir = arg0
          .as_str()
          .filter(|s| !s.is_empty())
          .map(PathBuf::from)
          .or_else(|| rfd::FileDialog::new().pick_folder());
        let Some(dir) = target_dir else {
          let snap = self.emit_snapshot(app).await;
          return Ok(json!({ "snapshot": snap, "imported": 0, "dirPath": Value::Null }));
        };
        let found = scan_local_skills_directory(&dir);
        let count = found.len();
        {
          let mut st = self.inner.lock().await;
          for rec in found {
            if let Some(idx) = st.store.skills.iter().position(|s| s.slug == rec.slug) {
              st.store.skills[idx] = rec;
            } else {
              st.store.skills.insert(0, rec);
            }
          }
          st.store.settings.skills_watch_dir = dir.to_string_lossy().to_string();
          st.notice = Some(format!("Scanned and imported {count} skills from the folder"));
        }
        self.sync_plugins_to_all(app).await;
        let snap = self.persist_and_emit(app).await;
        Ok(json!({ "snapshot": snap, "imported": count, "dirPath": dir.to_string_lossy() }))
      }

      "exportSkillMarkdown" => {
        let id = arg0.as_str().ok_or("Missing Skill ID")?;
        let sk = self
          .inner
          .lock()
          .await
          .store
          .skills
          .iter()
          .find(|s| s.id == id)
          .cloned()
          .ok_or("Skill not found")?;
        if let Some(path) = rfd::FileDialog::new()
          .set_file_name(&format!("{}-SKILL.md", sk.slug))
          .save_file()
        {
          fs::write(&path, serialize_skill_markdown(&sk)).map_err(|e| e.to_string())?;
          return Ok(json!({ "savedPath": path.to_string_lossy() }));
        }
        Ok(json!({ "savedPath": Value::Null }))
      }

      "attachSkillToGroup" => {
        let sid = arg0.as_str().ok_or("Missing skillId")?;
        let gid = arg1.as_str().ok_or("Missing groupId")?;
        {
          let mut st = self.inner.lock().await;
          let sk = st.store.skills.iter().find(|s| s.id == sid).cloned().ok_or("Skill not found")?;
          let g = st.store.group_chats.iter_mut().find(|x| x.id == gid).ok_or("Group chat not found")?;
          if let Some(existing) = g.shared_skills.iter_mut().find(|x| x.name == sk.name) {
            existing.content = sk.content;
            existing.enabled = true;
          } else {
            g.shared_skills.push(GroupSharedSkill {
              id: uuid::Uuid::new_v4().to_string(),
              name: sk.name.clone(),
              description: sk.description,
              content: sk.content,
              enabled: true,
              global_skill_id: Some(sk.id),
            });
          }
          st.notice = Some(format!("Attached \"{}\" to the group chat", sk.name));
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "togglePlugin" => {
        let pid = arg0.as_str().ok_or("Missing pluginId")?;
        let en = arg1.as_bool().unwrap_or(true);
        {
          let mut st = self.inner.lock().await;
          {
            let pl = st.store.plugins.iter_mut().find(|p| p.id == pid).ok_or("Plugin not found")?;
            // Auto-approve is per-account opt-in; this toggle enables nothing.
            pl.enabled = if pid == "builtin-auto-approve" { false } else { en };
          }
          if pid == "builtin-auto-approve" {
            st.store.settings.auto_approve = false;
          }
          for sk in &mut st.store.skills {
            if sk.plugin_id.as_deref() == Some(pid) {
              sk.enabled = en;
            }
          }
        }
        if pid == "builtin-discord-bridge" && !en {
          self.discord_disconnect(app).await;
        }
        if pid == "builtin-telegram-bridge" && !en {
          self.telegram_disconnect(app).await;
        }
        self.sync_plugins_to_all(app).await;
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "updatePluginConfig" => {
        let pid = arg0.as_str().ok_or("Missing pluginId")?;
        {
          let mut st = self.inner.lock().await;
          let pl = st.store.plugins.iter_mut().find(|p| p.id == pid).ok_or("Plugin not found")?;
          if let Some(obj) = arg1.as_object() {
            for (k, v) in obj {
              pl.config.insert(k.clone(), v.clone());
            }
          }
          if let Some(css) = arg2.as_str() {
            pl.custom_css = Some(css.to_string());
          }
          if pid == "builtin-quota-keepalive" {
            if let Some(iv) = pl.config.get("intervalMins").and_then(|v| v.as_i64()) {
              st.store.settings.silent_sync_interval_mins = iv.clamp(0, 120) as i32;
            }
          }
        }
        self.sync_plugins_to_all(app).await;
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "installCustomPlugin" => {
        let raw = arg0.as_str().unwrap_or("");
        let pl = validate_custom_plugin_manifest(raw)?;
        {
          let mut st = self.inner.lock().await;
          if let Some(idx) = st.store.plugins.iter().position(|p| p.id == pl.id) {
            st.store.plugins[idx] = pl.clone();
          } else {
            st.store.plugins.push(pl.clone());
          }
          if let Some(bundled) = &pl.bundled_skills {
            st.store.skills.retain(|s| s.plugin_id.as_deref() != Some(pl.id.as_str()));
            for bs in bundled {
              st.store.skills.insert(
                0,
                SkillRecord {
                  id: uuid::Uuid::new_v4().to_string(),
                  name: bs.name.clone(),
                  slug: bs.slug.clone().unwrap_or_else(|| slugify_skill_name(&bs.name)),
                  description: bs.description.clone(),
                  category: bs.category.clone().unwrap_or_else(|| pl.name.clone()),
                  content: bs.content.clone(),
                  enabled: pl.enabled,
                  scope: "global".into(),
                  source_path: None,
                  plugin_id: Some(pl.id.clone()),
                  updated_at_ms: now_ms(),
                },
              );
            }
          }
          st.notice = Some(format!("Installed plugin \"{}\"", pl.name));
        }
        self.sync_plugins_to_all(app).await;
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "importPluginJsonFile" => {
        if let Some(path) = rfd::FileDialog::new().add_filter("JSON", &["json"]).pick_file() {
          let raw = fs::read_to_string(&path).map_err(|e| e.to_string())?;
          let pl = validate_custom_plugin_manifest(&raw)?;
          let snap = Box::pin(self.dispatch(app, "installCustomPlugin", vec![Value::String(raw)])).await?;
          return Ok(json!({ "snapshot": snap, "pluginName": pl.name }));
        }
        let snap = self.emit_snapshot(app).await;
        Ok(json!({ "snapshot": snap, "pluginName": Value::Null }))
      }

      "exportPluginJson" => {
        let pid = arg0.as_str().ok_or("Missing pluginId")?;
        let pl = self.inner.lock().await.store.plugins.iter().find(|p| p.id == pid).cloned().ok_or("Plugin not found")?;
        if let Some(path) = rfd::FileDialog::new().set_file_name(&format!("{}.muse-plugin.json", pl.id)).save_file() {
          fs::write(&path, serde_json::to_string_pretty(&pl).unwrap()).map_err(|e| e.to_string())?;
          return Ok(json!({ "savedPath": path.to_string_lossy() }));
        }
        Ok(json!({ "savedPath": Value::Null }))
      }

      "deletePlugin" => {
        let pid = arg0.as_str().ok_or("Missing pluginId")?;
        {
          let mut st = self.inner.lock().await;
          let idx = st.store.plugins.iter().position(|p| p.id == pid).ok_or("Plugin not found")?;
          if st.store.plugins[idx].builtin {
            return Err("Built-in plugins cannot be deleted".into());
          }
          st.store.plugins.remove(idx);
          st.store.skills.retain(|s| s.plugin_id.as_deref() != Some(pid));
        }
        self.sync_plugins_to_all(app).await;
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "runPluginWebhook" => {
        let pid = arg0.as_str().ok_or("Missing pluginId")?;
        let wid = arg1.as_str().ok_or("Missing webhookId")?;
        let input = arg2.as_str().unwrap_or("");
        let (action, acc_name) = {
          let st = self.inner.lock().await;
          let pl = st.store.plugins.iter().find(|p| p.id == pid && p.enabled).ok_or("Plugin is not enabled")?;
          let act = pl
            .webhooks
            .as_ref()
            .and_then(|w| w.iter().find(|x| x.id == wid))
            .cloned()
            .ok_or("Webhook not found")?;
          let acc = st
            .store
            .accounts
            .iter()
            .find(|a| Some(a.id.as_str()) == st.active_account_id.as_deref())
            .map(|a| a.alias.clone())
            .unwrap_or_default();
          (act, acc)
        };
        let out = execute_plugin_webhook(&action, input, &acc_name, "https://muse.ai/").await?;
        if action.insert_mode.as_deref() == Some("copy") {
          if let Ok(mut cb) = arboard::Clipboard::new() {
            let _ = cb.set_text(out.clone());
          }
        }
        Ok(json!({ "output": out }))
      }

      // ---- Discord Bridge plugin ----
      "updateDiscordConfig" => {
        self.discord_update_config(app, &arg0).await?;
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }
      "discordConnect" => {
        self.discord_connect(app).await?;
        Ok(serde_json::to_value(self.emit_snapshot(app).await).unwrap())
      }
      "discordDisconnect" => {
        self.discord_disconnect(app).await;
        Ok(serde_json::to_value(self.emit_snapshot(app).await).unwrap())
      }
      "discordSyncRoles" => {
        let msg = self.discord_sync_roles(app).await?;
        {
          let mut st = self.inner.lock().await;
          st.notice = Some(msg);
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      // ---- Telegram Bridge plugin ----
      "updateTelegramConfig" => {
        self.telegram_update_config(app, &arg0).await?;
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }
      "telegramConnect" => {
        self.telegram_connect(app).await?;
        Ok(serde_json::to_value(self.emit_snapshot(app).await).unwrap())
      }
      "telegramDisconnect" => {
        self.telegram_disconnect(app).await;
        Ok(serde_json::to_value(self.emit_snapshot(app).await).unwrap())
      }

      // ---- Settings & Adapters ----
      "saveSiteAdapterOverrides" => {
        let raw = arg0.as_str().unwrap_or("").trim();
        let arr: Vec<SiteAdapterConfig> = if raw.is_empty() {
          vec![]
        } else {
          serde_json::from_str(raw).map_err(|_| "Invalid site adapter JSON".to_string())?
        };
        {
          let mut st = self.inner.lock().await;
          st.store.site_adapter_overrides = arr;
          st.notice = Some("Site adapter rules updated".into());
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "resetSiteAdapterOverrides" => {
        {
          let mut st = self.inner.lock().await;
          st.store.site_adapter_overrides.clear();
          st.notice = Some("Restored the default Muse site adapter rules".into());
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "updateSettings" => {
        {
          let mut st = self.inner.lock().await;
          if let Some(t) = arg0.get("theme").and_then(|v| v.as_str()) {
            st.store.settings.theme = t.into();
          }
          if let Some(m) = arg0.get("minimizeToTray").and_then(|v| v.as_bool()) {
            st.store.settings.minimize_to_tray = m;
          }
          // Legacy global autoApprove is retired (per-account opt-in only).
          if arg0.get("autoApprove").is_some() {
            st.store.settings.auto_approve = false;
          }
          if let Some(lim) = arg0.get("sameProxyWarmLimit").and_then(|v| v.as_i64()) {
            let c = lim.clamp(1, MAX_WARM_VIEWS as i64) as i32;
            st.store.settings.same_proxy_warm_limit = c;
            st.store.settings.isolate_same_proxy_keep_alive = c <= 1;
          } else if let Some(iso) = arg0.get("isolateSameProxyKeepAlive").and_then(|v| v.as_bool()) {
            st.store.settings.isolate_same_proxy_keep_alive = iso;
            st.store.settings.same_proxy_warm_limit = if iso { 1 } else { st.store.settings.same_proxy_warm_limit.max(2) };
          }
          if let Some(pbg) = arg0.get("pauseBackgroundConnections").and_then(|v| v.as_bool()) {
            st.store.settings.pause_background_connections = pbg;
          }
          if let Some(dn) = arg0.get("desktopNotifications").and_then(|v| v.as_bool()) {
            st.store.settings.desktop_notifications = dn;
          }
          if let Some(iv) = arg0.get("silentSyncIntervalMins").and_then(|v| v.as_i64()) {
            st.store.settings.silent_sync_interval_mins = iv.clamp(0, 120) as i32;
          }
          if let Some(acu) = arg0.get("autoCheckUpdates").and_then(|v| v.as_bool()) {
            st.store.settings.auto_check_updates = acu;
          }
        }
        self.sync_plugins_to_all(app).await;
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "checkForUpdates" => {
        let silent = arg0.as_bool().unwrap_or(false);
        Ok(serde_json::to_value(self.perform_update_check(app, silent).await).unwrap())
      }

      "installUpdate" => {
        let (dl_url, exp_size) = {
          let mut st = self.inner.lock().await;
          let url = st
            .update_state
            .download_url
            .clone()
            .filter(|u| !u.is_empty())
            .ok_or("This release has no Windows installer yet — use \"Open GitHub\" to download manually")?;
          let sz = st.update_state.asset_size;
          st.update_state.status = "downloading".into();
          st.update_state.progress = 0.05;
          st.update_state.message = Some("Downloading the Windows installer…".into());
          (url, sz)
        };
        self.emit_snapshot(app).await;
        let mgr_prog = Arc::clone(self);
        let app_prog = app.clone();
        let res = download_and_launch_windows_installer(&dl_url, exp_size, move |prog, msg| {
          let m = Arc::clone(&mgr_prog);
          let a = app_prog.clone();
          tauri::async_runtime::spawn(async move {
            {
              let mut st = m.inner.lock().await;
              st.update_state.status = if prog >= 1.0 { "installing".into() } else { "downloading".into() };
              st.update_state.progress = prog;
              st.update_state.message = Some(msg);
            }
            m.emit_snapshot(&a).await;
          });
        })
        .await;
        match res {
          Ok(_) => {
            let snap = self.emit_snapshot(app).await;
            let app_exit = app.clone();
            tauri::async_runtime::spawn(async move {
              tokio::time::sleep(Duration::from_millis(800)).await;
              app_exit.exit(0);
            });
            Ok(serde_json::to_value(snap).unwrap())
          }
          Err(e) => {
            {
              let mut st = self.inner.lock().await;
              st.update_state.status = "error".into();
              st.update_state.message = Some(e.clone());
            }
            self.emit_snapshot(app).await;
            Err(e)
          }
        }
      }

      // ---- Backup & WebDAV ----
      "exportEncryptedBackup" => {
        let pass = arg0.as_str().unwrap_or("");
        let payload = self.build_backup_payload().await;
        let env = encrypt_backup_payload(&payload, pass)?;
        if let Some(path) = rfd::FileDialog::new()
          .set_file_name("muse-switcher-backup.musebackup")
          .save_file()
        {
          fs::write(&path, serde_json::to_string_pretty(&env).unwrap()).map_err(|e| e.to_string())?;
          {
            let mut st = self.inner.lock().await;
            st.notice = Some(format!("Exported {} accounts (encrypted)", env.summary.account_count));
          }
          self.emit_snapshot(app).await;
          return Ok(json!({
            "savedPath": path.to_string_lossy(),
            "accountCount": env.summary.account_count,
            "cookieAccountCount": env.summary.cookie_account_count
          }));
        }
        Ok(json!({ "savedPath": Value::Null, "accountCount": env.summary.account_count, "cookieAccountCount": env.summary.cookie_account_count }))
      }

      "importEncryptedBackup" => {
        let pass = arg0.as_str().unwrap_or("");
        if let Some(path) = rfd::FileDialog::new().pick_file() {
          let raw = fs::read(&path).map_err(|e| e.to_string())?;
          let payload = decrypt_backup_envelope(&raw, pass)?;
          let summary = self.merge_backup_payload(app, payload).await;
          let snap = self.persist_and_emit(app).await;
          return Ok(json!({ "snapshot": snap, "summary": summary }));
        }
        let snap = self.emit_snapshot(app).await;
        Ok(json!({ "snapshot": snap, "summary": Value::Null }))
      }

      "importLegacyChromeExport" => {
        if let Some(path) = rfd::FileDialog::new().add_filter("JSON", &["json"]).pick_file() {
          let raw = fs::read_to_string(&path).map_err(|e| e.to_string())?;
          let accounts = parse_legacy_chrome_export(&raw)?;
          let count = accounts.len();
          {
            let mut st = self.inner.lock().await;
            for item in accounts {
              let (exp, sess) = summarize_cookie_expiry(&item.cookies);
              st.store.accounts.push(MuseAccountRecord {
                id: uuid::Uuid::new_v4().to_string(),
                alias: item.alias,
                email: extract_email_hint_from_cookies(&item.cookies),
                display_name: None,
                note: item.note,
                created_at_ms: item.saved_at,
                auto_alias: false,
                proxy_url: None,
                timezone: None,
                avatar_url: None,
                quota_text: None,
                quota_percent: None,
                quota_detail: None,
                auth_state: if item.cookies.is_empty() { "unknown".into() } else { "authenticated".into() },
                cookie_expires_at_ms: exp,
                cookie_session_only: sess,
                last_synced_at_ms: None,
                pinned: false,
                tags: vec![],
                email_locked: false,
                auto_approve: false,
                auto_approve_mode: "off".into(),
              });
            }
            if st.active_account_id.is_none() {
              st.active_account_id = st.store.accounts.first().map(|a| a.id.clone());
            }
            st.notice = Some(format!("Imported {count} legacy accounts"));
          }
          let snap = self.persist_and_emit(app).await;
          return Ok(json!({ "snapshot": snap, "imported": count }));
        }
        let snap = self.emit_snapshot(app).await;
        Ok(json!({ "snapshot": snap, "imported": 0 }))
      }

      "testWebDav" => {
        let cfg: WebDavConfig = serde_json::from_value(arg0).map_err(|_| "Invalid WebDAV configuration")?;
        {
          let mut st = self.inner.lock().await;
          st.store.settings.webdav = cfg.clone();
          save_store_atomic(&st.store, &st.store_path);
        }
        Ok(serde_json::to_value(test_webdav_connection(&cfg).await?).unwrap())
      }

      "pushWebDav" => {
        let cfg: WebDavConfig = serde_json::from_value(arg0).map_err(|_| "Invalid WebDAV configuration")?;
        let pass = arg1.as_str().unwrap_or("");
        {
          let mut st = self.inner.lock().await;
          st.store.settings.webdav = cfg.clone();
          save_store_atomic(&st.store, &st.store_path);
        }
        let payload = self.build_backup_payload().await;
        let res = push_encrypted_webdav(&cfg, &payload, pass).await?;
        {
          let mut st = self.inner.lock().await;
          st.notice = Some(format!("Uploaded {} accounts to WebDAV (encrypted)", res.account_count));
        }
        self.emit_snapshot(app).await;
        Ok(serde_json::to_value(res).unwrap())
      }

      "pullWebDav" => {
        let cfg: WebDavConfig = serde_json::from_value(arg0).map_err(|_| "Invalid WebDAV configuration")?;
        let pass = arg1.as_str().unwrap_or("");
        {
          let mut st = self.inner.lock().await;
          st.store.settings.webdav = cfg.clone();
          save_store_atomic(&st.store, &st.store_path);
        }
        let payload = pull_encrypted_webdav(&cfg, pass).await?;
        let summary = self.merge_backup_payload(app, payload).await;
        let snap = self.persist_and_emit(app).await;
        Ok(json!({ "snapshot": snap, "summary": summary }))
      }

      _ => Err(format!("Unknown method: {method}")),
    }
  }

  async fn active_muse_webview(&self, app: &AppHandle) -> Option<tauri::Webview> {
    let label = {
      let st = self.inner.lock().await;
      let id = st.active_account_id.as_ref()?;
      st.warm_pool.get(id)?.webview_label.clone()
    };
    app.get_webview(&label)
  }

  async fn inject_cookies_via_js(&self, app: &AppHandle, account_id: &str, cookies: &[CookieSpec]) {
    let label = {
      let st = self.inner.lock().await;
      match st.warm_pool.get(account_id) {
        Some(e) => e.webview_label.clone(),
        None => return,
      }
    };
    if let Some(wv) = app.get_webview(&label) {
      let mut stmts = String::new();
      for c in cookies {
        if !c.http_only && is_muse_allowed_cookie_domain(&c.domain) {
          let line = format!("{}={}; path={}; secure", c.name, c.value, c.path);
          if let Ok(js_str) = serde_json::to_string(&line) {
            stmts.push_str(&format!("try{{document.cookie={js_str};}}catch(_){{}}"));
          }
        }
      }
      if !stmts.is_empty() {
        let _ = wv.eval(&format!("(() => {{{stmts}}})();"));
      }
    }
  }

  fn pick_best_quota_locked(&self, st: &InnerState, excluding: Option<&str>) -> Option<String> {
    let mut cands: Vec<(MuseAccountRecord, AccountQuotaEval)> = st
      .store
      .accounts
      .iter()
      .filter(|a| {
        Some(a.id.as_str()) != excluding
          && a.auth_state != "logged_out"
          && !st.account_errors.contains_key(&a.id)
      })
      .map(|a| (a.clone(), evaluate_account_quota(a)))
      .collect();
    cands.sort_by_key(|(_, e)| (e.tier, e.effective_used_percent));
    cands.first().map(|(a, _)| a.id.clone())
  }

  async fn build_backup_payload(&self) -> BackupPayload {
    let st = self.inner.lock().await;
    // Auto-approve is a local per-device opt-in: never carried by a
    // backup/sync payload.
    let mut accounts = st.store.accounts.clone();
    for acc in &mut accounts {
      acc.set_auto_approve_mode("off");
    }
    BackupPayload {
      version: 1,
      exported_at_ms: now_ms(),
      accounts,
      account_cookies: HashMap::new(),
      group_chats: st.store.group_chats.clone(),
      external_agents: st.store.external_agents.clone(),
      skills: st.store.skills.clone(),
      plugins: st.store.plugins.clone(),
      site_adapter_overrides: st.store.site_adapter_overrides.clone(),
    }
  }

  async fn merge_backup_payload(&self, app: &AppHandle, payload: BackupPayload) -> SyncImportSummary {
    let mut s = SyncImportSummary {
      added_accounts: 0,
      updated_accounts: 0,
      imported_cookie_accounts: 0,
      merged_groups: 0,
      merged_external_agents: 0,
      merged_skills: 0,
      merged_plugins: 0,
    };
    {
      let mut st = self.inner.lock().await;
      for acc in payload.accounts {
        if let Some(ex) = st.store.accounts.iter_mut().find(|a| a.id == acc.id) {
          if ex.email.is_none() { ex.email = acc.email; }
          if ex.proxy_url.is_none() { ex.proxy_url = acc.proxy_url; }
          if ex.timezone.is_none() { ex.timezone = acc.timezone; }
          s.updated_accounts += 1;
        } else {
          let mut incoming = acc;
          incoming.set_auto_approve_mode("off");
          st.store.accounts.push(incoming);
          s.added_accounts += 1;
        }
      }
      for e in payload.external_agents {
        if !st.store.external_agents.iter().any(|x| x.id == e.id) {
          st.store.external_agents.push(e);
          s.merged_external_agents += 1;
        }
      }
      for g in payload.group_chats {
        if !st.store.group_chats.iter().any(|x| x.id == g.id) {
          st.store.group_chats.push(g);
          s.merged_groups += 1;
        }
      }
      for sk in payload.skills {
        if !st.store.skills.iter().any(|x| x.slug == sk.slug) {
          st.store.skills.push(sk);
          s.merged_skills += 1;
        }
      }
      for pl in payload.plugins {
        if !pl.builtin && !st.store.plugins.iter().any(|x| x.id == pl.id) {
          st.store.plugins.push(pl);
          s.merged_plugins += 1;
        }
      }
      st.store.plugins = ensure_builtin_plugins(st.store.plugins.clone());
      if st.active_account_id.is_none() {
        st.active_account_id = st.store.accounts.first().map(|a| a.id.clone());
      }
    }
    self.sync_plugins_to_all(app).await;
    s
  }

  // ---- Group Chat Engine ----
  fn eligible_members_locked(st: &InnerState, group: &GroupChatRecord) -> Vec<EligibleMember> {
    let mut out = Vec::new();
    for m in &group.members {
      if m.kind == "muse" {
        if let Some(acc) = st.store.accounts.iter().find(|a| a.id == m.id) {
          if acc.auth_state != "logged_out" && !st.account_errors.contains_key(&acc.id) {
            out.push(EligibleMember {
              key: m.clone(),
              alias: acc.short_name(),
            });
          }
        }
      } else if let Some(ext) = st.store.external_agents.iter().find(|e| e.id == m.id) {
        out.push(EligibleMember {
          key: m.clone(),
          alias: ext.name.clone(),
        });
      }
    }
    out
  }

  fn pick_auto_channel_locked(
    st: &InnerState,
    group: &GroupChatRecord,
    channel: &str,
    eligible: &[EligibleMember],
    excluded: &[MemberKey],
  ) -> Result<EligibleMember, String> {
    let now = now_ms();
    let mut usable: Vec<(EligibleMember, bool, bool, AccountQuotaEval, i64)> = Vec::new();
    for m in eligible.iter().filter(|m| m.key.kind == channel && !excluded.contains(&m.key)) {
      let ev = if m.key.kind == "muse" {
        let Some(acc) = st.store.accounts.iter().find(|a| a.id == m.key.id) else { continue };
        evaluate_account_quota(acc)
      } else {
        AccountQuotaEval { depleted: false, sticky_ok: true, tier: 3, effective_used_percent: 50 }
      };
      if ev.depleted { continue; }
      let k = m.key.key_id();
      usable.push((
        m.clone(),
        st.cooldown_until_ms.get(&k).copied().unwrap_or(0) > now,
        st.busy_members.contains(&k),
        ev,
        st.last_assigned_ms.get(&k).copied().unwrap_or(0),
      ));
    }
    if usable.is_empty() {
      return Err(format!("No available members in channel \"{channel}\""));
    }
    let sticky_k = format!("{}:{channel}", group.id);
    if let Some(sk) = st.sticky_channel_account.get(&sticky_k) {
      if let Some(hit) = usable.iter().find(|u| &u.0.key == sk && !u.1 && !u.2 && u.3.sticky_ok) {
        return Ok(hit.0.clone());
      }
    }
    usable.sort_by_key(|u| (u.1, u.2, u.3.tier, u.3.effective_used_percent, u.4));
    Ok(usable[0].0.clone())
  }

  async fn send_group_message(
    self: &Arc<Self>,
    app: &AppHandle,
    group_id: String,
    content: String,
    target_members: Option<Vec<MemberKey>>,
    auto_channels: Option<Vec<String>>,
    split_by_mention: bool,
  ) -> Result<ManagerSnapshot, String> {
    let (snap, _jobs) = self
      .send_group_message_jobs(
        app,
        group_id,
        content,
        target_members,
        auto_channels,
        split_by_mention,
        false,
        None,
        None,
      )
      .await?;
    Ok(snap)
  }

  #[allow(clippy::too_many_arguments)]
  async fn send_group_message_jobs(
    self: &Arc<Self>,
    app: &AppHandle,
    group_id: String,
    content: String,
    target_members: Option<Vec<MemberKey>>,
    auto_channels: Option<Vec<String>>,
    split_by_mention: bool,
    // When true (Discord role/bot mentions resolved by ID), explicit
    // targets are authoritative: "@alias" text in the content is never
    // re-parsed for routing, so email aliases cannot mis-route.
    authoritative_targets: bool,
    // Pre-split per-member contents (Discord markup split), if any.
    pre_split: Option<Vec<(MemberKey, String)>>,
    // One-off Collaboration mode override (/parallel /review /a2a).
    workflow_override: Option<String>,
  ) -> Result<(ManagerSnapshot, Vec<(EligibleMember, String)>), String> {
    if content.is_empty() {
      return Err("Message cannot be empty".into());
    }
    let (workflow_mode, jobs) = {
      let mut st = self.inner.lock().await;
      let g_idx = st.store.group_chats.iter().position(|g| g.id == group_id).ok_or("Group chat not found")?;
      let mut g_clone = st.store.group_chats[g_idx].clone();
      if let Some(mode) = &workflow_override {
        g_clone.workflow_mode = mode.clone();
      }
      let eligible = Self::eligible_members_locked(&st, &g_clone);
      if eligible.is_empty() {
        return Err("This group chat has no available online members".into());
      }
      let parsed = parse_at_mentions(&content, &eligible);
      let authoritative = authoritative_targets
        && target_members.as_ref().is_some_and(|t| !t.is_empty());
      let mut dispatch_list: Vec<(EligibleMember, Option<String>)> = Vec::new();
      if authoritative {
        for k in target_members.clone().unwrap_or_default() {
          if let Some(hit) = eligible.iter().find(|m| m.key == k) {
            if !dispatch_list.iter().any(|(d, _)| d.key == k) {
              dispatch_list.push((hit.clone(), None));
            }
          }
        }
        if dispatch_list.is_empty() {
          dispatch_list = eligible.iter().cloned().map(|m| (m, None)).collect();
        }
      } else if parsed.mention_all {
        dispatch_list = eligible.iter().cloned().map(|m| (m, None)).collect();
      } else {
        let explicit = if !parsed.keys.is_empty() { parsed.keys } else { target_members.unwrap_or_default() };
        for k in explicit {
          if let Some(hit) = eligible.iter().find(|m| m.key == k) {
            if !dispatch_list.iter().any(|(d, _)| d.key == k) {
              dispatch_list.push((hit.clone(), None));
            }
          }
        }
        let mut all_ch = auto_channels.unwrap_or_default();
        for ch in parsed.channels {
          if !all_ch.contains(&ch) { all_ch.push(ch); }
        }
        for ch in all_ch {
          if !dispatch_list.iter().any(|(d, _)| d.key.kind == ch) {
            let excl: Vec<MemberKey> = dispatch_list.iter().map(|(d, _)| d.key.clone()).collect();
            let picked = Self::pick_auto_channel_locked(&st, &g_clone, &ch, &eligible, &excl)?;
            st.last_assigned_ms.insert(picked.key.key_id(), now_ms());
            dispatch_list.push((picked, Some(ch)));
          }
        }
        if dispatch_list.is_empty() {
          dispatch_list = eligible.iter().cloned().map(|m| (m, None)).collect();
        }
      }

      let ts = now_ms();
      let targets: Vec<MemberKey> = dispatch_list.iter().map(|(m, _)| m.key.clone()).collect();
      st.store.group_chats[g_idx].messages.push(GroupChatMessage {
        id: uuid::Uuid::new_v4().to_string(),
        role: "user".into(),
        sender: None,
        sender_name: "Me".into(),
        content: content.clone(),
        images: Vec::new(),
        created_at_ms: ts,
        status: "done".into(),
        targets,
        error: None,
        stage_label: None,
        hop_depth: 0,
        auto_routed_channel: None,
      });

      // Split tasks by mention (normal/parallel mode only; review and A2A
      // keep their existing whole-message behavior). Falls back to the
      // whole message when parsing is ambiguous or auto-routing is involved.
      let split_contents: Vec<(MemberKey, String)> =
        if let Some(parts) = pre_split.filter(|parts| {
          !parts.is_empty()
            && dispatch_list
              .iter()
              .all(|(m, ch)| ch.is_none() && parts.iter().any(|(k, _)| *k == m.key))
        }) {
          parts
        } else if split_by_mention && g_clone.workflow_mode == "parallel" {
          match split_mention_tasks(&content, &eligible) {
            Some(parts)
              if dispatch_list.iter().all(|(m, ch)| {
                ch.is_none() && parts.iter().any(|(k, _)| *k == m.key)
              }) =>
            {
              parts
            }
            _ => Vec::new(),
          }
        } else {
          Vec::new()
        };

      let total = dispatch_list.len();
      let mut jobs: Vec<(EligibleMember, String, Option<String>, String)> = Vec::new();
      for (idx, (m, auto_ch)) in dispatch_list.into_iter().enumerate() {
        let stage = if g_clone.workflow_mode == "review" && total >= 2 {
          if idx == 0 { Some("Draft proposal".into()) }
          else if idx == total - 1 && total >= 3 { Some("Final synthesis".into()) }
          else { Some("Cross-review".into()) }
        } else {
          None
        };
        let mid = uuid::Uuid::new_v4().to_string();
        st.store.group_chats[g_idx].messages.push(GroupChatMessage {
          id: mid.clone(),
          role: "assistant".into(),
          sender: Some(m.key.clone()),
          sender_name: m.alias.clone(),
          content: String::new(),
          images: Vec::new(),
          created_at_ms: ts + (idx as i64) + 1,
          status: "queued".into(),
          targets: vec![],
          error: None,
          stage_label: stage,
          hop_depth: 0,
          auto_routed_channel: auto_ch.clone(),
        });
        let member_content = split_contents
          .iter()
          .find(|(k, _)| *k == m.key)
          .map(|(_, c)| c.clone())
          .unwrap_or_else(|| content.clone());
        jobs.push((m, mid, auto_ch, member_content));
      }
      (g_clone.workflow_mode, jobs)
    };
    let snap = self.persist_and_emit(app).await;
    let job_refs: Vec<(EligibleMember, String)> =
      jobs.iter().map(|(m, mid, _, _)| (m.clone(), mid.clone())).collect();

    let mgr = Arc::clone(self);
    let app_c = app.clone();
    if workflow_mode == "review" && jobs.len() >= 2 {
      tauri::async_runtime::spawn(async move {
        mgr.run_review_pipeline(&app_c, &group_id, &content, jobs, workflow_override.clone()).await;
      });
    } else {
      let workflow_override = workflow_override.clone();
      for (member, msg_id, auto_ch, member_content) in jobs {
        let m_c = Arc::clone(&mgr);
        let a_c = app_c.clone();
        let gid_c = group_id.clone();
        let raw_c = member_content;
        let wo_c = workflow_override.clone();
        tauri::async_runtime::spawn(async move {
          let _ = m_c
            .run_member_turn_with_failover(&a_c, &gid_c, member, &msg_id, &raw_c, None, 0, auto_ch, wo_c)
            .await;
        });
      }
    }
    Ok((snap, job_refs))
  }

  async fn retry_group_message(
    self: &Arc<Self>,
    app: &AppHandle,
    group_id: String,
    message_id: String,
  ) -> Result<ManagerSnapshot, String> {
    let (member, raw_content, auto_ch) = {
      let mut st = self.inner.lock().await;
      let g_idx = st.store.group_chats.iter().position(|g| g.id == group_id).ok_or("Group chat not found")?;
      let m_idx = st.store.group_chats[g_idx]
        .messages
        .iter()
        .position(|m| m.id == message_id && m.role == "assistant")
        .ok_or("No message available to retry")?;
      let sender = st.store.group_chats[g_idx].messages[m_idx].sender.clone().ok_or("Missing sender")?;
      let alias = st.store.group_chats[g_idx].messages[m_idx].sender_name.clone();
      let auto_ch = st.store.group_chats[g_idx].messages[m_idx].auto_routed_channel.clone();
      let user_content = st.store.group_chats[g_idx].messages[..m_idx]
        .iter()
        .rev()
        .find(|m| m.role == "user")
        .map(|m| m.content.clone())
        .unwrap_or_default();
      if user_content.is_empty() {
        return Err("Missing original question".into());
      }
      st.store.group_chats[g_idx].messages[m_idx].status = "queued".into();
      st.store.group_chats[g_idx].messages[m_idx].content.clear();
      st.store.group_chats[g_idx].messages[m_idx].error = None;
      (EligibleMember { key: sender, alias }, user_content, auto_ch)
    };
    let snap = self.persist_and_emit(app).await;
    let mgr = Arc::clone(self);
    let app_c = app.clone();
    tauri::async_runtime::spawn(async move {
      let _ = mgr
        .run_member_turn_with_failover(&app_c, &group_id, member, &message_id, &raw_content, None, 0, auto_ch, None)
        .await;
    });
    Ok(snap)
  }

  async fn update_msg(
    &self,
    app: &AppHandle,
    group_id: &str,
    msg_id: &str,
    status: Option<&str>,
    content: Option<String>,
    error: Option<Option<String>>,
    persist: bool,
  ) {
    {
      let mut st = self.inner.lock().await;
      if let Some(g) = st.store.group_chats.iter_mut().find(|g| g.id == group_id) {
        if let Some(m) = g.messages.iter_mut().find(|m| m.id == msg_id) {
          if let Some(s) = status { m.status = s.into(); }
          if let Some(c) = content { m.content = c; }
          if let Some(e) = error { m.error = e; }
        }
      }
    }
    if persist {
      self.persist_and_emit(app).await;
    } else {
      self.emit_snapshot(app).await;
    }
  }


  async fn set_msg_images(&self, app: &AppHandle, group_id: &str, msg_id: &str, images: Vec<String>) {
    if images.is_empty() {
      return;
    }
    {
      let mut st = self.inner.lock().await;
      if let Some(g) = st.store.group_chats.iter_mut().find(|g| g.id == group_id) {
        if let Some(m) = g.messages.iter_mut().find(|m| m.id == msg_id) {
          m.images = images;
        }
      }
    }
    self.persist_and_emit(app).await;
  }

  /// Save a data:image/...;base64,... URL under bridge-images/.
  async fn save_data_url_image(&self, msg_id: &str, idx: usize, data_url: &str) -> Option<PathBuf> {
    use base64::Engine;
    let (meta, b64) = data_url.split_once(',')?;
    if !meta.starts_with("data:image/") || !meta.contains("base64") {
      return None;
    }
    let ext = if meta.contains("png") {
      "png"
    } else if meta.contains("gif") {
      "gif"
    } else if meta.contains("webp") {
      "webp"
    } else {
      "jpg"
    };
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64.trim()).ok()?;
    if bytes.is_empty() || bytes.len() > 10 * 1024 * 1024 {
      return None;
    }
    let dir = {
      let st = self.inner.lock().await;
      st.user_data_dir.join("bridge-images")
    };
    let _ = tokio::fs::create_dir_all(&dir).await;
    let dest = dir.join(format!("{msg_id}-{idx}.{ext}"));
    tokio::fs::write(&dest, &bytes).await.ok()?;
    Some(dest)
  }

  fn looks_like_image_file(path: &PathBuf) -> bool {
    let Ok(bytes) = std::fs::read(path) else { return false };
    if bytes.len() < 12 || bytes.len() > 25 * 1024 * 1024 {
      return false;
    }
    bytes.starts_with(&[0xFF, 0xD8, 0xFF]) // jpeg
      || bytes.starts_with(b"\x89PNG")
      || bytes.starts_with(b"GIF8")
      || (&bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
      || bytes.starts_with(b"BM")
  }

  /// Fetch an image URL inside the member's logged-in webview
  /// (session cookies) and save it locally. Used when a direct
  /// download fails because the URL needs auth.
  async fn fetch_image_via_webview(
    &self,
    app: &AppHandle,
    member: &EligibleMember,
    msg_id: &str,
    idx: usize,
    url: &str,
  ) -> Option<PathBuf> {
    if member.key.kind != "muse" {
      return None;
    }
    let label = {
      let st = self.inner.lock().await;
      st.warm_pool.get(&member.key.id).map(|e| e.webview_label.clone())?
    };
    let wv = app.get_webview(&label)?;
    let url_json = serde_json::to_string(url).ok()?;
    let start_js = format!(
      "(()=>{{window.__museBridgeImages=window.__museBridgeImages||{{}};const u={url_json};if(!window.__museBridgeImages[u]){{window.__museBridgeImages[u]={{status:'pending'}};fetch(u,{{credentials:'include'}}).then(r=>{{if(!r.ok)throw new Error('http '+r.status);return r.blob();}}).then(b=>{{if(!b||b.size===0||b.size>8388608){{window.__museBridgeImages[u]={{status:'error'}};return;}}const rd=new FileReader();rd.onload=()=>{{window.__museBridgeImages[u]={{status:'done',data:String(rd.result||'')}};}};rd.onerror=()=>{{window.__museBridgeImages[u]={{status:'error'}};}};rd.readAsDataURL(b);}}).catch(()=>{{window.__museBridgeImages[u]={{status:'error'}};}});}}return JSON.stringify({{ok:true}});}})()"
    );
    let _ = Self::eval_json(&wv, &start_js).await?;
    let poll_js = format!(
      "JSON.stringify((window.__museBridgeImages&&window.__museBridgeImages[{url_json}])||{{status:'missing'}})"
    );
    for _ in 0..16 {
      tokio::time::sleep(Duration::from_millis(500)).await;
      let Some(v) = Self::eval_json(&wv, &poll_js).await else { continue };
      match v.get("status").and_then(|x| x.as_str()).unwrap_or("") {
        "done" => {
          let data = v.get("data").and_then(|x| x.as_str()).unwrap_or("");
          return self.save_data_url_image(msg_id, idx, data).await;
        }
        "error" => return None,
        _ => {}
      }
    }
    None
  }

  /// Turn reply image refs (local paths, data URLs, http URLs,
  /// sandbox:// links) into local files bridges can upload.
  async fn materialize_reply_images(
    &self,
    app: &AppHandle,
    member: &EligibleMember,
    msg_id: &str,
    refs: &[String],
  ) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for (idx, r) in refs.iter().take(5).enumerate() {
      let path = PathBuf::from(r);
      if path.exists() && Self::looks_like_image_file(&path) {
        out.push(path);
        continue;
      }
      if r.starts_with("data:image/") {
        if let Some(p) = self.save_data_url_image(msg_id, idx, r).await {
          out.push(p);
        }
        continue;
      }
      if r.starts_with("http://") || r.starts_with("https://") {
        let dir = {
          let st = self.inner.lock().await;
          st.user_data_dir.join("bridge-images")
        };
        let _ = tokio::fs::create_dir_all(&dir).await;
        let dest = dir.join(format!("{msg_id}-{idx}.img"));
        let direct = discord::download_attachment(r, &dest).await.ok()
          .filter(|p| Self::looks_like_image_file(p));
        if let Some(p) = direct {
          out.push(p);
          continue;
        }
        let _ = tokio::fs::remove_file(&dest).await;
        if let Some(p) = self.fetch_image_via_webview(app, member, msg_id, idx, r).await {
          out.push(p);
        }
        continue;
      }
      // sandbox:// and other schemes: only the webview might resolve
      // them; try, but do not fail the reply if it cannot.
      if let Some(p) = self.fetch_image_via_webview(app, member, msg_id, idx, r).await {
        out.push(p);
      }
    }
    out
  }

  async fn run_review_pipeline(
    self: &Arc<Self>,
    app: &AppHandle,
    group_id: &str,
    raw_content: &str,
    jobs: Vec<(EligibleMember, String, Option<String>, String)>,
    workflow_override: Option<String>,
  ) {
    let draft_job = &jobs[0];
    let draft_instr = build_review_stage_instruction("draft", "", &draft_job.0.alias, &[]);
    let Some((draft_m, draft_reply)) = self
      .run_member_turn_with_failover(
        app,
        group_id,
        draft_job.0.clone(),
        &draft_job.1,
        raw_content,
        Some(&draft_instr),
        0,
        draft_job.2.clone(),
        workflow_override.clone(),
      )
      .await
    else {
      for rest in jobs.iter().skip(1) {
        self.update_msg(app, group_id, &rest.1, Some("error"), None, Some(Some("Draft failed; review skipped".into())), true).await;
      }
      return;
    };
    let has_synth = jobs.len() >= 3;
    let crit_slice = if has_synth { &jobs[1..jobs.len() - 1] } else { &jobs[1..] };
    let crit_instr = build_review_stage_instruction("critique", &draft_reply, &draft_m.alias, &[]);
    let mut critiques = Vec::new();
    for cj in crit_slice {
      if let Some((cm, cr)) = self
        .run_member_turn_with_failover(app, group_id, cj.0.clone(), &cj.1, raw_content, Some(&crit_instr), 0, cj.2.clone(), workflow_override.clone())
        .await
      {
        critiques.push((cm.alias, cr));
      }
    }
    if has_synth {
      if let Some(synth_job) = jobs.last() {
        let synth_instr = build_review_stage_instruction("synthesis", &draft_reply, &draft_m.alias, &critiques);
        let _ = self
          .run_member_turn_with_failover(app, group_id, synth_job.0.clone(), &synth_job.1, raw_content, Some(&synth_instr), 0, synth_job.2.clone(), workflow_override.clone())
          .await;
      }
    }
  }

  #[allow(clippy::too_many_arguments)]
  async fn run_member_turn_with_failover(
    self: &Arc<Self>,
    app: &AppHandle,
    group_id: &str,
    member: EligibleMember,
    msg_id: &str,
    raw_content: &str,
    stage_instr: Option<&str>,
    hop_depth: i32,
    auto_ch: Option<String>,
    workflow_override: Option<String>,
  ) -> Option<(EligibleMember, String)> {
    if let Some(reply) = self
      .run_single_member_turn(app, group_id, &member, msg_id, raw_content, stage_instr, hop_depth, workflow_override.clone())
      .await
    {
      let mut st = self.inner.lock().await;
      st.sticky_channel_account.insert(format!("{group_id}:{}", member.key.kind), member.key.clone());
      st.cooldown_until_ms.remove(&member.key.key_id());
      return Some((member, reply));
    }
    {
      let mut st = self.inner.lock().await;
      st.cooldown_until_ms.insert(member.key.key_id(), now_ms() + AUTO_ROUTE_COOLDOWN_MS);
    }
    let ch = auto_ch?;
    let next_m = {
      let mut st = self.inner.lock().await;
      let g = st.store.group_chats.iter().find(|g| g.id == group_id)?.clone();
      let eligible = Self::eligible_members_locked(&st, &g);
      let picked = Self::pick_auto_channel_locked(&st, &g, &ch, &eligible, &[member.key.clone()]).ok()?;
      st.last_assigned_ms.insert(picked.key.key_id(), now_ms());
      if let Some(gr) = st.store.group_chats.iter_mut().find(|g| g.id == group_id) {
        if let Some(m) = gr.messages.iter_mut().find(|m| m.id == msg_id) {
          m.sender = Some(picked.key.clone());
          m.sender_name = picked.alias.clone();
          m.status = "queued".into();
          m.content.clear();
          m.error = None;
        }
      }
      picked
    };
    self.persist_and_emit(app).await;
    if let Some(reply2) = self
      .run_single_member_turn(app, group_id, &next_m, msg_id, raw_content, stage_instr, hop_depth, workflow_override.clone())
      .await
    {
      return Some((next_m, reply2));
    }
    None
  }

  #[allow(clippy::too_many_arguments)]
  async fn run_single_member_turn(
    self: &Arc<Self>,
    app: &AppHandle,
    group_id: &str,
    member: &EligibleMember,
    msg_id: &str,
    raw_content: &str,
    stage_instr: Option<&str>,
    hop_depth: i32,
    workflow_override: Option<String>,
  ) -> Option<String> {
    let busy_key = member.key.key_id();
    {
      let mut st = self.inner.lock().await;
      *st.in_flight_group_counts.entry(busy_key.clone()).or_insert(0) += 1;
      st.busy_members.insert(busy_key.clone());
    }
    loop {
      let acquired = {
        let mut st = self.inner.lock().await;
        if !st.active_member_turns.contains(&busy_key) {
          st.active_member_turns.insert(busy_key.clone());
          true
        } else {
          false
        }
      };
      if acquired { break; }
      tokio::time::sleep(Duration::from_millis(250)).await;
    }

    let result = self
      .execute_member_turn_inner(app, group_id, member, msg_id, raw_content, stage_instr, hop_depth, workflow_override)
      .await;

    {
      let mut st = self.inner.lock().await;
      st.active_member_turns.remove(&busy_key);
      if let Some(c) = st.in_flight_group_counts.get_mut(&busy_key) {
        *c = c.saturating_sub(1);
        if *c == 0 {
          st.in_flight_group_counts.remove(&busy_key);
          st.busy_members.remove(&busy_key);
        }
      }
      Self::apply_layout_locked(app, &mut st);
    }
    result
  }

  #[allow(clippy::too_many_arguments)]
  async fn execute_member_turn_inner(
    self: &Arc<Self>,
    app: &AppHandle,
    group_id: &str,
    member: &EligibleMember,
    msg_id: &str,
    raw_content: &str,
    stage_instr: Option<&str>,
    hop_depth: i32,
    workflow_override: Option<String>,
  ) -> Option<String> {
    let (prompts, fp, sync_key, ext_agent, adapter_overrides) = {
      let st = self.inner.lock().await;
      let mut g = st.store.group_chats.iter().find(|g| g.id == group_id)?.clone();
      if let Some(mode) = &workflow_override {
        g.workflow_mode = mode.clone();
      }
      let eligible = Self::eligible_members_locked(&st, &g);
      let role = g.member_roles.iter().find(|r| r.member == member.key).map(|r| r.role.as_str()).unwrap_or("");
      let skills_fp = g.shared_skills.iter().filter(|s| s.enabled).map(|s| s.name.as_str()).collect::<Vec<_>>().join(",");
      let fp = format!("{}|{skills_fp}|{role}", g.shared_context);
      let sync_key = format!("{group_id}|{}", member.key.key_id());
      let include_k = member.key.kind != "muse" || st.group_context_synced.get(&sync_key).map(String::as_str) != Some(fp.as_str());
      let prompts = build_group_member_prompt(&g, &member.key, &member.alias, &eligible, raw_content, stage_instr, include_k, hop_depth);
      let ext = st.store.external_agents.iter().find(|e| e.id == member.key.id).cloned();
      (prompts, fp, sync_key, ext, st.store.site_adapter_overrides.clone())
    };

    self.update_msg(app, group_id, msg_id, Some("sending"), None, Some(None), false).await;

    if member.key.kind == "api" || member.key.kind == "cli" {
      let Some(ext) = ext_agent else {
        self.update_msg(app, group_id, msg_id, Some("error"), None, Some(Some("The external member was deleted".into())), true).await;
        return None;
      };
      let res = if ext.kind == "openai_api" {
        execute_openai_api_turn(&ext, &prompts.system_prompt, &prompts.user_prompt, |_| {}).await
      } else {
        execute_local_cli_turn(&ext, &prompts.combined_web_prompt, |_| {}).await
      };
      match res {
        Ok(reply) => {
          let refs = extract_image_refs(&reply);
          self.set_msg_images(app, group_id, msg_id, refs).await;
          self.update_msg(app, group_id, msg_id, Some("done"), Some(reply.clone()), Some(None), true).await;
          return Some(reply);
        }
        Err(e) => {
          self.update_msg(app, group_id, msg_id, Some("error"), None, Some(Some(e)), true).await;
          return None;
        }
      }
    }

    let label = match self.ensure_account_view(app, &member.key.id, false).await {
      Ok(l) => l,
      Err(e) => {
        self.update_msg(app, group_id, msg_id, Some("error"), None, Some(Some(e)), true).await;
        return None;
      }
    };
    let Some(wv) = app.get_webview(&label) else { return None };
    let _ = wv.eval("window.__museSetBgSuspended && window.__museSetBgSuspended(false);");
    for _ in 0..40 {
      if self.inner.lock().await.warm_pool.get(&member.key.id).map(|e| e.ready).unwrap_or(false) {
        break;
      }
      tokio::time::sleep(Duration::from_millis(350)).await;
    }

    let _ = Self::eval_json(&wv, muse_scripts::WAKE_GROUP_WEBVIEW_JS).await;
    tokio::time::sleep(Duration::from_millis(380)).await;
    let host = wv.url().ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_else(|| "muse.ai".into());
    let adapter = resolve_adapter_for_host(&adapter_overrides, &host);
    let job_id = format!("job_{}", &uuid::Uuid::new_v4().to_string()[..8]);
    let send_js = muse_scripts::build_group_send_js(&adapter, &job_id, &prompts.combined_web_prompt);

    let mut send_obj = Value::Null;
    for attempt in 0..20 {
      if let Some(v) = Self::eval_json(&wv, &send_js).await {
        let ok = v.get("ok").and_then(|b| b.as_bool()).unwrap_or(false);
        let st = v.get("status").and_then(|s| s.as_str()).unwrap_or("error").to_string();
        send_obj = v;
        if ok || (st != "no_composer" && st != "retry_soon") || attempt == 19 {
          break;
        }
      }
      tokio::time::sleep(Duration::from_millis(500)).await;
    }

    if send_obj.get("ok").and_then(|b| b.as_bool()) != Some(true) {
      let st = send_obj.get("status").and_then(|s| s.as_str()).unwrap_or("error");
      let final_st = if st == "needs_auth" || st == "logged_out" { "needs_auth" } else { "error" };
      let err = send_obj.get("error").and_then(|s| s.as_str()).unwrap_or("Send failed").to_string();
      self.update_msg(app, group_id, msg_id, Some(final_st), None, Some(Some(err)), true).await;
      return None;
    }

    {
      self.inner.lock().await.group_context_synced.insert(sync_key, fp);
    }
    self.update_msg(app, group_id, msg_id, Some("streaming"), Some(String::new()), Some(None), false).await;

    let poll_js = muse_scripts::build_group_poll_js(&adapter, &job_id, &member.alias);
    let mut last_real = String::new();
    let mut last_disp = String::new();
    for _ in 0..400 {
      tokio::time::sleep(Duration::from_millis(450)).await;
      if self.inner.lock().await.discord_stop_members.remove(&member.key.key_id()) {
        let _ = wv.eval("(()=>{const b=document.querySelector('button[aria-label*=\"Stop\" i],button[data-testid*=\"stop\" i]');if(b)b.click();return true})()");
        self.update_msg(app, group_id, msg_id, Some("error"), Some(last_real.clone()), Some(Some("Stopped from Discord (!stop)".into())), true).await;
        return None;
      }
      let Some(p) = Self::eval_json(&wv, &poll_js).await else { continue };
      let state = p.get("state").and_then(|s| s.as_str()).unwrap_or("streaming");
      let transient = p.get("transient").and_then(|b| b.as_bool()).unwrap_or(false);
      let txt = strip_ui_chrome(
        p.get("text").and_then(|s| s.as_str()).unwrap_or("").trim(),
      );
      if state == "streaming" {
        if !transient && !txt.is_empty() {
          last_real = txt.clone();
          if txt != last_disp {
            last_disp = txt.clone();
            self.update_msg(app, group_id, msg_id, Some("streaming"), Some(txt), None, false).await;
          }
        } else if transient && last_real.is_empty() && !txt.is_empty() && txt != last_disp {
          last_disp = txt.clone();
          self.update_msg(app, group_id, msg_id, Some("streaming"), Some(txt), None, false).await;
        }
      } else if state == "done" {
        let final_txt = if !txt.is_empty() { txt } else { last_real };
        // Inline images captured from the assistant DOM (data URLs /
        // URLs) plus any image refs in the text itself.
        let mut refs: Vec<String> = Vec::new();
        if let Some(arr) = p.get("images").and_then(|v| v.as_array()) {
          for item in arr {
            if let Some(u) = item.as_str() {
              if u.starts_with("data:image/") {
                if let Some(path) = self
                  .save_data_url_image(msg_id, refs.len(), u)
                  .await
                {
                  refs.push(path.to_string_lossy().to_string());
                }
              } else if !u.is_empty() && !refs.iter().any(|x| x == u) {
                refs.push(u.to_string());
              }
            }
          }
        }
        for r in extract_image_refs(&final_txt) {
          if !refs.iter().any(|x| x == &r) && refs.len() < 5 {
            refs.push(r);
          }
        }
        self.set_msg_images(app, group_id, msg_id, refs).await;
        self.update_msg(app, group_id, msg_id, Some("done"), Some(final_txt.clone()), Some(None), true).await;
        return Some(final_txt);
      } else {
        let final_st = if state == "needs_auth" { "needs_auth" } else { "error" };
        let err = p.get("error").and_then(|s| s.as_str()).unwrap_or("Reply error").to_string();
        self.update_msg(app, group_id, msg_id, Some(final_st), Some(last_real), Some(Some(err)), true).await;
        return None;
      }
    }
    if !last_real.is_empty() {
      self.update_msg(app, group_id, msg_id, Some("done"), Some(last_real.clone()), Some(None), true).await;
      return Some(last_real);
    }
    self.update_msg(app, group_id, msg_id, Some("error"), Some(String::new()), Some(Some("Timed out waiting for a reply".into())), true).await;
    None
  }

  pub async fn set_relay_state(&self, app: &AppHandle, next: RelayState) {
    {
      let mut st = self.inner.lock().await;
      st.relay_state = next;
    }
    self.emit_snapshot(app).await;
  }

  pub async fn update_relay_state<F>(&self, app: &AppHandle, f: F)
  where
    F: FnOnce(&mut RelayState),
  {
    {
      let mut st = self.inner.lock().await;
      f(&mut st.relay_state);
    }
    self.emit_snapshot(app).await;
  }

  pub async fn handle_relay_rpc(
    self: &Arc<Self>,
    app: &AppHandle,
    method: &str,
    params: Value,
  ) -> Result<Value, String> {
    match method {
      "relay.snapshot" => {
        let st = self.inner.lock().await;
        let acc_list: Vec<Value> = st
          .store
          .accounts
          .iter()
          .map(|acc| {
            json!({
              "id": acc.id,
              "alias": acc.alias,
              "email": acc.email,
              "avatarUrl": acc.avatar_url,
              "authState": acc.auth_state,
              "botState": st.account_bot_states.get(&acc.id).cloned().unwrap_or_else(|| "idle".into()),
              "quotaText": acc.quota_text,
              "quotaPercent": acc.quota_percent,
              "quotaDetail": acc.quota_detail,
              "pinned": acc.pinned,
              "tags": acc.tags,
              "warm": st.warm_pool.get(&acc.id).map(|w| w.ready).unwrap_or(false),
            })
          })
          .collect();
        let grp_list: Vec<Value> = st
          .store
          .group_chats
          .iter()
          .map(|g| {
            let members: Vec<Value> = g
              .members
              .iter()
              .map(|m| {
                let name = if m.kind == "muse" {
                  st.store.accounts.iter().find(|a| a.id == m.id).map(|a| a.alias.clone()).unwrap_or_else(|| "Muse".into())
                } else {
                  st.store.external_agents.iter().find(|e| e.id == m.id).map(|e| e.name.clone()).unwrap_or_else(|| m.id.clone())
                };
                json!({ "kind": m.kind, "id": m.id, "name": name })
              })
              .collect();
            let last_preview: String = g
              .messages
              .last()
              .map(|m| m.content.trim().chars().take(80).collect())
              .unwrap_or_default();
            json!({
              "id": g.id,
              "name": g.name,
              "workflowMode": g.workflow_mode,
              "members": members,
              "messageCount": g.messages.len(),
              "lastPreview": last_preview,
            })
          })
          .collect();
        let qp_list: Vec<Value> = st
          .store
          .quick_prompts
          .iter()
          .map(|qp| json!({ "id": qp.id, "label": qp.label, "content": qp.content }))
          .collect();
        let host_name = std::env::var("COMPUTERNAME")
          .or_else(|_| std::env::var("HOSTNAME"))
          .unwrap_or_else(|_| "Windows PC".into());
        Ok(json!({
          "hostName": host_name,
          "platform": "win32",
          "appVersion": st.update_state.current_version,
          "activeAccountId": st.active_account_id,
          "accounts": acc_list,
          "groups": grp_list,
          "quickPrompts": qp_list,
          "ts": now_ms(),
        }))
      }

      "relay.getChat" => {
        let acc_id = params.get("accountId").and_then(|v| v.as_str()).ok_or("Missing accountId")?;
        let label = self.ensure_account_view(app, acc_id, false).await?;
        for _ in 0..24 {
          let ready = self.inner.lock().await.warm_pool.get(acc_id).map(|e| e.ready).unwrap_or(false);
          if ready {
            break;
          }
          tokio::time::sleep(Duration::from_millis(250)).await;
        }
        let wv = app.get_webview(&label).ok_or("Account view unavailable")?;
        let _ = wv.eval(muse_scripts::WAKE_GROUP_WEBVIEW_JS);
        let mut obj = json!({});
        for attempt in 0..6 {
          obj = Self::eval_json(&wv, muse_scripts::RELAY_READ_CHAT_JS)
            .await
            .unwrap_or_else(|| json!({}));
          let has_msgs = obj.get("messages").and_then(|v| v.as_array()).map(|a| !a.is_empty()).unwrap_or(false);
          let has_comp = obj.get("hasComposer").and_then(|v| v.as_bool()).unwrap_or(false);
          let body_len = obj.get("bodyLen").and_then(|v| v.as_u64()).unwrap_or(0);
          if has_msgs || (has_comp && body_len >= 80 && attempt >= 2) {
            break;
          }
          if attempt < 5 {
            tokio::time::sleep(Duration::from_millis(450)).await;
          }
        }
        let bot_state = self
          .inner
          .lock()
          .await
          .account_bot_states
          .get(acc_id)
          .cloned()
          .unwrap_or_else(|| "idle".into());
        let url_str = wv.url().ok().map(|u| u.to_string()).unwrap_or_else(|| "https://muse.ai/".into());
        Ok(json!({
          "accountId": acc_id,
          "title": obj.get("title").and_then(|v| v.as_str()).unwrap_or("Muse"),
          "url": obj.get("url").and_then(|v| v.as_str()).unwrap_or(&url_str),
          "isGenerating": obj.get("isGenerating").and_then(|v| v.as_bool()).unwrap_or(bot_state == "working"),
          "hasPendingApproval": obj.get("hasPendingApproval").and_then(|v| v.as_bool()).unwrap_or(bot_state == "needs_auth"),
          "messages": obj.get("messages").cloned().unwrap_or_else(|| json!([])),
        }))
      }

      "relay.loadEarlierChat" => {
        let acc_id = params.get("accountId").and_then(|v| v.as_str()).ok_or("Missing accountId")?;
        let label = self.ensure_account_view(app, acc_id, false).await?;
        let wv = app.get_webview(&label).ok_or("Account view unavailable")?;
        let _ = wv.eval(muse_scripts::WAKE_GROUP_WEBVIEW_JS);
        let _ = Self::eval_json(&wv, muse_scripts::RELAY_SCROLL_EARLIER_JS).await;
        tokio::time::sleep(Duration::from_millis(700)).await;
        let obj = Self::eval_json(&wv, muse_scripts::RELAY_READ_CHAT_JS)
          .await
          .unwrap_or_else(|| json!({}));
        let bot_state = self
          .inner
          .lock()
          .await
          .account_bot_states
          .get(acc_id)
          .cloned()
          .unwrap_or_else(|| "idle".into());
        let url_str = wv.url().ok().map(|u| u.to_string()).unwrap_or_else(|| "https://muse.ai/".into());
        Ok(json!({
          "accountId": acc_id,
          "title": obj.get("title").and_then(|v| v.as_str()).unwrap_or("Muse"),
          "url": obj.get("url").and_then(|v| v.as_str()).unwrap_or(&url_str),
          "isGenerating": obj.get("isGenerating").and_then(|v| v.as_bool()).unwrap_or(bot_state == "working"),
          "hasPendingApproval": obj.get("hasPendingApproval").and_then(|v| v.as_bool()).unwrap_or(bot_state == "needs_auth"),
          "messages": obj.get("messages").cloned().unwrap_or_else(|| json!([])),
        }))
      }

      "relay.sendChat" => {
        let acc_id = params.get("accountId").and_then(|v| v.as_str()).ok_or("Missing accountId")?;
        let text = params.get("text").and_then(|v| v.as_str()).unwrap_or("").trim();
        if text.is_empty() {
          return Err("Message cannot be empty".into());
        }
        let label = self.ensure_account_view(app, acc_id, false).await?;
        let wv = app.get_webview(&label).ok_or("Account view unavailable")?;
        let _ = wv.eval(muse_scripts::WAKE_GROUP_WEBVIEW_JS);
        let overrides = self.inner.lock().await.store.site_adapter_overrides.clone();
        let host = wv.url().ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_else(|| "muse.ai".into());
        let adapter = resolve_adapter_for_host(&overrides, &host);
        let job_id = format!("relay_{}", &uuid::Uuid::new_v4().to_string()[..8]);
        let send_js = muse_scripts::build_group_send_js(&adapter, &job_id, text);
        let mut ok_sent = false;
        let mut last_err = "Send failed — make sure the account is signed in and the page has finished loading".to_string();
        for attempt in 0..8 {
          if let Some(v) = Self::eval_json(&wv, &send_js).await {
            if v.get("ok").and_then(|b| b.as_bool()) == Some(true) {
              ok_sent = true;
              break;
            }
            let st = v.get("status").and_then(|s| s.as_str()).unwrap_or("");
            if let Some(e) = v.get("error").and_then(|s| s.as_str()) {
              last_err = e.to_string();
            }
            if st != "no_composer" && st != "retry_soon" {
              break;
            }
          }
          if attempt < 7 {
            tokio::time::sleep(Duration::from_millis(450)).await;
          }
        }
        if !ok_sent {
          return Err(last_err);
        }
        {
          self.inner.lock().await.account_bot_states.insert(acc_id.to_string(), "working".into());
        }
        self.emit_snapshot(app).await;
        Ok(json!({ "sent": true, "accountId": acc_id }))
      }

      "relay.newChat" => {
        let acc_id = params.get("accountId").and_then(|v| v.as_str()).ok_or("Missing accountId")?;
        let label = self.ensure_account_view(app, acc_id, false).await?;
        if let Some(wv) = app.get_webview(&label) {
          let _ = wv.navigate(Url::parse("https://muse.ai/").unwrap());
        }
        Ok(json!({ "ok": true }))
      }

      "relay.listThreads" => {
        let acc_id = params.get("accountId").and_then(|v| v.as_str()).ok_or("Missing accountId")?;
        let label = self.ensure_account_view(app, acc_id, false).await?;
        let wv = app.get_webview(&label).ok_or("Account view unavailable")?;
        let mut obj = Self::eval_json(&wv, muse_scripts::RELAY_LIST_THREADS_JS)
          .await
          .unwrap_or_else(|| json!({}));
        let need_open = obj
          .get("threads")
          .and_then(|v| v.as_array())
          .map(|a| a.is_empty() || (a.len() == 1 && a[0].get("isSideChat").and_then(|b| b.as_bool()) != Some(true)))
          .unwrap_or(true);
        if need_open {
          if let Some(op) = Self::eval_json(&wv, muse_scripts::RELAY_OPEN_SIDE_CHATS_JS).await {
            if op.get("clicked").and_then(|v| v.as_bool()) == Some(true) {
              tokio::time::sleep(Duration::from_millis(550)).await;
              if let Some(o2) = Self::eval_json(&wv, muse_scripts::RELAY_LIST_THREADS_JS).await {
                obj = o2;
              }
              if obj.get("threads").and_then(|v| v.as_array()).map(|a| a.is_empty()).unwrap_or(true) {
                tokio::time::sleep(Duration::from_millis(500)).await;
                if let Some(o3) = Self::eval_json(&wv, muse_scripts::RELAY_LIST_THREADS_JS).await {
                  obj = o3;
                }
              }
            }
          }
        }
        let url_str = wv.url().ok().map(|u| u.to_string()).unwrap_or_else(|| "https://muse.ai/".into());
        Ok(json!({
          "accountId": acc_id,
          "url": obj.get("url").and_then(|v| v.as_str()).unwrap_or(&url_str),
          "title": obj.get("title").and_then(|v| v.as_str()).unwrap_or("Muse"),
          "threads": obj.get("threads").cloned().unwrap_or_else(|| json!([])),
          "sideChats": obj.get("sideChats").cloned().unwrap_or_else(|| json!([])),
          "spaces": obj.get("spaces").cloned().unwrap_or_else(|| json!([])),
          "navTabs": obj.get("navTabs").cloned().unwrap_or_else(|| json!([])),
          "newSideChatLabel": obj.get("newSideChatLabel").and_then(|v| v.as_str()).unwrap_or(""),
          "newSpaceLabel": obj.get("newSpaceLabel").and_then(|v| v.as_str()).unwrap_or(""),
        }))
      }

      "relay.listSpaces" => {
        let acc_id = params.get("accountId").and_then(|v| v.as_str()).ok_or("Missing accountId")?;
        let wv_label = self.ensure_account_view(app, acc_id, false).await?;
        let wv = app.get_webview(&wv_label).ok_or("Account view unavailable")?;
        let mut obj = Self::eval_json(&wv, muse_scripts::RELAY_LIST_THREADS_JS)
          .await
          .unwrap_or_else(|| json!({}));
        let mut empty_spaces = obj.get("spaces").and_then(|v| v.as_array()).map(|a| a.is_empty()).unwrap_or(true);
        if empty_spaces {
          let clicked_sp = Self::eval_json(&wv, muse_scripts::RELAY_OPEN_SPACES_JS)
            .await
            .and_then(|v| v.get("clicked").and_then(|b| b.as_bool()))
            .unwrap_or(false);
          if clicked_sp {
            tokio::time::sleep(Duration::from_millis(550)).await;
            if let Some(o2) = Self::eval_json(&wv, muse_scripts::RELAY_LIST_THREADS_JS).await {
              obj = o2;
              empty_spaces = obj.get("spaces").and_then(|v| v.as_array()).map(|a| a.is_empty()).unwrap_or(true);
            }
          }
        }
        if empty_spaces {
          let clicked_side = Self::eval_json(&wv, muse_scripts::RELAY_OPEN_SIDE_CHATS_JS)
            .await
            .and_then(|v| v.get("clicked").and_then(|b| b.as_bool()))
            .unwrap_or(false);
          if clicked_side {
            tokio::time::sleep(Duration::from_millis(550)).await;
            if let Some(o3) = Self::eval_json(&wv, muse_scripts::RELAY_LIST_THREADS_JS).await {
              obj = o3;
            }
          }
        }
        let view_obj = Self::eval_json(&wv, muse_scripts::RELAY_READ_SECTION_VIEW_JS)
          .await
          .unwrap_or_else(|| json!({}));
        let url_str = wv.url().ok().map(|u| u.to_string()).unwrap_or_else(|| "https://muse.ai/".into());
        Ok(json!({
          "accountId": acc_id,
          "title": obj.get("title").and_then(|v| v.as_str()).unwrap_or("Space"),
          "url": obj.get("url").and_then(|v| v.as_str()).unwrap_or(&url_str),
          "spaces": obj.get("spaces").cloned().unwrap_or_else(|| json!([])),
          "items": view_obj.get("items").cloned().unwrap_or_else(|| json!([])),
          "actions": view_obj.get("actions").cloned().unwrap_or_else(|| json!([])),
          "navTabs": obj.get("navTabs").cloned().or_else(|| view_obj.get("navTabs").cloned()).unwrap_or_else(|| json!([])),
          "newSpaceLabel": obj.get("newSpaceLabel").and_then(|v| v.as_str()).unwrap_or(""),
          "summaryText": view_obj.get("summaryText").and_then(|v| v.as_str()).unwrap_or(""),
          "hasIframe": view_obj.get("hasIframe").and_then(|v| v.as_bool()).unwrap_or(false),
        }))
      }

      "relay.openSpace" => {
        let acc_id = params.get("accountId").and_then(|v| v.as_str()).ok_or("Missing accountId")?;
        let href = params.get("href").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
        let label_txt = params.get("label").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
        let wv_label = self.ensure_account_view(app, acc_id, false).await?;
        let wv = app.get_webview(&wv_label).ok_or("Account view unavailable")?;
        if href.is_some() || label_txt.is_some() {
          let click_js = muse_scripts::build_relay_click_item_js(href, label_txt);
          let mut ok_click = Self::eval_json(&wv, &click_js)
            .await
            .and_then(|v| v.get("ok").and_then(|b| b.as_bool()))
            .unwrap_or(false);
          if !ok_click {
            let clicked_sp = Self::eval_json(&wv, muse_scripts::RELAY_OPEN_SPACES_JS)
              .await
              .and_then(|v| v.get("clicked").and_then(|b| b.as_bool()))
              .unwrap_or(false);
            if !clicked_sp {
              let _ = Self::eval_json(&wv, muse_scripts::RELAY_OPEN_SIDE_CHATS_JS).await;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
            ok_click = Self::eval_json(&wv, &click_js)
              .await
              .and_then(|v| v.get("ok").and_then(|b| b.as_bool()))
              .unwrap_or(false);
          }
          if !ok_click {
            if let Some(h) = href {
              if let Ok(u) = Url::parse(h) {
                if let Some(host) = u.host_str() {
                  if host == "muse.ai" || host.ends_with(".muse.ai") {
                    let _ = wv.navigate(u);
                  }
                }
              }
            }
          }
          tokio::time::sleep(Duration::from_millis(700)).await;
        } else {
          tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let mut html_obj = json!({});
        for attempt in 0..8 {
          if let Some(o) = Self::eval_json(&wv, muse_scripts::RELAY_CAPTURE_SPACE_HTML_JS).await {
            html_obj = o;
            let tlen = html_obj.get("textLen").and_then(|v| v.as_u64()).unwrap_or(0);
            if tlen >= 25 && attempt >= 1 {
              break;
            }
          }
          if attempt < 7 {
            tokio::time::sleep(Duration::from_millis(450)).await;
          }
        }
        let view_obj = Self::eval_json(&wv, muse_scripts::RELAY_READ_SECTION_VIEW_JS)
          .await
          .unwrap_or_else(|| json!({}));
        let chat_obj = Self::eval_json(&wv, muse_scripts::RELAY_READ_CHAT_JS)
          .await
          .unwrap_or_else(|| json!({}));
        let url_str = wv.url().ok().map(|u| u.to_string()).unwrap_or_else(|| "https://muse.ai/".into());
        let title_str = label_txt
          .or_else(|| view_obj.get("title").and_then(|v| v.as_str()))
          .unwrap_or("Space");
        let summary_str = html_obj
          .get("summaryText")
          .and_then(|v| v.as_str())
          .filter(|s| !s.is_empty())
          .or_else(|| view_obj.get("summaryText").and_then(|v| v.as_str()))
          .unwrap_or("");
        Ok(json!({
          "accountId": acc_id,
          "title": title_str,
          "url": view_obj.get("url").and_then(|v| v.as_str()).unwrap_or(&url_str),
          "tabs": view_obj.get("tabs").cloned().unwrap_or_else(|| json!([])),
          "items": view_obj.get("items").cloned().unwrap_or_else(|| json!([])),
          "actions": view_obj.get("actions").cloned().unwrap_or_else(|| json!([])),
          "summaryText": summary_str,
          "spaceHtml": html_obj.get("html").and_then(|v| v.as_str()).unwrap_or(""),
          "spaceCss": html_obj.get("css").and_then(|v| v.as_str()).unwrap_or(""),
          "spaceLinks": html_obj.get("links").cloned().unwrap_or_else(|| json!([])),
          "spaceBaseUrl": html_obj.get("baseUrl").and_then(|v| v.as_str()).unwrap_or(&url_str),
          "spaceHtmlClass": html_obj.get("htmlClass").and_then(|v| v.as_str()).unwrap_or(""),
          "spaceHtmlTheme": html_obj.get("htmlTheme").and_then(|v| v.as_str()).unwrap_or(""),
          "spaceHtmlStyle": html_obj.get("htmlStyle").and_then(|v| v.as_str()).unwrap_or(""),
          "spaceIsFullDoc": html_obj.get("isFullDoc").and_then(|v| v.as_bool()).unwrap_or(false),
          "visibleTextLen": html_obj.get("visibleTextLen").and_then(|v| v.as_u64()).unwrap_or(0),
          "spaceBg": html_obj.get("bodyBg").and_then(|v| v.as_str()).unwrap_or(""),
          "spaceColor": html_obj.get("bodyColor").and_then(|v| v.as_str()).unwrap_or(""),
          "spaceSource": html_obj.get("sourceKind").and_then(|v| v.as_str()).unwrap_or("main"),
          "hasIframe": view_obj.get("hasIframe").and_then(|v| v.as_bool()).unwrap_or(false),
          "hasCrossOriginIframe": view_obj.get("hasCrossOriginIframe").and_then(|v| v.as_bool()).unwrap_or(false),
          "cropRect": view_obj.get("cropRect").cloned().unwrap_or(serde_json::Value::Null),
          "hasComposer": chat_obj.get("hasComposer").and_then(|v| v.as_bool()).unwrap_or(false),
          "isGenerating": chat_obj.get("isGenerating").and_then(|v| v.as_bool()).unwrap_or(false),
          "messages": chat_obj.get("messages").cloned().unwrap_or_else(|| json!([])),
        }))
      }

      "relay.interactSpace" => {
        let acc_id = params.get("accountId").and_then(|v| v.as_str()).ok_or("Missing accountId")?;
        let action = params.get("action").and_then(|v| v.as_str()).unwrap_or("refresh").to_lowercase();
        let wv_label = self.ensure_account_view(app, acc_id, false).await?;
        let wv = app.get_webview(&wv_label).ok_or("Account view unavailable")?;
        let crop = params.get("cropRect");
        let cx = crop.and_then(|c| c.get("x")).and_then(|v| v.as_f64()).unwrap_or(0.0);
        let cy = crop.and_then(|c| c.get("y")).and_then(|v| v.as_f64()).unwrap_or(0.0);
        let cw = crop.and_then(|c| c.get("w")).and_then(|v| v.as_f64()).unwrap_or(900.0);
        let ch = crop.and_then(|c| c.get("h")).and_then(|v| v.as_f64()).unwrap_or(700.0);
        if action == "clickact" {
          let act_id = params.get("actId").and_then(|v| v.as_str()).unwrap_or("");
          let act_lbl = params.get("label").and_then(|v| v.as_str()).unwrap_or("");
          let js = muse_scripts::build_relay_click_act_js(act_id, act_lbl);
          let _ = Self::eval_json(&wv, &js).await;
          tokio::time::sleep(Duration::from_millis(600)).await;
        } else if action == "tap" {
          let rx = params.get("rx").and_then(|v| v.as_f64()).unwrap_or(0.5).clamp(0.0, 1.0);
          let ry = params.get("ry").and_then(|v| v.as_f64()).unwrap_or(0.5).clamp(0.0, 1.0);
          let js = muse_scripts::build_relay_tap_point_js(cx + rx * cw, cy + ry * ch);
          let _ = Self::eval_json(&wv, &js).await;
          tokio::time::sleep(Duration::from_millis(550)).await;
        } else if action == "scroll" {
          let dy = params.get("deltaY").and_then(|v| v.as_f64()).unwrap_or(420.0);
          let js = muse_scripts::build_relay_scroll_space_js(cx + cw * 0.5, cy + ch * 0.5, dy);
          let _ = Self::eval_json(&wv, &js).await;
          tokio::time::sleep(Duration::from_millis(350)).await;
        } else {
          tokio::time::sleep(Duration::from_millis(250)).await;
        }
        let html_obj = Self::eval_json(&wv, muse_scripts::RELAY_CAPTURE_SPACE_HTML_JS)
          .await
          .unwrap_or_else(|| json!({}));
        let view_obj = Self::eval_json(&wv, muse_scripts::RELAY_READ_SECTION_VIEW_JS)
          .await
          .unwrap_or_else(|| json!({}));
        let chat_obj = Self::eval_json(&wv, muse_scripts::RELAY_READ_CHAT_JS)
          .await
          .unwrap_or_else(|| json!({}));
        let url_str = wv.url().ok().map(|u| u.to_string()).unwrap_or_else(|| "https://muse.ai/".into());
        let title_str = params
          .get("title")
          .and_then(|v| v.as_str())
          .filter(|s| !s.trim().is_empty())
          .or_else(|| view_obj.get("title").and_then(|v| v.as_str()))
          .unwrap_or("Space");
        let summary_str = html_obj
          .get("summaryText")
          .and_then(|v| v.as_str())
          .filter(|s| !s.is_empty())
          .or_else(|| view_obj.get("summaryText").and_then(|v| v.as_str()))
          .unwrap_or("");
        Ok(json!({
          "accountId": acc_id,
          "title": title_str,
          "url": view_obj.get("url").and_then(|v| v.as_str()).unwrap_or(&url_str),
          "tabs": view_obj.get("tabs").cloned().unwrap_or_else(|| json!([])),
          "items": view_obj.get("items").cloned().unwrap_or_else(|| json!([])),
          "actions": view_obj.get("actions").cloned().unwrap_or_else(|| json!([])),
          "summaryText": summary_str,
          "spaceHtml": html_obj.get("html").and_then(|v| v.as_str()).unwrap_or(""),
          "spaceCss": html_obj.get("css").and_then(|v| v.as_str()).unwrap_or(""),
          "spaceLinks": html_obj.get("links").cloned().unwrap_or_else(|| json!([])),
          "spaceBaseUrl": html_obj.get("baseUrl").and_then(|v| v.as_str()).unwrap_or(&url_str),
          "spaceHtmlClass": html_obj.get("htmlClass").and_then(|v| v.as_str()).unwrap_or(""),
          "spaceHtmlTheme": html_obj.get("htmlTheme").and_then(|v| v.as_str()).unwrap_or(""),
          "spaceHtmlStyle": html_obj.get("htmlStyle").and_then(|v| v.as_str()).unwrap_or(""),
          "spaceIsFullDoc": html_obj.get("isFullDoc").and_then(|v| v.as_bool()).unwrap_or(false),
          "visibleTextLen": html_obj.get("visibleTextLen").and_then(|v| v.as_u64()).unwrap_or(0),
          "spaceBg": html_obj.get("bodyBg").and_then(|v| v.as_str()).unwrap_or(""),
          "spaceColor": html_obj.get("bodyColor").and_then(|v| v.as_str()).unwrap_or(""),
          "spaceSource": html_obj.get("sourceKind").and_then(|v| v.as_str()).unwrap_or("main"),
          "hasIframe": view_obj.get("hasIframe").and_then(|v| v.as_bool()).unwrap_or(false),
          "hasCrossOriginIframe": view_obj.get("hasCrossOriginIframe").and_then(|v| v.as_bool()).unwrap_or(false),
          "cropRect": view_obj.get("cropRect").cloned().unwrap_or(serde_json::Value::Null),
          "hasComposer": chat_obj.get("hasComposer").and_then(|v| v.as_bool()).unwrap_or(false),
          "isGenerating": chat_obj.get("isGenerating").and_then(|v| v.as_bool()).unwrap_or(false),
          "messages": chat_obj.get("messages").cloned().unwrap_or_else(|| json!([])),
        }))
      }

      "relay.selectThread" => {
        let acc_id = params.get("accountId").and_then(|v| v.as_str()).ok_or("Missing accountId")?;
        let href = params.get("href").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
        let label_txt = params.get("label").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
        let wv_label = self.ensure_account_view(app, acc_id, false).await?;
        let wv = app.get_webview(&wv_label).ok_or("Account view unavailable")?;
        let prev_url = wv.url().ok().map(|u| u.to_string()).unwrap_or_default();
        let click_js = muse_scripts::build_relay_click_item_js(href, label_txt);
        let mut ok_click = Self::eval_json(&wv, &click_js)
          .await
          .and_then(|v| v.get("ok").and_then(|b| b.as_bool()))
          .unwrap_or(false);
        if !ok_click {
          if let Some(op) = Self::eval_json(&wv, muse_scripts::RELAY_OPEN_SIDE_CHATS_JS).await {
            if op.get("clicked").and_then(|v| v.as_bool()) == Some(true) {
              tokio::time::sleep(Duration::from_millis(220)).await;
              ok_click = Self::eval_json(&wv, &click_js)
                .await
                .and_then(|v| v.get("ok").and_then(|b| b.as_bool()))
                .unwrap_or(false);
            }
          }
        }
        if !ok_click {
          if let Some(h) = href {
            if let Ok(u) = Url::parse(h) {
              if let Some(host) = u.host_str() {
                if host == "muse.ai" || host.ends_with(".muse.ai") {
                  let _ = wv.navigate(u);
                }
              }
            }
          }
        }
        tokio::time::sleep(Duration::from_millis(180)).await;
        for _ in 0..5 {
          let cur_url = wv.url().ok().map(|u| u.to_string()).unwrap_or_default();
          if !cur_url.is_empty() && cur_url != prev_url {
            break;
          }
          tokio::time::sleep(Duration::from_millis(120)).await;
        }
        let obj = Self::eval_json(&wv, muse_scripts::RELAY_READ_CHAT_JS)
          .await
          .unwrap_or_else(|| json!({}));
        let url_str = wv.url().ok().map(|u| u.to_string()).unwrap_or_else(|| "https://muse.ai/".into());
        let bot_state = self.inner.lock().await.account_bot_states.get(acc_id).cloned().unwrap_or_else(|| "idle".into());
        Ok(json!({
          "accountId": acc_id,
          "title": obj.get("title").and_then(|v| v.as_str()).unwrap_or("Muse"),
          "url": obj.get("url").and_then(|v| v.as_str()).unwrap_or(&url_str),
          "isGenerating": obj.get("isGenerating").and_then(|v| v.as_bool()).unwrap_or(bot_state == "working"),
          "hasPendingApproval": obj.get("hasPendingApproval").and_then(|v| v.as_bool()).unwrap_or(bot_state == "needs_auth"),
          "messages": obj.get("messages").cloned().unwrap_or_else(|| json!([])),
        }))
      }

      "relay.navigateSection" => {
        let acc_id = params.get("accountId").and_then(|v| v.as_str()).ok_or("Missing accountId")?;
        let section = params.get("section").and_then(|v| v.as_str()).unwrap_or("spaces").to_lowercase();
        let custom_url = params.get("url").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
        let click_label = params.get("clickLabel").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());

        if section == "focusdesktop" {
          {
            let mut st = self.inner.lock().await;
            st.active_account_id = Some(acc_id.to_string());
            st.store.last_active_account_id = Some(acc_id.to_string());
            st.active_section = "accounts".into();
          }
          let _ = self.ensure_account_view(app, acc_id, true).await;
          let _ = self.persist_and_emit(app).await;
          return Ok(json!({ "ok": true, "section": section }));
        }

        let wv_label = self.ensure_account_view(app, acc_id, false).await?;
        let wv = app.get_webview(&wv_label).ok_or("Account view unavailable")?;
        let cur_url = wv.url().ok().map(|u| u.to_string()).unwrap_or_default();
        match section.as_str() {
          "reload" => {
            let _ = wv.eval("location.reload();");
            tokio::time::sleep(Duration::from_millis(900)).await;
          }
          "chat" => {
            let _ = Self::eval_json(&wv, muse_scripts::RELAY_CLOSE_OVERLAY_JS).await;
            if cur_url.contains("/spaces") || cur_url.contains("/settings") {
              let _ = wv.navigate(Url::parse("https://muse.ai/").unwrap());
              tokio::time::sleep(Duration::from_millis(850)).await;
            }
          }
          "spaces" => {
            let _ = Self::eval_json(&wv, muse_scripts::RELAY_CLOSE_OVERLAY_JS).await;
            if !cur_url.contains("/spaces") {
              let js = muse_scripts::build_relay_click_item_js(Some("https://muse.ai/spaces"), Some("Spaces"));
              let _ = Self::eval_json(&wv, &js).await;
              tokio::time::sleep(Duration::from_millis(900)).await;
            }
          }
          "settings" => {
            if let Some(op) = Self::eval_json(&wv, muse_scripts::RELAY_OPEN_MUSE_SETTINGS_JS).await {
              if op.get("needsSecondClick").and_then(|v| v.as_bool()) == Some(true) {
                tokio::time::sleep(Duration::from_millis(420)).await;
                let ok1 = Self::eval_json(&wv, &muse_scripts::build_relay_click_item_js(None, Some("设置")))
                  .await
                  .and_then(|v| v.get("ok").and_then(|b| b.as_bool()))
                  .unwrap_or(false);
                if !ok1 {
                  let _ = Self::eval_json(&wv, &muse_scripts::build_relay_click_item_js(None, Some("Settings"))).await;
                }
              }
            }
            tokio::time::sleep(Duration::from_millis(750)).await;
          }
          "openitem" => {
            let js = muse_scripts::build_relay_click_item_js(custom_url, click_label);
            let _ = Self::eval_json(&wv, &js).await;
            tokio::time::sleep(Duration::from_millis(700)).await;
          }
          _ => {
            if let Some(u_str) = custom_url {
              if let Ok(u) = Url::parse(u_str) {
                if let Some(host) = u.host_str() {
                  if host == "muse.ai" || host.ends_with(".muse.ai") {
                    let _ = wv.navigate(u);
                    tokio::time::sleep(Duration::from_millis(850)).await;
                  }
                }
              }
            }
          }
        }
        let view_obj = Self::eval_json(&wv, muse_scripts::RELAY_READ_SECTION_VIEW_JS)
          .await
          .unwrap_or_else(|| json!({}));
        let url_str = wv.url().ok().map(|u| u.to_string()).unwrap_or_else(|| "https://muse.ai/".into());
        Ok(json!({
          "accountId": acc_id,
          "section": section,
          "isDialog": view_obj.get("isDialog").and_then(|v| v.as_bool()).unwrap_or(false),
          "title": view_obj.get("title").and_then(|v| v.as_str()).unwrap_or("Muse"),
          "url": view_obj.get("url").and_then(|v| v.as_str()).unwrap_or(&url_str),
          "tabs": view_obj.get("tabs").cloned().unwrap_or_else(|| json!([])),
          "items": view_obj.get("items").cloned().unwrap_or_else(|| json!([])),
          "actions": view_obj.get("actions").cloned().unwrap_or_else(|| json!([])),
          "navTabs": view_obj.get("navTabs").cloned().unwrap_or_else(|| json!([])),
          "summaryText": view_obj.get("summaryText").and_then(|v| v.as_str()).unwrap_or(""),
        }))
      }

      "relay.approvePending" => {
        let acc_id = params.get("accountId").and_then(|v| v.as_str()).ok_or("Missing accountId")?;
        let label = self
          .inner
          .lock()
          .await
          .warm_pool
          .get(acc_id)
          .map(|e| e.webview_label.clone())
          .ok_or("This account has not warmed up yet")?;
        let wv = app.get_webview(&label).ok_or("Account view unavailable")?;
        let obj = Self::eval_json(&wv, muse_scripts::RELAY_APPROVE_PENDING_JS)
          .await
          .unwrap_or_else(|| json!({ "ok": true, "approved": false }));
        if obj.get("approved").and_then(|v| v.as_bool()) == Some(true) {
          self.inner.lock().await.account_bot_states.insert(acc_id.to_string(), "working".into());
          self.emit_snapshot(app).await;
        }
        Ok(obj)
      }

      "relay.switchBest" => {
        let current_id = params.get("currentAccountId").and_then(|v| v.as_str()).map(String::from);
        let handoff = params.get("handoff").and_then(|v| v.as_bool()).unwrap_or(false);
        let best = {
          let st = self.inner.lock().await;
          let mut cands: Vec<MuseAccountRecord> = st
            .store
            .accounts
            .iter()
            .filter(|a| a.auth_state != "logged_out" && (!handoff || Some(a.id.as_str()) != current_id.as_deref()))
            .cloned()
            .collect();
          cands.sort_by(|a, b| {
            let qa = evaluate_account_quota(a);
            let qb = evaluate_account_quota(b);
            qa.depleted
              .cmp(&qb.depleted)
              .then(qa.tier.cmp(&qb.tier))
              .then(qa.effective_used_percent.cmp(&qb.effective_used_percent))
          });
          cands.into_iter().next().or_else(|| st.store.accounts.first().cloned())
        }
        .ok_or("No account available")?;

        if handoff {
          if let Some(src_id) = current_id {
            let src_label = self.inner.lock().await.warm_pool.get(&src_id).map(|e| e.webview_label.clone());
            if let Some(lbl) = src_label {
              if let Some(src_wv) = app.get_webview(&lbl) {
                if let Some(obj) = Self::eval_json(&src_wv, muse_scripts::RELAY_READ_CHAT_JS).await {
                  if let Some(arr) = obj.get("messages").and_then(|v| v.as_array()) {
                    let start = arr.len().saturating_sub(6);
                    let tail: Vec<String> = arr[start..]
                      .iter()
                      .map(|m| {
                        let role = if m.get("role").and_then(|v| v.as_str()) == Some("user") { "User" } else { "Muse" };
                        let txt: String = m.get("content").and_then(|v| v.as_str()).unwrap_or("").chars().take(600).collect();
                        format!("[{role}] {txt}")
                      })
                      .collect();
                    if !tail.is_empty() {
                      let prompt = format!(
                        "Here is the conversation background from my previous account; please pick up from here:\n\n{}\n\nFirst confirm you understand the context and are ready for the next step.",
                        tail.join("\n")
                      );
                      if let Ok(dest_lbl) = self.ensure_account_view(app, &best.id, false).await {
                        if let Some(dest_wv) = app.get_webview(&dest_lbl) {
                          let js = muse_scripts::build_inject_composer_js(&prompt, false);
                          let _ = Self::eval_json(&dest_wv, &js).await;
                        }
                      }
                    }
                  }
                }
              }
            }
          }
        } else {
          let _ = self.ensure_account_view(app, &best.id, false).await;
        }
        Ok(json!({ "accountId": best.id, "alias": best.alias }))
      }

      "relay.getGroup" => {
        let gid = params.get("groupId").and_then(|v| v.as_str()).ok_or("Missing groupId")?;
        let st = self.inner.lock().await;
        let g = st.store.group_chats.iter().find(|x| x.id == gid).ok_or("Group chat not found")?;
        let members: Vec<Value> = g
          .members
          .iter()
          .map(|m| {
            let name = if m.kind == "muse" {
              st.store.accounts.iter().find(|a| a.id == m.id).map(|a| a.alias.clone()).unwrap_or_else(|| "Muse".into())
            } else {
              st.store.external_agents.iter().find(|e| e.id == m.id).map(|e| e.name.clone()).unwrap_or_else(|| m.id.clone())
            };
            json!({ "kind": m.kind, "id": m.id, "name": name })
          })
          .collect();
        let start = g.messages.len().saturating_sub(80);
        let msgs: Vec<Value> = g.messages[start..]
          .iter()
          .map(|m| {
            json!({
              "id": m.id,
              "role": m.role,
              "senderName": m.sender_name,
              "content": m.content,
              "status": m.status,
              "error": m.error,
              "createdAtMs": m.created_at_ms,
            })
          })
          .collect();
        Ok(json!({
          "id": g.id,
          "name": g.name,
          "workflowMode": g.workflow_mode,
          "members": members,
          "messageCount": g.messages.len(),
          "lastPreview": "",
          "messages": msgs,
        }))
      }

      "relay.sendGroup" => {
        let gid = params.get("groupId").and_then(|v| v.as_str()).ok_or("Missing groupId")?;
        let text = params.get("text").and_then(|v| v.as_str()).unwrap_or("").trim();
        if text.is_empty() {
          return Err("Message cannot be empty".into());
        }
        let payload = json!({ "groupId": gid, "content": text });
        let _ = Box::pin(self.dispatch(app, "sendGroupMessage", vec![payload])).await?;
        Ok(json!({ "ok": true }))
      }

      "relay.refreshQuota" => {
        let ids: Vec<String> = self.inner.lock().await.warm_pool.keys().cloned().collect();
        for id in ids {
          self.probe_account_view(app, &id).await;
        }
        Ok(json!({ "ok": true }))
      }

      _ => Err(format!("Unknown Relay command: {method}")),
    }
  }
  // ---------------------------------------------------------- Discord Bridge

  pub async fn discord_generation(&self) -> u64 {
    self.discord.lock().await.generation
  }

  pub async fn discord_log(&self, app: &AppHandle, line: String) {
    {
      let mut st = self.inner.lock().await;
      let ts = now_ms();
      st.discord_state.log.push(format!("[{ts}] {line}"));
      let n = st.discord_state.log.len();
      if n > 120 {
        st.discord_state.log.drain(0..n - 120);
      }
    }
    self.emit_snapshot(app).await;
  }

  async fn discord_set_status(&self, app: &AppHandle, status: &str, error: Option<String>) {
    {
      let mut st = self.inner.lock().await;
      st.discord_state.status = status.into();
      st.discord_state.error = error;
    }
    self.emit_snapshot(app).await;
  }

  async fn discord_tokens(&self) -> (String, HashMap<String, String>, PathBuf) {
    let st = self.inner.lock().await;
    let dir = st.user_data_dir.clone();
    let main = discord::decrypt_token(&dir, &st.store.discord_bridge.bot_token_enc)
      .unwrap_or_default();
    let mut members = HashMap::new();
    for (k, enc) in &st.store.discord_bridge.member_bot_tokens_enc {
      if let Some(tok) = discord::decrypt_token(&dir, enc) {
        if !tok.is_empty() {
          members.insert(k.clone(), tok);
        }
      }
    }
    (main, members, dir)
  }

  async fn discord_update_config(&self, _app: &AppHandle, arg: &Value) -> Result<(), String> {
    let mut st = self.inner.lock().await;
    let dir = st.user_data_dir.clone();
    let cfg = &mut st.store.discord_bridge;
    if let Some(tok) = arg.get("botToken").and_then(|v| v.as_str()) {
      let tok = tok.trim();
      if tok == "__CLEAR__" {
        cfg.bot_token_enc.clear();
      } else if !tok.is_empty() {
        cfg.bot_token_enc = discord::encrypt_token(&dir, tok);
      }
    }
    if let Some(v) = arg.get("channelId").and_then(|v| v.as_str()) {
      cfg.channel_id = v.trim().to_string();
    }
    if let Some(v) = arg.get("groupId").and_then(|v| v.as_str()) {
      cfg.group_id = v.trim().to_string();
    }
    if let Some(v) = arg.get("streaming").and_then(|v| v.as_bool()) {
      cfg.streaming = v;
    }
    if let Some(v) = arg.get("notifyOnComplete").and_then(|v| v.as_bool()) {
      cfg.notify_on_complete = v;
    }
    if let Some(v) = arg.get("notifyThresholdSecs").and_then(|v| v.as_i64()) {
      cfg.notify_threshold_secs = v.clamp(0, 3600);
    }
    if let Some(v) = arg.get("autoConnect").and_then(|v| v.as_bool()) {
      cfg.auto_connect = v;
    }
    if let Some(v) = arg.get("reactionReceipts").and_then(|v| v.as_bool()) {
      cfg.reaction_receipts = v;
    }
    if let Some(v) = arg.get("sensitiveApproval").and_then(|v| v.as_bool()) {
      cfg.sensitive_approval = v;
    }
    if let Some(v) = arg.get("approverUserId").and_then(|v| v.as_str()) {
      cfg.approver_user_id = v.trim().to_string();
    }
    if let Some(arr) = arg.get("channelMappings").and_then(|v| v.as_array()) {
      let mut maps = Vec::new();
      for item in arr {
        let cid = item
          .get("channelId")
          .and_then(|v| v.as_str())
          .unwrap_or("")
          .trim()
          .to_string();
        if cid.is_empty() {
          continue;
        }
        let aliases = item
          .get("memberAliases")
          .and_then(|v| v.as_array())
          .map(|a| {
            a.iter()
              .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
              .filter(|s| !s.is_empty())
              .collect::<Vec<_>>()
          })
          .unwrap_or_default();
        maps.push(DiscordChannelMapping {
          channel_id: cid,
          member_aliases: aliases,
        });
      }
      cfg.channel_mappings = maps;
    }
    if let Some(obj) = arg.get("memberBotTokens").and_then(|v| v.as_object()) {
      for (k, v) in obj {
        let tok = v.as_str().unwrap_or("").trim();
        if tok == "__CLEAR__" {
          cfg.member_bot_tokens_enc.remove(k);
        } else if !tok.is_empty() {
          cfg.member_bot_tokens_enc
            .insert(k.clone(), discord::encrypt_token(&dir, tok));
        }
      }
    }
    Ok(())
  }

  async fn discord_connect(self: &Arc<Self>, app: &AppHandle) -> Result<(), String> {
    let enabled = {
      let st = self.inner.lock().await;
      st.store
        .plugins
        .iter()
        .any(|p| p.id == "builtin-discord-bridge" && p.enabled)
    };
    if !enabled {
      return Err("Enable the Discord Bridge plugin first".into());
    }
    let (main_token, member_tokens, _dir) = self.discord_tokens().await;
    if main_token.is_empty() && member_tokens.is_empty() {
      return Err("No bot token configured".into());
    }
    // Stop previous generation.
    let generation = {
      let mut rt = self.discord.lock().await;
      rt.generation += 1;
      for t in rt.tasks.drain(..) {
        t.abort();
      }
      rt.webhooks.clear();
      rt.member_bot_users.clear();
      rt.main_bot_user = None;
      rt.generation
    };
    {
      let mut st = self.inner.lock().await;
      st.discord_state = DiscordBridgeState {
        status: "connecting".into(),
        ..DiscordBridgeState::default()
      };
      st.store.discord_bridge.auto_connect = true;
      save_store_atomic(&st.store, &st.store_path);
    }
    self.emit_snapshot(app).await;
    let mut tasks = Vec::new();
    if !main_token.is_empty() {
      tasks.push(tokio::spawn(discord::gateway_loop(
        Arc::clone(self),
        app.clone(),
        main_token,
        GatewayKind::Main,
        generation,
      )));
    }
    for (key_id, tok) in member_tokens {
      tasks.push(tokio::spawn(discord::gateway_loop(
        Arc::clone(self),
        app.clone(),
        tok,
        GatewayKind::Member(key_id),
        generation,
      )));
    }
    self.discord.lock().await.tasks = tasks;
    self.discord_log(app, "Connecting to Discord gateway…".into()).await;
    Ok(())
  }

  async fn discord_disconnect(&self, app: &AppHandle) {
    {
      let mut rt = self.discord.lock().await;
      rt.generation += 1;
      for t in rt.tasks.drain(..) {
        t.abort();
      }
      rt.webhooks.clear();
      rt.member_bot_users.clear();
      rt.main_bot_user = None;
    }
    {
      let mut st = self.inner.lock().await;
      st.discord_state.status = "disconnected".into();
      st.discord_state.bot_username = None;
      st.discord_state.bot_user_id = None;
      st.discord_state.member_bots.clear();
      st.store.discord_bridge.auto_connect = false;
      save_store_atomic(&st.store, &st.store_path);
    }
    self.discord_log(app, "Disconnected.".into()).await;
  }

  pub async fn discord_on_ready(
    &self,
    app: &AppHandle,
    kind: GatewayKind,
    user_id: String,
    username: String,
  ) {
    match &kind {
      GatewayKind::Main => {
        self.discord.lock().await.main_bot_user =
          Some((user_id.clone(), username.clone()));
        {
          let mut st = self.inner.lock().await;
          st.discord_state.status = "connected".into();
          st.discord_state.bot_username = Some(username.clone());
          st.discord_state.bot_user_id = Some(user_id);
          st.discord_state.error = None;
        }
        self.discord_log(app, format!("Main bot connected as {username}")).await;
      }
      GatewayKind::Member(key_id) => {
        self.discord
          .lock()
          .await
          .member_bot_users
          .insert(key_id.clone(), (user_id.clone(), username.clone()));
        {
          let mut st = self.inner.lock().await;
          if st.discord_state.status != "connected" {
            st.discord_state.status = "connected".into();
          }
          st.discord_state
            .member_bots
            .insert(key_id.clone(), format!("{username} ({user_id})"));
        }
        self.discord_log(app, format!("Member bot {key_id} connected as {username}"))
          .await;
      }
    }
  }


  /// Remote group-management commands shared by both bridges:
  /// /grup (list), /grup <name> (switch this bridge's group),
  /// /grup-baru <name> (create + switch), /grup-rename <name>.
  /// Telegram's command menu cannot contain "-", so grup_baru /
  /// grup_rename aliases are accepted everywhere. Mirrors
  /// parseGroupCommand/resolveGroupByName in src/shared/group-engine.ts.
  fn parse_group_command(text: &str) -> Option<(&'static str, String)> {
    let trimmed = text.trim();
    let body = trimmed.strip_prefix('!').or_else(|| trimmed.strip_prefix('/'))?;
    let mut parts = body.splitn(2, char::is_whitespace);
    let name_raw = parts.next().unwrap_or("").to_lowercase();
    // Strip a Telegram @botname suffix: /grup@musehra_bot
    let name = name_raw
      .split('@')
      .next()
      .unwrap_or("")
      .replace('_', "-");
    // Drop Discord mention markup tokens from the argument.
    let arg = parts
      .next()
      .unwrap_or("")
      .split_whitespace()
      .filter(|t| !t.starts_with("<@"))
      .collect::<Vec<_>>()
      .join(" ")
      .trim()
      .trim_matches('"')
      .trim()
      .to_string();
    match name.as_str() {
      "grup" | "group" => Some((if arg.is_empty() { "list" } else { "switch" }, arg)),
      "grup-baru" | "group-baru" | "grupbaru" => Some(("create", arg)),
      "grup-rename" | "group-rename" => Some(("rename", arg)),
      _ => None,
    }
  }

  fn group_member_names_locked(st: &InnerState, group: &GroupChatRecord) -> Vec<String> {
    group
      .members
      .iter()
      .map(|m| {
        if m.kind == "muse" {
          st.store
            .accounts
            .iter()
            .find(|a| a.id == m.id)
            .map(|a| a.short_name())
            .unwrap_or_else(|| m.id.clone())
        } else {
          st.store
            .external_agents
            .iter()
            .find(|e| e.id == m.id)
            .map(|e| e.name.clone())
            .unwrap_or_else(|| m.id.clone())
        }
      })
      .collect()
  }

  /// Handle a /grup* command for one bridge ("discord" | "telegram").
  /// Returns the reply text, or None when the text is not a group
  /// command. Switching/creating only changes this bridge's
  /// configured group_id; other groups and their history are untouched.
  async fn bridge_group_command(
    &self,
    app: &AppHandle,
    bridge: &str,
    text: &str,
  ) -> Option<String> {
    let (action, arg) = Self::parse_group_command(text)?;
    let label = if bridge == "discord" { "Discord" } else { "Telegram" };
    let (reply, changed) = {
      let mut st = self.inner.lock().await;
      let configured = if bridge == "discord" {
        st.store.discord_bridge.group_id.clone()
      } else {
        st.store.telegram_bridge.group_id.clone()
      };
      // Group this bridge effectively uses right now (configured,
      // else desktop-active, else first) — same fallback as dispatch.
      let current_id: Option<String> = if !configured.is_empty()
        && st.store.group_chats.iter().any(|g| g.id == configured)
      {
        Some(configured.clone())
      } else if let Some(active) = &st.active_group_id {
        if st.store.group_chats.iter().any(|g| &g.id == active) {
          Some(active.clone())
        } else {
          st.store.group_chats.first().map(|g| g.id.clone())
        }
      } else {
        st.store.group_chats.first().map(|g| g.id.clone())
      };
      let set_bridge_group = |st: &mut InnerState, gid: &str| {
        if bridge == "discord" {
          st.store.discord_bridge.group_id = gid.to_string();
        } else {
          st.store.telegram_bridge.group_id = gid.to_string();
        }
      };
      match action {
        "list" => {
          if st.store.group_chats.is_empty() {
            (
              "Belum ada grup chat. Buat dengan /grup-baru <nama>.".to_string(),
              false,
            )
          } else {
            let mut lines = vec![format!("Grup chat (bridge {label}):")];
            for g in &st.store.group_chats {
              let names = Self::group_member_names_locked(&st, g);
              let active = current_id.as_deref() == Some(g.id.as_str());
              lines.push(format!(
                "{} {}{} — {}",
                if active { "▶" } else { "•" },
                g.name,
                if active { " (aktif)" } else { "" },
                if names.is_empty() {
                  "tanpa anggota".to_string()
                } else {
                  names.join(", ")
                }
              ));
            }
            lines.push(
              "Pindah: /grup <nama> · Baru: /grup-baru <nama> · Ganti nama grup aktif: /grup-rename <nama>"
                .to_string(),
            );
            (lines.join("\n"), false)
          }
        }
        "switch" => {
          let q = arg.to_lowercase();
          let exact: Vec<GroupChatRecord> = st
            .store
            .group_chats
            .iter()
            .filter(|g| g.name.trim().to_lowercase() == q)
            .cloned()
            .collect();
          let candidates: Vec<GroupChatRecord> = if !exact.is_empty() {
            exact
          } else {
            st.store
              .group_chats
              .iter()
              .filter(|g| g.name.to_lowercase().contains(&q))
              .cloned()
              .collect()
          };
          match candidates.len() {
            1 => {
              let g = candidates[0].clone();
              let names = Self::group_member_names_locked(&st, &g);
              set_bridge_group(&mut st, &g.id);
              (
                format!(
                  "✅ Bridge {label} sekarang memakai grup \"{}\" ({}). Riwayat grup lama tetap tersimpan.",
                  g.name,
                  names.join(", ")
                ),
                true,
              )
            }
            0 => {
              let avail: Vec<String> =
                st.store.group_chats.iter().map(|g| g.name.clone()).collect();
              (
                format!(
                  "Grup \"{arg}\" tidak ditemukan. Yang ada: {}. Buat baru: /grup-baru {arg}",
                  if avail.is_empty() {
                    "(belum ada)".to_string()
                  } else {
                    avail.join(", ")
                  }
                ),
                false,
              )
            }
            _ => (
              format!(
                "\"{arg}\" cocok dengan beberapa grup: {}. Ketik nama lengkapnya: /grup <nama lengkap>",
                candidates
                  .iter()
                  .map(|g| g.name.clone())
                  .collect::<Vec<_>>()
                  .join(", ")
              ),
              false,
            ),
          }
        }
        "create" => {
          let name: String = arg.chars().take(80).collect();
          if name.trim().is_empty() {
            ("Usage: /grup-baru <nama grup>".to_string(), false)
          } else if st
            .store
            .group_chats
            .iter()
            .any(|g| g.name.trim().to_lowercase() == name.trim().to_lowercase())
          {
            (
              format!(
                "Grup \"{}\" sudah ada. Pindah ke sana: /grup {}",
                name.trim(),
                name.trim()
              ),
              false,
            )
          } else if st.store.accounts.is_empty() {
            (
              "Belum ada akun Muse, jadi grup baru tidak bisa dibuat.".to_string(),
              false,
            )
          } else {
            let members: Vec<MemberKey> = st
              .store
              .accounts
              .iter()
              .map(|a| MemberKey {
                kind: "muse".into(),
                id: a.id.clone(),
              })
              .collect();
            let gid = uuid::Uuid::new_v4().to_string();
            // Append (not insert at 0) so the other bridge's
            // "active / first group" fallback does not move.
            st.store.group_chats.push(GroupChatRecord {
              id: gid.clone(),
              name: name.trim().to_string(),
              members,
              created_at_ms: now_ms(),
              messages: vec![],
              shared_context: String::new(),
              shared_skills: vec![],
              member_roles: vec![],
              workflow_mode: "parallel".into(),
              max_relay_hops: 2,
              thread_bindings: HashMap::new(),
            });
            let names = st
              .store
              .group_chats
              .iter()
              .find(|g| g.id == gid)
              .map(|g| Self::group_member_names_locked(&st, g))
              .unwrap_or_default();
            set_bridge_group(&mut st, &gid);
            (
              format!(
                "✅ Grup baru \"{}\" dibuat (anggota: {}) dan bridge {label} sekarang memakainya. Grup lama tetap tersimpan, balik dengan /grup <nama lama>.",
                name.trim(),
                names.join(", ")
              ),
              true,
            )
          }
        }
        _ => {
          // rename
          let name: String = arg.chars().take(80).collect();
          if name.trim().is_empty() {
            ("Usage: /grup-rename <nama baru>".to_string(), false)
          } else if current_id.is_none() {
            (
              "Belum ada grup chat. Buat dengan /grup-baru <nama>.".to_string(),
              false,
            )
          } else if st.store.group_chats.iter().any(|g| {
            Some(g.id.as_str()) != current_id.as_deref()
              && g.name.trim().to_lowercase() == name.trim().to_lowercase()
          }) {
            (
              format!(
                "Nama \"{}\" sudah dipakai grup lain. Pindah ke sana: /grup {}",
                name.trim(),
                name.trim()
              ),
              false,
            )
          } else {
            let gid = current_id.clone().unwrap_or_default();
            let old_name = st
              .store
              .group_chats
              .iter()
              .find(|g| g.id == gid)
              .map(|g| g.name.clone())
              .unwrap_or_default();
            if let Some(g) = st.store.group_chats.iter_mut().find(|g| g.id == gid) {
              g.name = name.trim().to_string();
            }
            // Pin this bridge to the renamed group even when it was
            // only the active/first fallback before.
            set_bridge_group(&mut st, &gid);
            (
              format!(
                "✅ Grup \"{old_name}\" diganti nama jadi \"{}\". Bridge {label} tetap memakai grup ini.",
                name.trim()
              ),
              true,
            )
          }
        }
      }
    };
    if changed {
      // Persist + snapshot so Configure dropdowns reflect the new /
      // selected group immediately.
      self.persist_and_emit(app).await;
      let log_line = format!("Group command via {label}: {reply}");
      if bridge == "discord" {
        self.discord_log(app, log_line).await;
      } else {
        self.telegram_log(app, log_line).await;
      }
    }
    Some(reply)
  }

  fn discord_group_locked(st: &InnerState) -> Option<GroupChatRecord> {
    let gid = &st.store.discord_bridge.group_id;
    if !gid.is_empty() {
      if let Some(g) = st.store.group_chats.iter().find(|g| &g.id == gid) {
        return Some(g.clone());
      }
    }
    if let Some(active) = &st.active_group_id {
      if let Some(g) = st.store.group_chats.iter().find(|g| &g.id == active) {
        return Some(g.clone());
      }
    }
    st.store.group_chats.first().cloned()
  }

  async fn discord_sync_roles(&self, app: &AppHandle) -> Result<String, String> {
    let (main_token, _, _) = self.discord_tokens().await;
    if main_token.is_empty() {
      return Err("Main bot token is not configured".into());
    }
    let (channel_id, wanted, stored_role_ids) = {
      let st = self.inner.lock().await;
      let group = Self::discord_group_locked(&st).ok_or("No group chat exists yet")?;
      let eligible = Self::eligible_members_locked(&st, &group);
      // (key, short role name, old names to match/rename: full email
      // alias from earlier syncs, account email)
      let mut wanted: Vec<(String, String, Vec<String>)> = eligible
        .iter()
        .map(|m| {
          let mut old: Vec<String> = Vec::new();
          if m.key.kind == "muse" {
            if let Some(acc) = st.store.accounts.iter().find(|a| a.id == m.key.id) {
              if acc.alias != m.alias {
                old.push(acc.alias.clone());
              }
              if let Some(em) = &acc.email {
                if em != &m.alias && !old.contains(em) {
                  old.push(em.clone());
                }
              }
            }
          }
          (m.key.key_id(), m.alias.clone(), old)
        })
        .collect();
      wanted.push(("semua".into(), "semua".into(), Vec::new()));
      (
        st.store.discord_bridge.channel_id.clone(),
        wanted,
        st.store.discord_bridge.role_ids.clone(),
      )
    };
    if channel_id.is_empty() {
      return Err("Channel ID is not configured".into());
    }
    let guild_id = discord::channel_guild_id(&main_token, &channel_id).await?;
    let roles = discord::sync_roles(&main_token, &guild_id, &wanted, &stored_role_ids).await?;
    {
      let mut st = self.inner.lock().await;
      st.store.discord_bridge.guild_id = guild_id;
      for (k, v) in &roles {
        st.store.discord_bridge.role_ids.insert(k.clone(), v.clone());
      }
    }
    let msg = format!(
      "Synced {} mentionable role(s): {}",
      roles.len(),
      wanted.iter().map(|(_, n, _)| format!("@{n}")).collect::<Vec<_>>().join(", ")
    );
    self.discord_log(app, msg.clone()).await;
    Ok(msg)
  }

  /// Send as member: own bot first, then webhook (name/avatar), then main bot.
  async fn discord_send_as_member(
    &self,
    channel_id: &str,
    member: &EligibleMember,
    content: &str,
  ) -> Result<(String, String), String> {
    // returns (message_id, via) via = "bot:<key>" | "webhook" | "main"
    let (main_token, member_tokens, _) = self.discord_tokens().await;
    if let Some(tok) = member_tokens.get(&member.key.key_id()) {
      if let Ok(mid) = discord::send_bot_message(tok, channel_id, content).await {
        return Ok((mid, format!("bot:{}", member.key.key_id())));
      }
    }
    if !main_token.is_empty() {
      let avatar = {
        let st = self.inner.lock().await;
        st.store
          .accounts
          .iter()
          .find(|a| a.id == member.key.id)
          .and_then(|a| a.avatar_url.clone())
      };
      let wh = {
        let rt = self.discord.lock().await;
        rt.webhooks.get(channel_id).cloned()
      };
      let wh = match wh {
        Some(w) => Some(w),
        None => match discord::ensure_webhook(&main_token, channel_id).await {
          Ok(w) => {
            self.discord
              .lock()
              .await
              .webhooks
              .insert(channel_id.to_string(), w.clone());
            Some(w)
          }
          Err(_) => None,
        },
      };
      if let Some((wid, wtok)) = wh {
        if let Ok(mid) = discord::send_webhook_message(
          &wid,
          &wtok,
          &member.alias,
          avatar.as_deref(),
          content,
        )
        .await
        {
          return Ok((mid, "webhook".into()));
        }
      }
      let mid = discord::send_bot_message(
        &main_token,
        channel_id,
        &format!("**{}**: {}", member.alias, content),
      )
      .await?;
      return Ok((mid, "main".into()));
    }
    Err("No bot token available to reply".into())
  }

  async fn discord_edit_as_member(
    &self,
    channel_id: &str,
    member: &EligibleMember,
    message_id: &str,
    via: &str,
    content: &str,
  ) {
    let (main_token, member_tokens, _) = self.discord_tokens().await;
    if let Some(key) = via.strip_prefix("bot:") {
      if let Some(tok) = member_tokens.get(key) {
        let _ = discord::edit_bot_message(tok, channel_id, message_id, content).await;
        return;
      }
    }
    if via == "webhook" {
      let wh = {
        let rt = self.discord.lock().await;
        rt.webhooks.get(channel_id).cloned()
      };
      if let Some((wid, wtok)) = wh {
        let _ = discord::edit_webhook_message(&wid, &wtok, message_id, content).await;
        return;
      }
    }
    if !main_token.is_empty() {
      let _ = discord::edit_bot_message(
        &main_token,
        channel_id,
        message_id,
        &format!("**{}**: {}", member.alias, content),
      )
      .await;
    }
  }

  async fn discord_send_plain(&self, channel_id: &str, content: &str) {
    let (main_token, member_tokens, _) = self.discord_tokens().await;
    let tok = if !main_token.is_empty() {
      Some(main_token)
    } else {
      member_tokens.values().next().cloned()
    };
    if let Some(tok) = tok {
      for chunk in discord::chunk_text(content, 1900) {
        let _ = discord::send_bot_message(&tok, channel_id, &chunk).await;
      }
    }
  }

  async fn discord_upload_as_member(
    &self,
    channel_id: &str,
    member: &EligibleMember,
    path: &PathBuf,
    caption: &str,
  ) -> bool {
    let (main_token, member_tokens, _) = self.discord_tokens().await;
    if let Some(tok) = member_tokens.get(&member.key.key_id()) {
      if discord::upload_file_bot(tok, channel_id, path, caption).await.is_ok() {
        return true;
      }
    }
    if main_token.is_empty() {
      return false;
    }
    let avatar = {
      let st = self.inner.lock().await;
      st.store
        .accounts
        .iter()
        .find(|a| a.id == member.key.id)
        .and_then(|a| a.avatar_url.clone())
    };
    let wh = {
      let rt = self.discord.lock().await;
      rt.webhooks.get(channel_id).cloned()
    };
    if let Some((wid, wtok)) = wh {
      if discord::upload_file_webhook(&wid, &wtok, &member.alias, avatar.as_deref(), path, caption)
        .await
        .is_ok()
      {
        return true;
      }
    }
    discord::upload_file_bot(&main_token, channel_id, path, caption)
      .await
      .is_ok()
  }

  /// Watch one group job and mirror it to Discord (streaming edits,
  /// final chunks, output files, completion ping).
  #[allow(clippy::too_many_arguments)]
  async fn discord_watch_job(
    self: Arc<Self>,
    app: AppHandle,
    group_id: String,
    member: EligibleMember,
    msg_id: String,
    channel_id: String,
    requester_id: String,
    started_ms: i64,
    downloads_before: HashSet<String>,
  ) -> bool {
    let (streaming, notify, threshold) = {
      let st = self.inner.lock().await;
      let c = &st.store.discord_bridge;
      (c.streaming, c.notify_on_complete, c.notify_threshold_secs)
    };
    let mut posted: Option<(String, String)> = None; // (discord msg id, via)
    let mut last_sent = String::new();
    loop {
      tokio::time::sleep(Duration::from_millis(2500)).await;
      let (status, raw_content, error, msg_images) = {
        let st = self.inner.lock().await;
        match st
          .store
          .group_chats
          .iter()
          .find(|g| g.id == group_id)
          .and_then(|g| g.messages.iter().find(|m| m.id == msg_id))
        {
          Some(m) => (
            m.status.clone(),
            m.content.clone(),
            m.error.clone(),
            m.images.clone(),
          ),
          None => return false,
        }
      };
      let content = strip_ui_chrome(&raw_content);
      let done = status == "done" || status == "error" || status == "needs_auth";
      if !done {
        if streaming && !content.trim().is_empty() && content != last_sent {
          let preview: String = content.chars().take(1850).collect();
          let text = format!("{preview} ▌");
          match &posted {
            None => {
              if let Ok(p) = self.discord_send_as_member(&channel_id, &member, &text).await {
                posted = Some(p);
                last_sent = content.clone();
              }
            }
            Some((mid, via)) => {
              self.discord_edit_as_member(&channel_id, &member, mid, via, &text).await;
              last_sent = content.clone();
            }
          }
        }
        continue;
      }
      // Final. Inline images first (materialized to local files),
      // so raw image markdown can be stripped from the text.
      let mut sent_images = 0usize;
      if status == "done" {
        let mut refs = msg_images.clone();
        for r in extract_image_refs(&content) {
          if !refs.iter().any(|x| x == &r) && refs.len() < 5 {
            refs.push(r);
          }
        }
        if !refs.is_empty() {
          let files = self
            .materialize_reply_images(&app, &member, &msg_id, &refs)
            .await;
          for f in files.iter().take(5) {
            let size = std::fs::metadata(f).map(|m| m.len()).unwrap_or(0);
            if size > 0 && size <= 25 * 1024 * 1024 {
              if self
                .discord_upload_as_member(
                  &channel_id,
                  &member,
                  f,
                  &format!("🖼️ from {}", member.alias),
                )
                .await
              {
                sent_images += 1;
              }
            }
          }
        }
      }
      let final_text = if status == "done" {
        let text = if sent_images > 0 {
          strip_image_markdown(&content)
        } else {
          content.clone()
        };
        if text.trim().is_empty() {
          if sent_images > 0 {
            String::new()
          } else {
            "(empty reply)".to_string()
          }
        } else {
          text
        }
      } else {
        format!(
          "⚠️ {} failed: {}",
          member.alias,
          error.unwrap_or_else(|| status.clone())
        )
      };
      let chunks = if final_text.trim().is_empty() {
        Vec::new()
      } else {
        discord::chunk_text(&final_text, 1900)
      };
      if chunks.is_empty() {
        if let Some((mid, via)) = &posted {
          self
            .discord_edit_as_member(&channel_id, &member, mid, via, "🖼️ (image sent above)")
            .await;
        }
      }
      for (i, chunk) in chunks.iter().enumerate() {
        if i == 0 {
          if let Some((mid, via)) = &posted {
            self.discord_edit_as_member(&channel_id, &member, mid, via, chunk).await;
            continue;
          }
        }
        let _ = self.discord_send_as_member(&channel_id, &member, chunk).await;
      }
      // Output files downloaded during the job.
      let new_files: Vec<PathBuf> = {
        let st = self.inner.lock().await;
        st.downloads
          .iter()
          .filter(|d| {
            d.status == "done"
              && !downloads_before.contains(&d.id)
              && d.updated_at_ms >= started_ms - 5000
          })
          .map(|d| PathBuf::from(&d.path))
          .filter(|p| p.exists())
          .collect()
      };
      for f in new_files.iter().take(5) {
        let size = std::fs::metadata(f).map(|m| m.len()).unwrap_or(0);
        if size > 0 && size <= 25 * 1024 * 1024 {
          self.discord_upload_as_member(
            &channel_id,
            &member,
            f,
            &format!("📎 output from {}", member.alias),
          )
          .await;
        }
      }
      let elapsed = (now_ms() - started_ms) / 1000;
      if notify && !requester_id.is_empty() && elapsed >= threshold {
        self.discord_send_plain(
          &channel_id,
          &format!("<@{requester_id}> ✅ {} finished ({elapsed}s)", member.alias),
        )
        .await;
      }
      let _ = app;
      return status == "done";
    }
  }

  pub async fn discord_on_message(
    self: &Arc<Self>,
    app: &AppHandle,
    kind: GatewayKind,
    data: Value,
  ) {
    let author = data.get("author").cloned().unwrap_or(Value::Null);
    if author.get("bot").and_then(|b| b.as_bool()).unwrap_or(false) {
      return;
    }
    let channel_id = data
      .get("channel_id")
      .and_then(|c| c.as_str())
      .unwrap_or_default()
      .to_string();
    let content_raw = data
      .get("content")
      .and_then(|c| c.as_str())
      .unwrap_or_default()
      .to_string();
    let requester_id = author
      .get("id")
      .and_then(|i| i.as_str())
      .unwrap_or_default()
      .to_string();
    let requester_name = author
      .get("username")
      .and_then(|u| u.as_str())
      .unwrap_or("Discord user")
      .to_string();
    let discord_message_id = data
      .get("id")
      .and_then(|i| i.as_str())
      .unwrap_or_default()
      .to_string();

    let (cfg_channel, mappings, group) = {
      let st = self.inner.lock().await;
      if !st
        .store
        .plugins
        .iter()
        .any(|p| p.id == "builtin-discord-bridge" && p.enabled)
      {
        return;
      }
      (
        st.store.discord_bridge.channel_id.clone(),
        st.store.discord_bridge.channel_mappings.clone(),
        Self::discord_group_locked(&st),
      )
    };
    let mapping = mappings.iter().find(|m| m.channel_id == channel_id);
    if channel_id != cfg_channel && mapping.is_none() {
      return;
    }
    // Remote group commands (/grup, /grup-baru, /grup-rename) run
    // before the group/eligible requirements so /grup-baru also
    // works when no group exists yet. Dedup: the main bot owns the
    // command when connected; with only member bots, the member bot
    // with the smallest key_id owns it so it executes exactly once.
    if Self::parse_group_command(&content_raw).is_some() {
      let owner = {
        let rt = self.discord.lock().await;
        match &kind {
          GatewayKind::Main => true,
          GatewayKind::Member(key_id) => {
            rt.main_bot_user.is_none()
              && rt.member_bot_users.keys().min() == Some(key_id)
          }
        }
      };
      if owner {
        if let Some(reply) = self.bridge_group_command(app, "discord", &content_raw).await {
          // Reply via the bot that owns the command when it is a
          // member bot; discord_send_plain picks an arbitrary token.
          let mut sent = false;
          if let GatewayKind::Member(key_id) = &kind {
            let (_main, member_tokens, _dir) = self.discord_tokens().await;
            if let Some(tok) = member_tokens.get(key_id) {
              sent = true;
              for chunk in discord::chunk_text(&reply, 1900) {
                if discord::send_bot_message(tok, &channel_id, &chunk).await.is_err() {
                  sent = false;
                  break;
                }
              }
            }
          }
          if !sent {
            self.discord_send_plain(&channel_id, &reply).await;
          }
        }
      }
      return;
    }
    let Some(group) = group else {
      self.discord_send_plain(&channel_id, "No group chat exists in Muse Switcher yet.")
        .await;
      return;
    };
    let eligible_all = {
      let st = self.inner.lock().await;
      Self::eligible_members_locked(&st, &group)
    };
    // Multi-channel filter: only mapped aliases may answer here.
    let eligible: Vec<EligibleMember> = match mapping {
      Some(m) if !m.member_aliases.is_empty() => eligible_all
        .iter()
        .filter(|e| {
          m.member_aliases
            .iter()
            .any(|a| a.eq_ignore_ascii_case(&e.alias))
        })
        .cloned()
        .collect(),
      _ => eligible_all.clone(),
    };
    if eligible.is_empty() {
      self.discord_send_plain(&channel_id, "No eligible Muse members for this channel.")
        .await;
      return;
    }

    // Resolve mentions: roles, member bots, @semua/@all, @alias text.
    let (role_ids, member_bot_users, main_bot_user) = {
      let st = self.inner.lock().await;
      let rt = self.discord.lock().await;
      (
        st.store.discord_bridge.role_ids.clone(),
        rt.member_bot_users.clone(),
        rt.main_bot_user.clone(),
      )
    };
    let mut targets: Vec<MemberKey> = Vec::new();
    // Exact Discord mention markup -> member, for ID-based routing and
    // markup-position task splitting (never re-parse "@email" text).
    let mut markups: Vec<(String, MemberKey, String)> = Vec::new();
    let mut mention_all = false;
    let lower = content_raw.to_lowercase();
    if lower.contains("@semua") || lower.contains("@all") || lower.contains("@everyone") {
      mention_all = true;
    }
    for (key, role_id) in &role_ids {
      if content_raw.contains(&format!("<@&{role_id}>")) {
        if key == "semua" {
          mention_all = true;
        } else if let Some(m) = eligible.iter().find(|e| &e.key.key_id() == key) {
          if !targets.contains(&m.key) {
            targets.push(m.key.clone());
          }
          markups.push((format!("<@&{role_id}>"), m.key.clone(), m.alias.clone()));
        }
      }
    }
    for (key_id, (bot_uid, _)) in &member_bot_users {
      if content_raw.contains(&format!("<@{bot_uid}>"))
        || content_raw.contains(&format!("<@!{bot_uid}>"))
      {
        if let Some(m) = eligible.iter().find(|e| &e.key.key_id() == key_id) {
          if !targets.contains(&m.key) {
            targets.push(m.key.clone());
          }
          markups.push((format!("<@{bot_uid}>"), m.key.clone(), m.alias.clone()));
          markups.push((format!("<@!{bot_uid}>"), m.key.clone(), m.alias.clone()));
        }
      }
    }
    // Member-bot gateway copies: main bot (when connected) owns dispatch
    // to avoid duplicates; a member bot only dispatches when it is the
    // one mentioned and no main bot is connected.
    if let GatewayKind::Member(key_id) = &kind {
      let mentioned_me = member_bot_users
        .get(key_id)
        .map(|(uid, _)| {
          content_raw.contains(&format!("<@{uid}>"))
            || content_raw.contains(&format!("<@!{uid}>"))
        })
        .unwrap_or(false);
      if main_bot_user.is_some() || !mentioned_me {
        return;
      }
    }
    // Clean content: replace mention markup with @alias.
    let mut content = content_raw.clone();
    for (key, role_id) in &role_ids {
      let alias = if key == "semua" {
        "semua".to_string()
      } else {
        eligible_all
          .iter()
          .find(|e| &e.key.key_id() == key)
          .map(|e| e.alias.clone())
          .unwrap_or_default()
      };
      if !alias.is_empty() {
        content = content.replace(&format!("<@&{role_id}>"), &format!("@{alias}"));
      }
    }
    for (key_id, (bot_uid, _)) in &member_bot_users {
      if let Some(m) = eligible_all.iter().find(|e| &e.key.key_id() == key_id) {
        content = content
          .replace(&format!("<@{bot_uid}>"), &format!("@{}", m.alias))
          .replace(&format!("<@!{bot_uid}>"), &format!("@{}", m.alias));
      }
    }
    if let Some((main_uid, _)) = &main_bot_user {
      content = content
        .replace(&format!("<@{main_uid}>"), "")
        .replace(&format!("<@!{main_uid}>"), "");
    }
    let mut content = content.trim().to_string();
    let mut workflow_override: Option<String> = None;

    // Control commands.
    let find_member = |text: &str| -> Option<EligibleMember> {
      // Role/bot mentions already resolved by ID win over text matching.
      if let Some(k) = targets.first() {
        if let Some(m) = eligible.iter().find(|e| &e.key == k) {
          return Some(m.clone());
        }
      }
      let lower_text = text.to_lowercase();
      eligible
        .iter()
        .filter(|e| lower_text.contains(&format!("@{}", e.alias.to_lowercase())))
        .max_by_key(|e| e.alias.len())
        .cloned()
    };
    let cmd_owned = if content.starts_with('!') || content.starts_with('/') {
      Some(content[1..].to_string())
    } else {
      None
    };
    if let Some(cmd) = cmd_owned {
      let mut parts = cmd.splitn(2, char::is_whitespace);
      let name_raw = parts.next().unwrap_or("").to_lowercase();
      let name = name_raw.split('@').next().unwrap_or("").to_string();
      let rest = parts.next().unwrap_or("").trim().to_string();
      match name.as_str() {
        "daftar" | "members" | "list" => {
          let lines: Vec<String> = eligible
            .iter()
            .map(|e| format!("• @{} ({})", e.alias, e.key.kind))
            .collect();
          self.discord_send_plain(
            &channel_id,
            &format!("Members in {}:\n{}", group.name, lines.join("\n")),
          )
          .await;
          return;
        }
        "kuota" | "quota" => {
          let lines = {
            let st = self.inner.lock().await;
            eligible
              .iter()
              .map(|e| {
                if e.key.kind == "muse" {
                  if let Some(acc) = st.store.accounts.iter().find(|a| a.id == e.key.id) {
                    let q = acc
                      .quota_text
                      .clone()
                      .filter(|s| !s.is_empty())
                      .or_else(|| acc.quota_percent.map(|p| format!("{p}% remaining")))
                      .unwrap_or_else(|| "quota unknown".into());
                    return format!("• @{}: {}", e.alias, q);
                  }
                }
                format!("• @{}: external agent", e.alias)
              })
              .collect::<Vec<_>>()
          };
          self.discord_send_plain(&channel_id, &format!("Quota:\n{}", lines.join("\n")))
            .await;
          return;
        }
        "syncroles" => {
          match self.discord_sync_roles(app).await {
            Ok(msg) => self.discord_send_plain(&channel_id, &msg).await,
            Err(e) => {
              self.discord_send_plain(&channel_id, &format!("syncroles failed: {e}"))
                .await
            }
          }
          return;
        }
        "stop" => {
          if let Some(m) = find_member(&rest).or_else(|| find_member(&content)) {
            self.inner
              .lock()
              .await
              .discord_stop_members
              .insert(m.key.key_id());
            self.discord_send_plain(&channel_id, &format!("⏹ Stopping @{}…", m.alias))
              .await;
          } else {
            self.discord_send_plain(&channel_id, "Usage: !stop @member").await;
          }
          return;
        }
        "baru" | "new" | "newchat" => {
          if let Some(m) = find_member(&rest).or_else(|| find_member(&content)) {
            if m.key.kind == "muse" {
              if let Ok(label) = self.ensure_account_view(app, &m.key.id, false).await {
                if let Some(wv) = app.get_webview(&label) {
                  let _ = wv.navigate(Url::parse("https://muse.ai/").unwrap());
                }
              }
              let mut st = self.inner.lock().await;
              if let Some(g) = st.store.group_chats.iter_mut().find(|g| g.id == group.id) {
                g.thread_bindings.remove(&m.key.key_id());
              }
              st.group_context_synced
                .retain(|k, _| !k.ends_with(&m.key.key_id()));
            }
            self.discord_send_plain(
              &channel_id,
              &format!("🆕 New chat started for @{}", m.alias),
            )
            .await;
          } else {
            self.discord_send_plain(&channel_id, "Usage: !baru @member").await;
          }
          return;
        }
        "help" => {
          self.discord_send_plain(
            &channel_id,
            "Commands: !daftar · !kuota (/quota) · !syncroles · !stop @member · !baru @member\nGrup: !grup (daftar) · !grup <nama> (pindah) · !grup-baru <nama> · !grup-rename <nama>\nModes: !parallel <topic> · !review <topic> · !a2a <topic> · !semua <message> (/ prefix works too)\nMention @member / @semua to assign tasks; split tasks per mention works here too.",
          )
          .await;
          return;
        }
        "parallel" | "review" | "a2a" | "semua" => {
          if rest.is_empty() {
            self.discord_send_plain(&channel_id, &format!("Usage: !{name} <topic>")).await;
            return;
          }
          workflow_override = Some(match name.as_str() {
            "review" => "review".to_string(),
            "a2a" => "a2a_relay".to_string(),
            _ => "parallel".to_string(),
          });
          if name == "semua" {
            mention_all = true;
          }
          content = rest.clone();
        }
        _ => {}
      }
    }

    // Attachments: forward links + download locally for reference.
    let mut attachment_note = String::new();
    if let Some(atts) = data.get("attachments").and_then(|a| a.as_array()) {
      let dir = {
        let st = self.inner.lock().await;
        st.user_data_dir.join("discord-attachments")
      };
      for att in atts.iter().take(5) {
        let url = att.get("url").and_then(|u| u.as_str()).unwrap_or("");
        let fname = att
          .get("filename")
          .and_then(|f| f.as_str())
          .unwrap_or("attachment")
          .replace(['/', '\\'], "_");
        if url.is_empty() {
          continue;
        }
        let dest = dir.join(format!("{}-{}", now_ms(), fname));
        let saved = discord::download_attachment(url, &dest).await.ok();
        attachment_note.push_str(&format!(
          "\n[Discord attachment: {fname} {url}{}]",
          saved
            .map(|p| format!(" saved to {}", p.display()))
            .unwrap_or_default()
        ));
      }
    }

    let prompt = if content.is_empty() && !attachment_note.is_empty() {
      format!("Please look at the attached file(s).{attachment_note}")
    } else {
      format!("{content}{attachment_note}")
    };
    if prompt.trim().is_empty() {
      return;
    }
    // No explicit target: whole eligible set answers (group default),
    // unless this channel is mapped, then mapped members only.
    let target_members = if mention_all {
      Some(eligible.iter().map(|e| e.key.clone()).collect())
    } else if !targets.is_empty() {
      Some(targets.clone())
    } else if mapping.is_some() {
      Some(eligible.iter().map(|e| e.key.clone()).collect())
    } else {
      None
    };
    let downloads_before: HashSet<String> = {
      let st = self.inner.lock().await;
      st.downloads.iter().map(|d| d.id.clone()).collect()
    };
    let started_ms = now_ms();
    self.discord_log(
      app,
      format!("Discord message from {requester_name} in #{channel_id}: {}", prompt.chars().take(120).collect::<String>()),
    )
    .await;
    let authoritative = mention_all || !targets.is_empty() || mapping.is_some();
    // Split by exact markup positions in the raw Discord content.
    // Attachment note is appended to every assignment afterwards.
    let pre_split = if authoritative
      && !markups.is_empty()
      && workflow_override.is_none()
    {
      split_mention_tasks_by_markup(&content_raw, &markups).map(|parts| {
        parts
          .into_iter()
          .map(|(k, c)| (k, format!("{c}{attachment_note}")))
          .collect::<Vec<_>>()
      })
    } else {
      None
    };
    let reaction_receipts = {
      let st = self.inner.lock().await;
      st.store.discord_bridge.reaction_receipts
    };
    if reaction_receipts && !discord_message_id.is_empty() {
      let (main_token, _, _) = self.discord_tokens().await;
      if !main_token.is_empty() {
        let _ = discord::add_reaction(&main_token, &channel_id, &discord_message_id, "⏳").await;
      }
    }
    match self
      .send_group_message_jobs(
        app,
        group.id.clone(),
        prompt,
        target_members,
        None,
        true, // split tasks by mention
        authoritative,
        pre_split,
        workflow_override,
      )
      .await
    {
      Ok((_snap, jobs)) => {
        let mut handles = Vec::new();
        for (member, msg_id) in jobs {
          let mgr = Arc::clone(self);
          let a = app.clone();
          let gid = group.id.clone();
          let ch = channel_id.clone();
          let req = requester_id.clone();
          let dl = downloads_before.clone();
          handles.push(tokio::spawn(async move {
            mgr.discord_watch_job(a, gid, member, msg_id, ch, req, started_ms, dl)
              .await
          }));
        }
        if reaction_receipts && !discord_message_id.is_empty() {
          let mgr = Arc::clone(self);
          let ch = channel_id.clone();
          let mid = discord_message_id.clone();
          tokio::spawn(async move {
            let mut all_ok = true;
            for h in handles {
              match h.await {
                Ok(true) => {}
                _ => all_ok = false,
              }
            }
            let (main_token, _, _) = mgr.discord_tokens().await;
            if !main_token.is_empty() {
              let _ = discord::remove_own_reaction(&main_token, &ch, &mid, "⏳").await;
              let _ = discord::add_reaction(
                &main_token,
                &ch,
                &mid,
                if all_ok { "✅" } else { "❌" },
              )
              .await;
            }
          });
        }
      }
      Err(e) => {
        if reaction_receipts && !discord_message_id.is_empty() {
          let (main_token, _, _) = self.discord_tokens().await;
          if !main_token.is_empty() {
            let _ = discord::remove_own_reaction(&main_token, &channel_id, &discord_message_id, "⏳").await;
            let _ = discord::add_reaction(&main_token, &channel_id, &discord_message_id, "❌").await;
          }
        }
        self.discord_send_plain(&channel_id, &format!("⚠️ {e}")).await;
      }
    }
  }


  // ---------------------------------------------------------- Telegram Bridge

  pub async fn telegram_generation(&self) -> u64 {
    self.telegram.lock().await.generation
  }

  pub async fn telegram_log(&self, app: &AppHandle, line: String) {
    {
      let mut st = self.inner.lock().await;
      let ts = now_ms();
      st.telegram_state.log.push(format!("[{ts}] {line}"));
      let n = st.telegram_state.log.len();
      if n > 120 {
        st.telegram_state.log.drain(0..n - 120);
      }
    }
    self.emit_snapshot(app).await;
  }

  pub async fn telegram_on_ready(
    &self,
    app: &AppHandle,
    kind: telegram::TelegramBotKind,
    bot_id: String,
    bot_username: String,
  ) {
    match &kind {
      telegram::TelegramBotKind::Main => {
        self.telegram.lock().await.main_bot_user =
          Some((bot_id, bot_username.clone()));
        {
          let mut st = self.inner.lock().await;
          st.telegram_state.status = "connected".into();
          st.telegram_state.bot_username = Some(bot_username.clone());
          st.telegram_state.error = None;
        }
        self
          .telegram_log(app, format!("Telegram bot connected as @{bot_username}"))
          .await;
      }
      telegram::TelegramBotKind::Member(key_id) => {
        self
          .telegram
          .lock()
          .await
          .member_bot_users
          .insert(key_id.clone(), (bot_id, bot_username.clone()));
        {
          let mut st = self.inner.lock().await;
          if st.telegram_state.status != "connected" {
            st.telegram_state.status = "connected".into();
          }
          st.telegram_state
            .member_bots
            .insert(key_id.clone(), format!("@{bot_username}"));
          // Persist @username so Configure shows the autocomplete
          // handle and group dedup works on the next start.
          st.store
            .telegram_bridge
            .member_bot_usernames
            .insert(key_id.clone(), bot_username.clone());
          save_store_atomic(&st.store, &st.store_path);
        }
        self
          .telegram_log(
            app,
            format!("Telegram member bot {key_id} connected as @{bot_username}"),
          )
          .await;
      }
    }
  }

  async fn telegram_token(&self) -> (String, PathBuf) {
    let (main, _members, dir) = self.telegram_tokens().await;
    (main, dir)
  }

  /// (main token, member key_id -> token, user data dir), decrypted.
  async fn telegram_tokens(&self) -> (String, HashMap<String, String>, PathBuf) {
    let st = self.inner.lock().await;
    let dir = st.user_data_dir.clone();
    let main = discord::decrypt_token(&dir, &st.store.telegram_bridge.bot_token_enc)
      .unwrap_or_default();
    let mut members = HashMap::new();
    for (k, enc) in &st.store.telegram_bridge.member_bot_tokens_enc {
      if let Some(tok) = discord::decrypt_token(&dir, enc) {
        if !tok.is_empty() {
          members.insert(k.clone(), tok);
        }
      }
    }
    (main, members, dir)
  }

  /// Token to speak as a member: its own bot when configured, else
  /// the main bot. Returns (token, used_own_bot).
  async fn telegram_token_for_member(&self, member_key_id: &str) -> (String, bool) {
    let (main, members, _dir) = self.telegram_tokens().await;
    if let Some(tok) = members.get(member_key_id) {
      return (tok.clone(), true);
    }
    (main, false)
  }

  /// Token of the bot a poll loop belongs to.
  async fn telegram_token_for_kind(&self, kind: &telegram::TelegramBotKind) -> String {
    let (main, members, _dir) = self.telegram_tokens().await;
    match kind {
      telegram::TelegramBotKind::Main => main,
      telegram::TelegramBotKind::Member(key) => {
        members.get(key).cloned().unwrap_or_default()
      }
    }
  }

  async fn telegram_update_config(&self, _app: &AppHandle, arg: &Value) -> Result<(), String> {
    let mut st = self.inner.lock().await;
    let dir = st.user_data_dir.clone();
    let cfg = &mut st.store.telegram_bridge;
    if let Some(tok) = arg.get("botToken").and_then(|v| v.as_str()) {
      let tok = tok.trim();
      if tok == "__CLEAR__" {
        cfg.bot_token_enc.clear();
      } else if !tok.is_empty() {
        cfg.bot_token_enc = discord::encrypt_token(&dir, tok);
      }
    }
    if let Some(v) = arg.get("chatId").and_then(|v| v.as_str()) {
      cfg.chat_id = v.trim().to_string();
    }
    if let Some(v) = arg.get("groupId").and_then(|v| v.as_str()) {
      cfg.group_id = v.trim().to_string();
    }
    if let Some(v) = arg.get("streaming").and_then(|v| v.as_bool()) {
      cfg.streaming = v;
    }
    if let Some(v) = arg.get("notifyOnComplete").and_then(|v| v.as_bool()) {
      cfg.notify_on_complete = v;
    }
    if let Some(v) = arg.get("notifyThresholdSecs").and_then(|v| v.as_i64()) {
      cfg.notify_threshold_secs = v.clamp(0, 3600);
    }
    if let Some(v) = arg.get("autoConnect").and_then(|v| v.as_bool()) {
      cfg.auto_connect = v;
    }
    if let Some(obj) = arg.get("memberBotTokens").and_then(|v| v.as_object()) {
      for (k, v) in obj {
        let tok = v.as_str().unwrap_or("").trim();
        if tok == "__CLEAR__" {
          cfg.member_bot_tokens_enc.remove(k);
          cfg.member_bot_usernames.remove(k);
        } else if !tok.is_empty() {
          cfg.member_bot_tokens_enc
            .insert(k.clone(), discord::encrypt_token(&dir, tok));
        }
      }
    }
    Ok(())
  }

  async fn telegram_connect(self: &Arc<Self>, app: &AppHandle) -> Result<(), String> {
    let enabled = {
      let st = self.inner.lock().await;
      st.store.plugins.iter().any(|p| p.id == "builtin-telegram-bridge" && p.enabled)
    };
    if !enabled {
      return Err("Enable the Telegram Bridge plugin first".into());
    }
    let (main_token, member_tokens, _dir) = self.telegram_tokens().await;
    if main_token.is_empty() && member_tokens.is_empty() {
      return Err("No Telegram bot token configured".into());
    }
    let generation = {
      let mut rt = self.telegram.lock().await;
      rt.generation += 1;
      for t in rt.tasks.drain(..) {
        t.abort();
      }
      rt.member_bot_users.clear();
      rt.main_bot_user = None;
      rt.generation
    };
    {
      let mut st = self.inner.lock().await;
      st.telegram_state = TelegramBridgeState {
        status: "connecting".into(),
        ..TelegramBridgeState::default()
      };
      st.store.telegram_bridge.auto_connect = true;
      save_store_atomic(&st.store, &st.store_path);
    }
    self.emit_snapshot(app).await;
    let mut tasks = Vec::new();
    if !main_token.is_empty() {
      tasks.push(tokio::spawn(telegram::poll_loop(
        Arc::clone(self),
        app.clone(),
        main_token,
        telegram::TelegramBotKind::Main,
        generation,
      )));
    }
    for (key_id, tok) in member_tokens {
      tasks.push(tokio::spawn(telegram::poll_loop(
        Arc::clone(self),
        app.clone(),
        tok,
        telegram::TelegramBotKind::Member(key_id),
        generation,
      )));
    }
    self.telegram.lock().await.tasks = tasks;
    self.telegram_log(app, "Connecting to Telegram (long polling)…".into()).await;
    Ok(())
  }

  async fn telegram_disconnect(&self, app: &AppHandle) {
    {
      let mut rt = self.telegram.lock().await;
      rt.generation += 1;
      for t in rt.tasks.drain(..) {
        t.abort();
      }
      rt.member_bot_users.clear();
      rt.main_bot_user = None;
    }
    {
      let mut st = self.inner.lock().await;
      st.telegram_state.status = "disconnected".into();
      st.telegram_state.bot_username = None;
      st.telegram_state.member_bots.clear();
      st.store.telegram_bridge.auto_connect = false;
      save_store_atomic(&st.store, &st.store_path);
    }
    self.telegram_log(app, "Disconnected.".into()).await;
  }

  fn telegram_group_locked(st: &InnerState) -> Option<GroupChatRecord> {
    let gid = &st.store.telegram_bridge.group_id;
    if !gid.is_empty() {
      if let Some(g) = st.store.group_chats.iter().find(|g| &g.id == gid) {
        return Some(g.clone());
      }
    }
    if let Some(active) = &st.active_group_id {
      if let Some(g) = st.store.group_chats.iter().find(|g| &g.id == active) {
        return Some(g.clone());
      }
    }
    st.store.group_chats.first().cloned()
  }

  async fn telegram_send_plain(&self, chat_id: &str, content: &str) {
    let (token, _) = self.telegram_token().await;
    self.telegram_send_plain_with(&token, chat_id, content).await;
  }

  async fn telegram_send_plain_with(&self, token: &str, chat_id: &str, content: &str) {
    if token.is_empty() {
      return;
    }
    for chunk in discord::chunk_text(content, 4000) {
      let _ = telegram::send_message(token, chat_id, &chunk).await;
    }
  }

  async fn telegram_watch_job(
    self: Arc<Self>,
    app: AppHandle,
    group_id: String,
    member: EligibleMember,
    msg_id: String,
    chat_id: String,
    started_ms: i64,
    downloads_before: HashSet<String>,
  ) -> bool {
    let (streaming, notify, threshold) = {
      let st = self.inner.lock().await;
      let c = &st.store.telegram_bridge;
      (c.streaming, c.notify_on_complete, c.notify_threshold_secs)
    };
    // Prefer the member's own bot so replies in the same chat come
    // from its real @username; fall back to the main bot.
    let (token, own_bot) = self.telegram_token_for_member(&member.key.key_id()).await;
    if token.is_empty() {
      return false;
    }
    // Own bot already identifies the sender; main bot needs prefix.
    let prefix = if own_bot {
      String::new()
    } else {
      format!("@{}: ", member.alias)
    };
    let mut posted: Option<i64> = None;
    let mut last_sent = String::new();
    loop {
      tokio::time::sleep(Duration::from_millis(2500)).await;
      let (status, raw_content, error, msg_images) = {
        let st = self.inner.lock().await;
        match st
          .store
          .group_chats
          .iter()
          .find(|g| g.id == group_id)
          .and_then(|g| g.messages.iter().find(|m| m.id == msg_id))
        {
          Some(m) => (
            m.status.clone(),
            m.content.clone(),
            m.error.clone(),
            m.images.clone(),
          ),
          None => return false,
        }
      };
      let content = strip_ui_chrome(&raw_content);
      let done = status == "done" || status == "error" || status == "needs_auth";
      if !done {
        if streaming && !content.trim().is_empty() && content != last_sent {
          let preview: String = content.chars().take(3900).collect();
          let text = format!("{prefix}{preview} ▌");
          match posted {
            None => {
              if let Ok(mid) = telegram::send_message(&token, &chat_id, &text).await {
                posted = Some(mid);
                last_sent = content.clone();
              }
            }
            Some(mid) => {
              let _ = telegram::edit_message(&token, &chat_id, mid, &text).await;
              last_sent = content.clone();
            }
          }
        }
        continue;
      }
      // Inline images first via sendPhoto (fallback document), so
      // raw image markdown can be stripped from the text reply.
      let mut sent_images = 0usize;
      if status == "done" {
        let mut refs = msg_images.clone();
        for r in extract_image_refs(&content) {
          if !refs.iter().any(|x| x == &r) && refs.len() < 5 {
            refs.push(r);
          }
        }
        if !refs.is_empty() {
          let files = self
            .materialize_reply_images(&app, &member, &msg_id, &refs)
            .await;
          for f in files.iter().take(5) {
            let size = std::fs::metadata(f).map(|m| m.len()).unwrap_or(0);
            if size == 0 || size > 50 * 1024 * 1024 {
              continue;
            }
            let caption = format!("🖼️ from {}", member.alias);
            let sent = telegram::send_photo(&token, &chat_id, f, &caption).await.is_ok()
              || telegram::send_document(&token, &chat_id, f, &caption)
                .await
                .is_ok();
            if sent {
              sent_images += 1;
            }
          }
        }
      }
      let final_text = if status == "done" {
        let text = if sent_images > 0 {
          strip_image_markdown(&content)
        } else {
          content.clone()
        };
        if text.trim().is_empty() {
          if sent_images > 0 {
            String::new()
          } else {
            "(empty reply)".to_string()
          }
        } else {
          text
        }
      } else {
        format!("⚠️ {} failed: {}", member.alias, error.unwrap_or_else(|| status.clone()))
      };
      let chunks = if final_text.trim().is_empty() {
        Vec::new()
      } else {
        discord::chunk_text(&final_text, 3950)
      };
      if chunks.is_empty() {
        if let Some(mid) = posted {
          let _ = telegram::edit_message(&token, &chat_id, mid, "🖼️ (image sent above)").await;
        }
      }
      for (i, chunk) in chunks.iter().enumerate() {
        let text = format!("{prefix}{chunk}");
        if i == 0 {
          if let Some(mid) = posted {
            let _ = telegram::edit_message(&token, &chat_id, mid, &text).await;
            continue;
          }
        }
        let _ = telegram::send_message(&token, &chat_id, &text).await;
      }
      let new_files: Vec<PathBuf> = {
        let st = self.inner.lock().await;
        st.downloads
          .iter()
          .filter(|d| {
            d.status == "done"
              && !downloads_before.contains(&d.id)
              && d.updated_at_ms >= started_ms - 5000
          })
          .map(|d| PathBuf::from(&d.path))
          .filter(|p| p.exists())
          .collect()
      };
      for f in new_files.iter().take(5) {
        let size = std::fs::metadata(f).map(|m| m.len()).unwrap_or(0);
        if size > 0 && size <= 50 * 1024 * 1024 {
          let _ = telegram::send_document(
            &token,
            &chat_id,
            f,
            &format!("📎 output from {}", member.alias),
          )
          .await;
        }
      }
      let elapsed = (now_ms() - started_ms) / 1000;
      if notify && elapsed >= threshold {
        self
          .telegram_send_plain_with(
            &token,
            &chat_id,
            &format!("✅ {} finished ({elapsed}s)", member.alias),
          )
          .await;
      }
      return status == "done";
    }
  }

  pub async fn telegram_on_message(
    self: &Arc<Self>,
    app: &AppHandle,
    data: Value,
    kind: telegram::TelegramBotKind,
  ) {
    let chat_id = data
      .get("chat")
      .and_then(|c| c.get("id"))
      .and_then(|i| i.as_i64())
      .map(|i| i.to_string())
      .unwrap_or_default();
    if chat_id.is_empty() {
      return;
    }
    let from = data.get("from").cloned().unwrap_or(Value::Null);
    if from.get("is_bot").and_then(|b| b.as_bool()).unwrap_or(false) {
      return;
    }
    let chat_type = data
      .get("chat")
      .and_then(|c| c.get("type"))
      .and_then(|t| t.as_str())
      .unwrap_or_default()
      .to_string();
    let from_id = from
      .get("id")
      .and_then(|i| i.as_i64())
      .map(|i| i.to_string())
      .unwrap_or_default();
    let requester_name = from
      .get("first_name")
      .and_then(|u| u.as_str())
      .unwrap_or("Telegram user")
      .to_string();
    let telegram_message_id = data.get("message_id").and_then(|i| i.as_i64()).unwrap_or(0);
    let text = data
      .get("text")
      .and_then(|t| t.as_str())
      .or_else(|| data.get("caption").and_then(|t| t.as_str()))
      .unwrap_or_default()
      .trim()
      .to_string();

    // Token of the bot that received this message: replies,
    // reactions, and attachment downloads use the same bot.
    let origin_token = self.telegram_token_for_kind(&kind).await;
    let member_key: Option<String> = match &kind {
      telegram::TelegramBotKind::Member(key) => Some(key.clone()),
      telegram::TelegramBotKind::Main => None,
    };
    let (cfg_chat, group, mut bot_usernames) = {
      let st = self.inner.lock().await;
      if !st.store.plugins.iter().any(|p| p.id == "builtin-telegram-bridge" && p.enabled) {
        return;
      }
      (
        st.store.telegram_bridge.chat_id.clone(),
        Self::telegram_group_locked(&st),
        st.store.telegram_bridge.member_bot_usernames.clone(),
      )
    };
    // Runtime usernames (fresh from getMe) win over persisted ones.
    for (key, (_id, username)) in self.telegram.lock().await.member_bot_users.clone() {
      bot_usernames.insert(key, username);
    }
    // Access control: only the configured chat ID is accepted.
    if cfg_chat.is_empty() {
      self.telegram_log(
        app,
        format!("Telegram message from {requester_name}, chat ID {chat_id} — set this Chat ID in Telegram Bridge Configure to accept it."),
      )
      .await;
      if text.starts_with("/start") {
        self.telegram_send_plain_with(
          &origin_token,
          &chat_id,
          &format!("Halo {requester_name}! Chat ID kamu: {chat_id}\nMasukkan ID ini di Muse Switcher → Extensions → Plugins → Telegram Bridge → Configure → Chat ID, lalu Save."),
        )
        .await;
      }
      return;
    }
    // Configured chat ID is the access control. A private chat with
    // a member bot has chat_id == your user id, so it is accepted
    // when that matches the configured ID; a configured group ID
    // accepts that group (member bots act there on @username).
    let chat_accepted =
      chat_id == cfg_chat || (chat_type == "private" && from_id == cfg_chat);
    if !chat_accepted {
      self.telegram_log(app, format!("Ignored Telegram message from unconfigured chat {chat_id}"))
        .await;
      return;
    }
    // Remote group commands (/grup, /grup_baru, /grup_rename) run
    // before the group/eligible requirements so /grup_baru also
    // works when no group exists yet, and from a member bot whose
    // account is not in the current group. Dedup in group chats:
    // a mentioned member bot owns it, else the main bot, else the
    // member bot with the smallest key_id (exactly one execution).
    if Self::parse_group_command(&text).is_some() {
      let owner = if chat_type == "private" {
        true
      } else {
        let lower = text.to_lowercase();
        let mentioned: Vec<String> = bot_usernames
          .iter()
          .filter(|(_k, username)| {
            !username.is_empty() && lower.contains(&format!("@{}", username.to_lowercase()))
          })
          .map(|(k, _u)| k.clone())
          .collect();
        match &kind {
          telegram::TelegramBotKind::Main => mentioned.is_empty(),
          telegram::TelegramBotKind::Member(key) => {
            if mentioned.contains(key) {
              true
            } else if !mentioned.is_empty() {
              false
            } else {
              let (main_token, member_tokens, _dir) = self.telegram_tokens().await;
              main_token.is_empty() && member_tokens.keys().min() == Some(key)
            }
          }
        }
      };
      if owner {
        if let Some(reply) = self.bridge_group_command(app, "telegram", &text).await {
          self.telegram_send_plain_with(&origin_token, &chat_id, &reply).await;
        }
      }
      return;
    }
    let Some(group) = group else {
      self.telegram_send_plain_with(&origin_token, &chat_id, "No group chat exists in Muse Switcher yet.").await;
      return;
    };
    let eligible = {
      let st = self.inner.lock().await;
      Self::eligible_members_locked(&st, &group)
    };
    if eligible.is_empty() {
      self.telegram_send_plain_with(&origin_token, &chat_id, "No eligible Muse members in this group.").await;
      return;
    }

    let self_member: Option<EligibleMember> = member_key.as_ref().and_then(|key| {
      eligible.iter().find(|e| &e.key.key_id() == key).cloned()
    });
    if member_key.is_some() && self_member.is_none() {
      self
        .telegram_log(
          app,
          format!(
            "Telegram {} is not a member of group {}; ignored",
            kind.label(),
            group.name
          ),
        )
        .await;
      return;
    }
    // Group dedup: main + member bots in one group all see the same
    // message. @alias/@semua mentions are owned by the main bot
    // (split tasks); a bare @member_bot_username mention is owned by
    // that member bot; plain group messages are owned by main.
    // Member bots otherwise act in their private chat.
    let lower_text = text.to_lowercase();
    let mentioned_bot_keys: Vec<String> = bot_usernames
      .iter()
      .filter(|(_k, username)| {
        !username.is_empty()
          && lower_text.contains(&format!("@{}", username.to_lowercase()))
      })
      .map(|(k, _u)| k.clone())
      .collect();
    let alias_parsed = parse_at_mentions(&text, &eligible);
    let has_alias_mention = alias_parsed.mention_all || !alias_parsed.keys.is_empty();
    if chat_type != "private" {
      match &kind {
        telegram::TelegramBotKind::Main => {
          if !mentioned_bot_keys.is_empty() && !has_alias_mention {
            return; // the mentioned member bot owns this message
          }
        }
        telegram::TelegramBotKind::Member(key) => {
          if !mentioned_bot_keys.contains(key) || has_alias_mention {
            return; // main bot (or another member bot) owns it
          }
        }
      }
    }

    let mut dispatch_text = text.clone();
    // Strip this bot's own @username so the task text stays clean.
    if let Some(key) = &member_key {
      if let Some(username) = bot_usernames.get(key) {
        let needle = format!("@{username}");
        let mut cleaned = String::new();
        let mut rest = dispatch_text.as_str();
        loop {
          let lower_rest = rest.to_lowercase();
          match lower_rest.find(&needle.to_lowercase()) {
            Some(pos) => {
              cleaned.push_str(&rest[..pos]);
              rest = &rest[pos + needle.len()..];
            }
            None => {
              cleaned.push_str(rest);
              break;
            }
          }
        }
        dispatch_text = cleaned.trim().to_string();
      }
    }
    let mut workflow_override: Option<String> = None;
    let mut force_all = false;
    // Commands: !daftar / /daftar etc. (strip @botname suffix).
    let cmd_text = dispatch_text.trim_start_matches(['!', '/']).to_string();
    let is_command = dispatch_text.starts_with('!') || dispatch_text.starts_with('/');
    if is_command {
      let mut parts = cmd_text.splitn(2, char::is_whitespace);
      let name_raw = parts.next().unwrap_or("").to_lowercase();
      let name = name_raw.split('@').next().unwrap_or("").to_string();
      let rest = parts.next().unwrap_or("").trim().to_string();
      let find_member = |t: &str| -> Option<EligibleMember> {
        let parsed = parse_at_mentions(t, &eligible);
        if let Some(k) = parsed.keys.first() {
          if let Some(m) = eligible.iter().find(|e| &e.key == k) {
            return Some(m.clone());
          }
        }
        let lower = t.to_lowercase();
        eligible
          .iter()
          .filter(|e| lower.contains(&e.alias.to_lowercase()))
          .max_by_key(|e| e.alias.len())
          .cloned()
      };
      match name.as_str() {
        "start" | "help" => {
          self.telegram_send_plain_with(
            &origin_token,
            &chat_id,
            "Commands: /daftar · /kuota (/quota) · /stop @member · /baru @member\nGrup: /grup (daftar) · /grup <nama> (pindah) · /grup_baru <nama> · /grup_rename <nama>\nModes: /parallel <topik> · /review <topik> · /a2a <topik> · /semua <pesan>\nMention @member / @semua to assign tasks; split tasks per mention works here too.",
          )
          .await;
          return;
        }
        "daftar" | "members" | "list" => {
          let lines: Vec<String> = eligible
            .iter()
            .map(|e| match bot_usernames.get(&e.key.key_id()) {
              Some(username) => format!("• @{} (@{username})", e.alias),
              None => format!("• @{} ({})", e.alias, e.key.kind),
            })
            .collect();
          self.telegram_send_plain_with(&origin_token, &chat_id, &format!("Members in {}:\n{}", group.name, lines.join("\n")))
            .await;
          return;
        }
        "kuota" | "quota" => {
          let lines = {
            let st = self.inner.lock().await;
            eligible
              .iter()
              .map(|e| {
                if e.key.kind == "muse" {
                  if let Some(acc) = st.store.accounts.iter().find(|a| a.id == e.key.id) {
                    let q = acc
                      .quota_text
                      .clone()
                      .filter(|s| !s.is_empty())
                      .or_else(|| acc.quota_percent.map(|p| format!("{p}% remaining")))
                      .unwrap_or_else(|| "quota unknown".into());
                    return format!("• @{}: {}", e.alias, q);
                  }
                }
                format!("• @{}: external agent", e.alias)
              })
              .collect::<Vec<_>>()
          };
          self.telegram_send_plain_with(&origin_token, &chat_id, &format!("Quota:\n{}", lines.join("\n"))).await;
          return;
        }
        "stop" => {
          if let Some(m) = find_member(&rest).or_else(|| self_member.clone()) {
            self.inner.lock().await.discord_stop_members.insert(m.key.key_id());
            self.telegram_send_plain_with(&origin_token, &chat_id, &format!("⏹ Stopping @{}…", m.alias)).await;
          } else {
            self.telegram_send_plain_with(&origin_token, &chat_id, "Usage: !stop @member").await;
          }
          return;
        }
        "baru" | "new" | "newchat" => {
          if let Some(m) = find_member(&rest).or_else(|| self_member.clone()) {
            if m.key.kind == "muse" {
              if let Ok(label) = self.ensure_account_view(app, &m.key.id, false).await {
                if let Some(wv) = app.get_webview(&label) {
                  let _ = wv.navigate(Url::parse("https://muse.ai/").unwrap());
                }
              }
              let mut st = self.inner.lock().await;
              if let Some(g) = st.store.group_chats.iter_mut().find(|g| g.id == group.id) {
                g.thread_bindings.remove(&m.key.key_id());
              }
              st.group_context_synced.retain(|k, _| !k.ends_with(&m.key.key_id()));
            }
            self.telegram_send_plain_with(&origin_token, &chat_id, &format!("🆕 New chat started for @{}", m.alias))
              .await;
          } else {
            self.telegram_send_plain_with(&origin_token, &chat_id, "Usage: !baru @member").await;
          }
          return;
        }
        "parallel" | "review" | "a2a" | "semua" => {
          if rest.is_empty() {
            self.telegram_send_plain_with(&origin_token, &chat_id, &format!("Usage: /{name} <topik>")).await;
            return;
          }
          workflow_override = Some(match name.as_str() {
            "review" => "review".to_string(),
            "a2a" => "a2a_relay".to_string(),
            _ => "parallel".to_string(),
          });
          if name == "semua" {
            force_all = true;
          }
          dispatch_text = rest.clone();
        }
        _ => {}
      }
    }

    // Attachments: photo (largest) / document.
    let mut attachment_note = String::new();
    let token = origin_token.clone();
    let mut file_refs: Vec<(String, String)> = Vec::new(); // (file_id, filename)
    if let Some(photos) = data.get("photo").and_then(|p| p.as_array()) {
      if let Some(best) = photos.last() {
        if let Some(fid) = best.get("file_id").and_then(|f| f.as_str()) {
          file_refs.push((fid.to_string(), "photo.jpg".into()));
        }
      }
    }
    if let Some(doc) = data.get("document") {
      if let Some(fid) = doc.get("file_id").and_then(|f| f.as_str()) {
        let fname = doc
          .get("file_name")
          .and_then(|f| f.as_str())
          .unwrap_or("document")
          .replace(['/', '\\'], "_");
        file_refs.push((fid.to_string(), fname));
      }
    }
    for (fid, fname) in file_refs.iter().take(5) {
      if let Ok(fpath) = telegram::get_file_path(&token, fid).await {
        let url = telegram::file_download_url(&token, &fpath);
        let dir = {
          let st = self.inner.lock().await;
          st.user_data_dir.join("telegram-attachments")
        };
        let dest = dir.join(format!("{}-{}", now_ms(), fname));
        let saved = discord::download_attachment(&url, &dest).await.ok();
        // Never put the bot-token URL in the prompt.
        attachment_note.push_str(&format!(
          "\n[Telegram attachment: {fname}{}]",
          saved.map(|p| format!(" saved to {}", p.display())).unwrap_or_default()
        ));
      }
    }

    let prompt = if dispatch_text.is_empty() && !attachment_note.is_empty() {
      format!("Please look at the attached file(s).{attachment_note}")
    } else {
      format!("{dispatch_text}{attachment_note}")
    };
    if prompt.trim().is_empty() {
      return;
    }
    let parsed = parse_at_mentions(&dispatch_text, &eligible);
    let mut split_by_mention = true;
    let target_members = if parsed.mention_all || force_all {
      Some(eligible.iter().map(|e| e.key.clone()).collect())
    } else if workflow_override.is_some() {
      // Collaboration modes: mentioned members (this bot's member
      // always included), or everyone when nobody is mentioned.
      if parsed.keys.is_empty() {
        Some(eligible.iter().map(|e| e.key.clone()).collect())
      } else {
        let mut keys = parsed.keys.clone();
        if let Some(me) = &self_member {
          if !keys.contains(&me.key) {
            keys.push(me.key.clone());
          }
        }
        Some(keys)
      }
    } else if let Some(me) = &self_member {
      // Plain message to a member bot: only that member answers,
      // @mentions of others stay plain task text (no split).
      split_by_mention = false;
      Some(vec![me.key.clone()])
    } else if !parsed.keys.is_empty() {
      Some(parsed.keys.clone())
    } else {
      None
    };
    let authoritative = target_members.is_some();
    let downloads_before: HashSet<String> = {
      let st = self.inner.lock().await;
      st.downloads.iter().map(|d| d.id.clone()).collect()
    };
    let started_ms = now_ms();
    self.telegram_log(
      app,
      format!(
        "Telegram message via {} from {requester_name}: {}",
        kind.label(),
        prompt.chars().take(120).collect::<String>()
      ),
    )
    .await;
    if telegram_message_id != 0 && !token.is_empty() {
      let _ = telegram::set_message_reaction(&token, &chat_id, telegram_message_id, "⏳").await;
    }
    match self
      .send_group_message_jobs(app, group.id.clone(), prompt, target_members, None, split_by_mention, authoritative, None, workflow_override)
      .await
    {
      Ok((_snap, jobs)) => {
        let mut handles = Vec::new();
        for (member, msg_id) in jobs {
          let mgr = Arc::clone(self);
          let a = app.clone();
          let gid = group.id.clone();
          let ch = chat_id.clone();
          let dl = downloads_before.clone();
          handles.push(tokio::spawn(async move {
            mgr.telegram_watch_job(a, gid, member, msg_id, ch, started_ms, dl).await
          }));
        }
        if telegram_message_id != 0 {
          let mgr = Arc::clone(self);
          let ch = chat_id.clone();
          let reaction_token = origin_token.clone();
          tokio::spawn(async move {
            let mut all_ok = true;
            for h in handles {
              match h.await {
                Ok(true) => {}
                _ => all_ok = false,
              }
            }
            if !reaction_token.is_empty() {
              let _ = telegram::set_message_reaction(
                &reaction_token,
                &ch,
                telegram_message_id,
                if all_ok { "✅" } else { "❌" },
              )
              .await;
            }
          });
        }
      }
      Err(e) => {
        if telegram_message_id != 0 && !token.is_empty() {
          let _ = telegram::set_message_reaction(&token, &chat_id, telegram_message_id, "❌").await;
        }
        self.telegram_send_plain_with(&origin_token, &chat_id, &format!("⚠️ {e}")).await;
      }
    }
  }

  // ------------------------------------------------- Discord sensitive approval

  /// Drain page-side sensitive approval queues and post Discord
  /// Setuju/Tolak buttons. No-op until approver + channel + token set.
  pub async fn drain_sensitive_approvals(self: &Arc<Self>, app: &AppHandle) {
    let (enabled, approver, channel_id, tg_chat_id, tg_enabled) = {
      let st = self.inner.lock().await;
      (
        st.store.discord_bridge.sensitive_approval
          && st.store.plugins.iter().any(|p| p.id == "builtin-discord-bridge" && p.enabled),
        st.store.discord_bridge.approver_user_id.clone(),
        st.store.discord_bridge.channel_id.clone(),
        st.store.telegram_bridge.chat_id.clone(),
        st.store.plugins.iter().any(|p| p.id == "builtin-telegram-bridge" && p.enabled),
      )
    };
    let (main_token, _, _) = self.discord_tokens().await;
    let (tg_main_token, tg_member_tokens, _) = self.telegram_tokens().await;
    let discord_ready = enabled && !approver.is_empty() && !channel_id.is_empty() && !main_token.is_empty();
    let telegram_ready = tg_enabled
      && !tg_chat_id.is_empty()
      && (!tg_main_token.is_empty() || !tg_member_tokens.is_empty());
    if !discord_ready && !telegram_ready {
      return;
    }
    let targets: Vec<(String, String, String)> = {
      let st = self.inner.lock().await;
      st.warm_pool
        .iter()
        .filter(|(_, e)| e.ready)
        .map(|(id, e)| {
          let alias = st
            .store
            .accounts
            .iter()
            .find(|a| &a.id == id)
            .map(|a| a.short_name())
            .unwrap_or_else(|| id.clone());
          (id.clone(), e.webview_label.clone(), alias)
        })
        .collect()
    };
    for (account_id, label, alias) in targets {
      let Some(wv) = app.get_webview(&label) else { continue };
      let js = "JSON.stringify((typeof window.__museSensitiveApprovalDrain === 'function') ? window.__museSensitiveApprovalDrain() : [])";
      let Some(val) = Self::eval_json(&wv, js).await else { continue };
      let items: Vec<Value> = match val.as_str() {
        Some(raw) => serde_json::from_str(raw).unwrap_or_default(),
        None => val.as_array().cloned().unwrap_or_default(),
      };
      for item in items {
        let card_id = item.get("id").and_then(|v| v.as_str()).unwrap_or_default().to_string();
        if card_id.is_empty() {
          continue;
        }
        let category = item.get("category").and_then(|v| v.as_str()).unwrap_or("other").to_string();
        let summary: String = item
          .get("text")
          .and_then(|v| v.as_str())
          .unwrap_or_default()
          .chars()
          .filter(|c| !c.is_control() || *c == '\n')
          .take(600)
          .collect();
        let approval_id = uuid::Uuid::new_v4().to_string();
        let content = format!(
          "🛑 **Persetujuan tindakan sensitif** ({category})\nAkun: @{alias}\n```\n{}\n```\n<@{approver}> tekan ✅ Setuju atau ❌ Tolak (kedaluwarsa 5 menit).",
          summary.replace("```", "'''")
        );
        let discord_post = if discord_ready {
          discord::send_approval_message(&main_token, &channel_id, &content, &approval_id).await
        } else {
          Err("discord approval not configured".into())
        };
        let tg_content = format!(
          "🛑 Persetujuan tindakan sensitif ({category})\nAkun: @{alias}\n{}\nTekan ✅ Setuju atau ❌ Tolak (kedaluwarsa 5 menit).",
          summary.chars().take(600).collect::<String>()
        );
        // Prefer the account's own Telegram bot for its approval
        // buttons; the callback then arrives on that bot's poll loop.
        let tg_bot_key = format!("muse:{account_id}");
        let (tg_token, tg_own_bot) = match tg_member_tokens.get(&tg_bot_key) {
          Some(tok) => (tok.clone(), true),
          None => (tg_main_token.clone(), false),
        };
        let telegram_post = if telegram_ready && !tg_token.is_empty() {
          telegram::send_approval_message(&tg_token, &tg_chat_id, &tg_content, &approval_id).await
        } else {
          Err("telegram approval not configured".into())
        };
        let message_id = discord_post.unwrap_or_default();
        let telegram_message_id = telegram_post.unwrap_or(0);
        if message_id.is_empty() && telegram_message_id == 0 {
          self.discord_log(app, "Approval message failed on Discord and Telegram".into()).await;
          continue;
        }
        {
          let mut st = self.inner.lock().await;
          st.pending_approvals.insert(
            approval_id.clone(),
            PendingApproval {
              account_id: account_id.clone(),
              card_id: card_id.clone(),
              category: category.clone(),
              summary: summary.clone(),
              channel_id: channel_id.clone(),
              message_id: message_id.clone(),
              telegram_chat_id: tg_chat_id.clone(),
              telegram_message_id,
              telegram_bot_key: if tg_own_bot { Some(tg_bot_key.clone()) } else { None },
              created_ms: now_ms(),
            },
          );
        }
        self.discord_log(app, format!("Sensitive approval requested ({category}) for @{alias}"))
          .await;
        // Timeout: auto-reject after 5 minutes.
        let mgr = Arc::clone(self);
        let a = app.clone();
        tokio::spawn(async move {
          tokio::time::sleep(Duration::from_secs(300)).await;
          let pending = {
            let mut st = mgr.inner.lock().await;
            st.pending_approvals.remove(&approval_id)
          };
          if let Some(p) = pending {
            mgr.decide_sensitive_approval(&a, &p, false, "timeout").await;
          }
        });
      }
    }
  }

  async fn decide_sensitive_approval(
    &self,
    app: &AppHandle,
    p: &PendingApproval,
    approve: bool,
    decided_by: &str,
  ) {
    // Click approve/reject in the account webview.
    let label = {
      let st = self.inner.lock().await;
      st.warm_pool.get(&p.account_id).map(|e| e.webview_label.clone())
    };
    let mut clicked = false;
    if let Some(label) = label {
      if let Some(wv) = app.get_webview(&label) {
        let js = format!(
          "JSON.stringify((typeof window.__museSensitiveApprovalDecide === 'function') ? !!window.__museSensitiveApprovalDecide({}, {}) : false)",
          serde_json::to_string(&p.card_id).unwrap_or_else(|_| "\"\"".into()),
          if approve { "true" } else { "false" }
        );
        if let Some(v) = Self::eval_json(&wv, &js).await {
          clicked = v.as_bool().unwrap_or(false)
            || v.as_str().map(|s| s == "true").unwrap_or(false);
        }
      }
    }
    let verdict = if approve { "✅ Disetujui" } else { "❌ Ditolak" };
    let (main_token, _, _) = self.discord_tokens().await;
    if !main_token.is_empty() && !p.message_id.is_empty() {
      let content = format!(
        "🛑 **Persetujuan tindakan sensitif** ({})\n```\n{}\n```\n{verdict} oleh {decided_by}{}",
        p.category,
        p.summary.replace("```", "'''").chars().take(600).collect::<String>(),
        if clicked { "" } else { " (kartu tidak ditemukan lagi di aplikasi)" }
      );
      let _ = discord::edit_message_components(&main_token, &p.channel_id, &p.message_id, &content)
        .await;
    }
    if p.telegram_message_id != 0 && !p.telegram_chat_id.is_empty() {
      // Edit with the bot that posted the buttons.
      let (tg_main, tg_members, _) = self.telegram_tokens().await;
      let tg_token = match &p.telegram_bot_key {
        Some(key) => tg_members.get(key).cloned().unwrap_or_default(),
        None => tg_main,
      };
      if !tg_token.is_empty() {
        let content = format!(
          "🛑 Persetujuan tindakan sensitif ({})\n{}\n{verdict} oleh {decided_by}{}",
          p.category,
          p.summary.chars().take(600).collect::<String>(),
          if clicked { "" } else { " (kartu tidak ditemukan lagi di aplikasi)" }
        );
        let _ = telegram::edit_message_remove_keyboard(
          &tg_token,
          &p.telegram_chat_id,
          p.telegram_message_id,
          &content,
        )
        .await;
      }
    }
    {
      let mut st = self.inner.lock().await;
      let alias = st
        .store
        .accounts
        .iter()
        .find(|a| a.id == p.account_id)
        .map(|a| a.short_name())
        .unwrap_or_else(|| p.account_id.clone());
      st.store.auto_approve_log.push(AutoApproveLogEntry {
        id: uuid::Uuid::new_v4().to_string(),
        account_id: p.account_id.clone(),
        alias,
        at_ms: now_ms(),
        label: format!("Discord approval {}: {}", if approve { "approved" } else { "rejected" }, p.category),
        mode: Some("discord-approval".into()),
      });
      let len = st.store.auto_approve_log.len();
      if len > 100 {
        st.store.auto_approve_log.drain(0..len - 100);
      }
      save_store_atomic(&st.store, &st.store_path);
    }
    self.discord_log(
      app,
      format!("Sensitive approval {} ({}) by {decided_by}, clicked={clicked}", if approve { "approved" } else { "rejected" }, p.category),
    )
    .await;
  }

  pub async fn discord_on_interaction(self: &Arc<Self>, app: &AppHandle, data: Value) {
    let custom_id = data
      .get("data")
      .and_then(|d| d.get("custom_id"))
      .and_then(|c| c.as_str())
      .unwrap_or_default()
      .to_string();
    let (approve, approval_id) = if let Some(id) = custom_id.strip_prefix("muse-approve:") {
      (true, id.to_string())
    } else if let Some(id) = custom_id.strip_prefix("muse-reject:") {
      (false, id.to_string())
    } else {
      return;
    };
    let interaction_id = data.get("id").and_then(|i| i.as_str()).unwrap_or_default().to_string();
    let interaction_token =
      data.get("token").and_then(|t| t.as_str()).unwrap_or_default().to_string();
    let user = data
      .get("member")
      .and_then(|m| m.get("user"))
      .or_else(|| data.get("user"))
      .cloned()
      .unwrap_or(Value::Null);
    let user_id = user.get("id").and_then(|i| i.as_str()).unwrap_or_default().to_string();
    let username = user.get("username").and_then(|u| u.as_str()).unwrap_or("?").to_string();
    let (main_token, _, _) = self.discord_tokens().await;
    let approver = {
      let st = self.inner.lock().await;
      st.store.discord_bridge.approver_user_id.clone()
    };
    // Respond fast (Discord ~3s limit), ephemeral.
    if approver.is_empty() || user_id != approver {
      if !main_token.is_empty() {
        let _ = discord::interaction_respond(
          &main_token,
          &interaction_id,
          &interaction_token,
          "⛔ Hanya approver yang terdaftar yang bisa memutuskan.",
          true,
        )
        .await;
      }
      self.discord_log(app, format!("Approval button pressed by non-approver {username} ({user_id}); ignored"))
        .await;
      return;
    }
    let pending = {
      let mut st = self.inner.lock().await;
      st.pending_approvals.remove(&approval_id)
    };
    let Some(p) = pending else {
      if !main_token.is_empty() {
        let _ = discord::interaction_respond(
          &main_token,
          &interaction_id,
          &interaction_token,
          "Persetujuan ini sudah diproses atau kedaluwarsa.",
          true,
        )
        .await;
      }
      return;
    };
    if !main_token.is_empty() {
      let _ = discord::interaction_respond(
        &main_token,
        &interaction_id,
        &interaction_token,
        if approve { "✅ Disetujui, menjalankan…" } else { "❌ Ditolak." },
        true,
      )
      .await;
    }
    self.decide_sensitive_approval(app, &p, approve, &format!("<@{user_id}>")).await;
  }


  pub async fn telegram_on_callback(
    self: &Arc<Self>,
    app: &AppHandle,
    data: Value,
    kind: telegram::TelegramBotKind,
  ) {
    let callback_id = data.get("id").and_then(|i| i.as_str()).unwrap_or_default().to_string();
    let callback_data = data.get("data").and_then(|d| d.as_str()).unwrap_or_default().to_string();
    let (approve, approval_id) = if let Some(id) = callback_data.strip_prefix("muse-approve:") {
      (true, id.to_string())
    } else if let Some(id) = callback_data.strip_prefix("muse-reject:") {
      (false, id.to_string())
    } else {
      return;
    };
    let from = data.get("from").cloned().unwrap_or(Value::Null);
    let from_id = from.get("id").and_then(|i| i.as_i64()).map(|i| i.to_string()).unwrap_or_default();
    let chat_id = data
      .get("message")
      .and_then(|m| m.get("chat"))
      .and_then(|c| c.get("id"))
      .and_then(|i| i.as_i64())
      .map(|i| i.to_string())
      .unwrap_or_default();
    let cfg_chat = {
      let st = self.inner.lock().await;
      st.store.telegram_bridge.chat_id.clone()
    };
    // Answer via the bot whose buttons were pressed.
    let tg_token = self.telegram_token_for_kind(&kind).await;
    // Approver = configured chat/user id. In a private chat from_id ==
    // chat_id == configured id; group chats require from_id to match
    // the configured id (set Chat ID to your user id to approve there,
    // but then group messages are not accepted — private chat is the
    // supported approval surface).
    if cfg_chat.is_empty() || from_id != cfg_chat {
      if !tg_token.is_empty() {
        let _ = telegram::answer_callback_query(
          &tg_token,
          &callback_id,
          "⛔ Hanya approver yang terdaftar yang bisa memutuskan.",
        )
        .await;
      }
      self.telegram_log(app, format!("Approval button pressed by non-approver {from_id} in chat {chat_id}; ignored"))
        .await;
      return;
    }
    let pending = {
      let mut st = self.inner.lock().await;
      st.pending_approvals.remove(&approval_id)
    };
    let Some(p) = pending else {
      if !tg_token.is_empty() {
        let _ = telegram::answer_callback_query(
          &tg_token,
          &callback_id,
          "Persetujuan ini sudah diproses atau kedaluwarsa.",
        )
        .await;
      }
      return;
    };
    if !tg_token.is_empty() {
      let _ = telegram::answer_callback_query(
        &tg_token,
        &callback_id,
        if approve { "✅ Disetujui, menjalankan…" } else { "❌ Ditolak." },
      )
      .await;
    }
    self.decide_sensitive_approval(app, &p, approve, &format!("Telegram {from_id}")).await;
  }

}
