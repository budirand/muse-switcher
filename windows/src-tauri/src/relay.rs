use crate::manager::AppManager;
use crate::models::{now_ms, RelayConfig, RelayState};
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use rand::RngCore;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Manager};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;

static RELAY_GEN: AtomicU64 = AtomicU64::new(0);

fn discover_lan_ipv4_addresses() -> Vec<String> {
  let mut ranked: Vec<(i32, String)> = Vec::new();
  let mut seen = HashSet::new();
  if let Ok(ifas) = local_ip_address::list_afinet_netifas() {
    for (name, ip) in ifas {
      if let IpAddr::V4(v4) = ip {
        if v4.is_loopback() || v4.is_link_local() || v4.is_unspecified() {
          continue;
        }
        let s = v4.to_string();
        if !seen.insert(s.clone()) {
          continue;
        }
        let low = name.to_lowercase();
        let mut score = 50;
        if low.contains("wi-fi") || low.contains("wlan") || low.contains("ethernet") || low == "en0" {
          score = 95;
        } else if s.starts_with("100.") {
          score = 88;
        } else if s.starts_with("192.168.") {
          score = 85;
        } else if s.starts_with("10.") {
          score = 80;
        }
        ranked.push((score, s));
      }
    }
  }
  ranked.sort_by(|a, b| b.0.cmp(&a.0));
  ranked.into_iter().map(|(_, ip)| ip).collect()
}

fn build_remote_pair_url(cfg: &RelayConfig) -> Option<String> {
  let raw = cfg.relay_url.trim();
  if raw.is_empty() {
    return None;
  }
  let base = if cfg.mobile_base_url.trim().is_empty() {
    "https://fallahibagaskara.github.io/muse-switcher/mobile/"
  } else {
    cfg.mobile_base_url.trim()
  };
  let norm_base = if base.ends_with('/') {
    base.to_string()
  } else {
    format!("{base}/")
  };
  let enc_relay = url::form_urlencoded::byte_serialize(raw.as_bytes()).collect::<String>();
  let enc_room = url::form_urlencoded::byte_serialize(cfg.room_id.as_bytes()).collect::<String>();
  let enc_key = url::form_urlencoded::byte_serialize(cfg.e2ee_key.as_bytes()).collect::<String>();
  Some(format!("{norm_base}#relay={enc_relay}&room={enc_room}&key={enc_key}"))
}

fn resolve_mobile_dist_dir(app: &AppHandle) -> PathBuf {
  if let Ok(res_dir) = app.path().resource_dir() {
    let cand = res_dir.join("mobile");
    if cand.join("index.html").exists() {
      return cand;
    }
  }
  if let Ok(cwd) = std::env::current_dir() {
    for rel in ["dist-mobile", "../dist-mobile", "docs/mobile", "../docs/mobile"] {
      let cand = cwd.join(rel);
      if cand.join("index.html").exists() {
        return cand;
      }
    }
  }
  PathBuf::from("dist-mobile")
}

fn constant_time_eq(a: &str, b: &str) -> bool {
  let ab = a.as_bytes();
  let bb = b.as_bytes();
  if ab.len() != bb.len() || ab.is_empty() {
    return false;
  }
  let mut diff: u8 = 0;
  for (x, y) in ab.iter().zip(bb.iter()) {
    diff |= x ^ y;
  }
  diff == 0
}

fn mime_type(path: &Path) -> &'static str {
  match path
    .extension()
    .and_then(|e| e.to_str())
    .unwrap_or("")
    .to_ascii_lowercase()
    .as_str()
  {
    "html" => "text/html; charset=utf-8",
    "js" | "mjs" => "application/javascript; charset=utf-8",
    "css" => "text/css; charset=utf-8",
    "svg" => "image/svg+xml",
    "png" => "image/png",
    "webmanifest" => "application/manifest+json; charset=utf-8",
    "json" => "application/json; charset=utf-8",
    _ => "application/octet-stream",
  }
}

pub fn normalize_relay_base_url(raw: &str) -> Option<(String, String)> {
  let trimmed = raw.trim();
  if trimmed.is_empty() {
    return None;
  }
  let mut candidate = trimmed.to_string();
  for token in trimmed.split_whitespace() {
    let low = token.to_ascii_lowercase();
    if low.starts_with("wss://") || low.starts_with("ws://") || low.starts_with("https://") || low.starts_with("http://") {
      candidate = token.trim_matches(|c| c == '"' || c == '\'' || c == '<' || c == '>').to_string();
      break;
    }
  }
  if !candidate.contains("://") && candidate.contains('.') && !candidate.contains(' ') {
    candidate = format!("wss://{candidate}");
  }
  let mut parsed = url::Url::parse(&candidate).ok()?;
  let scheme = parsed.scheme().to_ascii_lowercase();
  if !matches!(scheme.as_str(), "ws" | "wss" | "http" | "https") {
    return None;
  }
  let host = parsed.host_str()?;
  if host.is_empty() {
    return None;
  }
  parsed.set_query(None);
  parsed.set_fragment(None);
  let mut path = parsed.path().trim_end_matches('/').to_string();
  if path.to_ascii_lowercase().ends_with("/ws") {
    path.truncate(path.len() - 3);
  } else if path.to_ascii_lowercase().ends_with("/health") {
    path.truncate(path.len() - 7);
  }
  parsed.set_path(&path);
  let is_secure = scheme == "wss" || scheme == "https";
  let _ = parsed.set_scheme(if is_secure { "wss" } else { "ws" });
  let ws_base = parsed.to_string().trim_end_matches('/').to_string();
  let _ = parsed.set_scheme(if is_secure { "https" } else { "http" });
  let http_base = parsed.to_string().trim_end_matches('/').to_string();
  Some((ws_base, http_base))
}

pub async fn test_relay_endpoint(raw_url: &str) -> Value {
  let mut steps: Vec<Value> = Vec::new();
  let Some((ws_base, http_base)) = normalize_relay_base_url(raw_url) else {
    steps.push(json!({
      "id": "format",
      "label": "Relay URL format",
      "ok": false,
      "detail": "Invalid URL format — enter something like wss://muse-switcher-relay.xxx.workers.dev"
    }));
    return json!({
      "ok": false,
      "normalizedUrl": "",
      "summary": "Invalid relay URL format",
      "hint": "Enter the workers.dev domain shown after deploying the Cloudflare Worker (pasting https:// or wss:// both work).",
      "steps": steps
    });
  };
  steps.push(json!({
    "id": "format",
    "label": "Relay URL format",
    "ok": true,
    "detail": format!("Normalized to {ws_base}")
  }));

  let client = match reqwest::Client::builder().timeout(Duration::from_secs(8)).build() {
    Ok(c) => c,
    Err(e) => {
      steps.push(json!({ "id": "health", "label": "Relay service reachable (/health)", "ok": false, "detail": e.to_string() }));
      return json!({ "ok": false, "normalizedUrl": ws_base, "summary": "Failed to initialize network check", "hint": "Check the system network configuration", "steps": steps });
    }
  };
  let t0 = std::time::Instant::now();
  let health_url = format!("{http_base}/health");
  match client.get(&health_url).send().await {
    Ok(resp) => {
      let ms = t0.elapsed().as_millis() as u64;
      let code = resp.status().as_u16();
      let body = resp.text().await.unwrap_or_default();
      let parsed_json: Value = serde_json::from_str(&body).unwrap_or_else(|_| json!({}));
      let service = parsed_json.get("service").and_then(|v| v.as_str()).unwrap_or("");
      if code == 200 && service == "muse-switcher-relay" {
        steps.push(json!({
          "id": "health",
          "label": "Relay service reachable (/health)",
          "ok": true,
          "ms": ms,
          "detail": format!("Muse Switcher relay service detected ({ms} ms)")
        }));
      } else if code == 404 {
        steps.push(json!({
          "id": "health",
          "label": "Relay service reachable (/health)",
          "ok": false,
          "ms": ms,
          "detail": "Returned HTTP 404 (relay route not found)"
        }));
        return json!({
          "ok": false,
          "normalizedUrl": ws_base,
          "summary": "No Muse relay service deployed on this domain (HTTP 404)",
          "hint": "Make sure you ran npx wrangler deploy inside the repo's relay-worker folder, not the root folder or Cloudflare Pages.",
          "steps": steps
        });
      } else {
        steps.push(json!({
          "id": "health",
          "label": "Relay service reachable (/health)",
          "ok": false,
          "ms": ms,
          "detail": format!("HTTP {code} — no Muse relay service detected")
        }));
        return json!({
          "ok": false,
          "normalizedUrl": ws_base,
          "summary": format!("Relay service returned an error (HTTP {code})"),
          "hint": "Check the domain is correct and the Worker is deployed.",
          "steps": steps
        });
      }
    }
    Err(e) => {
      let ms = t0.elapsed().as_millis() as u64;
      steps.push(json!({
        "id": "health",
        "label": "Relay service reachable (/health)",
        "ok": false,
        "ms": ms,
        "detail": format!("Connection failed: {e}")
      }));
      return json!({
        "ok": false,
        "normalizedUrl": ws_base,
        "summary": "Could not connect to the relay server",
        "hint": "Check your network/proxy connection and that the domain is spelled correctly.",
        "steps": steps
      });
    }
  }

  let ws_t0 = std::time::Instant::now();
  let diag_room = format!("diag{:x}", now_ms() & 0xffff_ffff);
  let ws_url = format!("{ws_base}/ws?room={diag_room}&role=host");
  let ws_res = tokio::time::timeout(Duration::from_secs(6), async {
    let (mut stream, _) = tokio_tungstenite::connect_async(&ws_url).await.map_err(|e| e.to_string())?;
    stream
      .send(Message::Text(r#"{"type":"ping"}"#.into()))
      .await
      .map_err(|e| e.to_string())?;
    if let Some(msg) = stream.next().await {
      let _ = msg.map_err(|e| e.to_string())?;
      let _ = stream.close(None).await;
      Ok::<(), String>(())
    } else {
      Err("The server closed the connection immediately".into())
    }
  })
  .await;

  let ws_ms = ws_t0.elapsed().as_millis() as u64;
  match ws_res {
    Ok(Ok(())) => {
      steps.push(json!({
        "id": "ws",
        "label": "Encrypted realtime channel handshake (WebSocket)",
        "ok": true,
        "ms": ws_ms,
        "detail": format!("Two-way encrypted channel OK (handshake {ws_ms} ms, room isolation ready)")
      }));
      json!({
        "ok": true,
        "normalizedUrl": ws_base,
        "summary": format!("Relay service is fully working (latency {ws_ms} ms) — you can scan the QR code to pair your phone!"),
        "hint": "",
        "steps": steps
      })
    }
    Ok(Err(e)) => {
      steps.push(json!({
        "id": "ws",
        "label": "Encrypted realtime channel handshake (WebSocket)",
        "ok": false,
        "ms": ws_ms,
        "detail": format!("WebSocket handshake failed: {e}")
      }));
      json!({
        "ok": false,
        "normalizedUrl": ws_base,
        "summary": "HTTP works but the WebSocket handshake failed",
        "hint": "Common causes: 1) local proxy does not forward WebSockets; 2) Worker lacks Durable Objects (re-run npx wrangler deploy in the relay-worker folder).",
        "steps": steps
      })
    }
    Err(_) => {
      steps.push(json!({
        "id": "ws",
        "label": "Encrypted realtime channel handshake (WebSocket)",
        "ok": false,
        "ms": ws_ms,
        "detail": "Timed out waiting for the relay handshake (6s)"
      }));
      json!({
        "ok": false,
        "normalizedUrl": ws_base,
        "summary": "WebSocket handshake timed out",
        "hint": "Check whether your proxy/firewall blocks WebSocket connections.",
        "steps": steps
      })
    }
  }
}

pub fn apply_relay_config(mgr: Arc<AppManager>, app: AppHandle, cfg: RelayConfig) {
  let gen = RELAY_GEN.fetch_add(1, Ordering::SeqCst) + 1;
  tauri::async_runtime::spawn(async move {
    let mut initial = RelayState::idle(cfg.port);
    initial.remote_pair_url = build_remote_pair_url(&cfg);
    mgr.set_relay_state(&app, initial).await;
    if !cfg.enabled {
      return;
    }

    let mobile_dir = resolve_mobile_dist_dir(&app);

    // 1. Spawn LAN HTTP Server
    let mgr_lan = Arc::clone(&mgr);
    let app_lan = app.clone();
    let cfg_lan = cfg.clone();
    tauri::async_runtime::spawn(async move {
      run_lan_http_server(mgr_lan, app_lan, cfg_lan, mobile_dir, gen).await;
    });

    // 2. Spawn Remote E2EE WebSocket Client (if configured)
    if !cfg.relay_url.trim().is_empty() {
      let mgr_ws = Arc::clone(&mgr);
      let app_ws = app.clone();
      let cfg_ws = cfg.clone();
      tauri::async_runtime::spawn(async move {
        run_remote_ws_loop(mgr_ws, app_ws, cfg_ws, gen).await;
      });
    }
  });
}

async fn run_lan_http_server(
  mgr: Arc<AppManager>,
  app: AppHandle,
  cfg: RelayConfig,
  mobile_dir: PathBuf,
  gen: u64,
) {
  let port = cfg.port.clamp(1024, 65535);
  let listener = match TcpListener::bind(("0.0.0.0", port)).await {
    Ok(l) => l,
    Err(e) => {
      mgr
        .update_relay_state(&app, |st| {
          st.running = false;
          st.error = Some(format!("Could not listen on port {port}: {e}"));
        })
        .await;
      return;
    }
  };

  let mut urls: Vec<String> = discover_lan_ipv4_addresses()
    .into_iter()
    .map(|ip| format!("http://{ip}:{port}"))
    .collect();
  if urls.is_empty() {
    urls.push(format!("http://127.0.0.1:{port}"));
  }
  let pair_url = urls.first().map(|u| format!("{u}/#pair={}", cfg.token));
  let remote_pair = build_remote_pair_url(&cfg);

  mgr
    .update_relay_state(&app, |st| {
      st.running = true;
      st.port = port;
      st.lan_urls = urls.clone();
      st.pair_url = pair_url.clone();
      st.remote_pair_url = remote_pair.clone();
      st.error = None;
    })
    .await;

  loop {
    if RELAY_GEN.load(Ordering::SeqCst) != gen {
      break;
    }
    let accept_res = tokio::time::timeout(Duration::from_millis(600), listener.accept()).await;
    let Ok(Ok((stream, _peer))) = accept_res else {
      continue;
    };
    let mgr_c = Arc::clone(&mgr);
    let app_c = app.clone();
    let tok = cfg.token.clone();
    let dir = mobile_dir.clone();
    tauri::async_runtime::spawn(async move {
      handle_http_client(stream, mgr_c, app_c, tok, dir).await;
    });
  }
}

async fn write_http(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
  let head = format!(
    "HTTP/1.1 {status}\r\n\
     Content-Type: {content_type}\r\n\
     Content-Length: {}\r\n\
     Access-Control-Allow-Origin: *\r\n\
     Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
     Access-Control-Allow-Headers: Content-Type, Authorization\r\n\
     Cache-Control: no-cache\r\n\
     Connection: close\r\n\r\n",
    body.len()
  );
  let _ = stream.write_all(head.as_bytes()).await;
  let _ = stream.write_all(body).await;
  let _ = stream.flush().await;
}

async fn handle_http_client(
  mut stream: TcpStream,
  mgr: Arc<AppManager>,
  app: AppHandle,
  token: String,
  mobile_dir: PathBuf,
) {
  let mut buf = Vec::with_capacity(8192);
  let mut tmp = [0u8; 4096];
  let mut header_end: Option<usize> = None;
  let mut content_length: usize = 0;

  while buf.len() < 2 * 1024 * 1024 {
    let n = match tokio::time::timeout(Duration::from_secs(10), stream.read(&mut tmp)).await {
      Ok(Ok(0)) | Ok(Err(_)) | Err(_) => break,
      Ok(Ok(n)) => n,
    };
    buf.extend_from_slice(&tmp[..n]);
    if header_end.is_none() {
      if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
        header_end = Some(pos + 4);
        let head_str = String::from_utf8_lossy(&buf[..pos]);
        for line in head_str.lines().skip(1) {
          if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
              content_length = v.trim().parse::<usize>().unwrap_or(0);
            }
          }
        }
      }
    }
    if let Some(end) = header_end {
      if buf.len() >= end + content_length {
        break;
      }
    }
  }

  let Some(end) = header_end else {
    return;
  };
  let head_str = String::from_utf8_lossy(&buf[..end - 4]).to_string();
  let mut lines = head_str.lines();
  let first_line = lines.next().unwrap_or("");
  let mut parts = first_line.split_whitespace();
  let method = parts.next().unwrap_or("GET");
  let raw_target = parts.next().unwrap_or("/");
  let path = raw_target.split('?').next().unwrap_or("/");

  let mut auth_header = String::new();
  for line in lines {
    if let Some((k, v)) = line.split_once(':') {
      if k.trim().eq_ignore_ascii_case("authorization") {
        auth_header = v.trim().to_string();
      }
    }
  }

  if method == "OPTIONS" {
    write_http(&mut stream, "204 No Content", "text/plain", b"").await;
    return;
  }

  if path == "/api/health" {
    write_http(
      &mut stream,
      "200 OK",
      "application/json; charset=utf-8",
      br#"{"ok":true,"service":"muse-switcher-lan"}"#,
    )
    .await;
    return;
  }

  if path == "/api/rpc" && method == "POST" {
    let expected = format!("Bearer {token}");
    if !constant_time_eq(&auth_header, &expected) {
      write_http(
        &mut stream,
        "401 Unauthorized",
        "application/json; charset=utf-8",
        br#"{"ok":false,"error":"Unauthorized"}"#,
      )
      .await;
      return;
    }
    let body_end = (end + content_length).min(buf.len());
    let body_slice = &buf[end..body_end];
    let parsed: Value = match serde_json::from_slice(body_slice) {
      Ok(v) => v,
      Err(_) => {
        write_http(
          &mut stream,
          "400 Bad Request",
          "application/json; charset=utf-8",
          br#"{"ok":false,"error":"Invalid JSON"}"#,
        )
        .await;
        return;
      }
    };
    let rpc_method = parsed.get("method").and_then(|v| v.as_str()).unwrap_or("");
    let rpc_params = parsed.get("params").cloned().unwrap_or_else(|| json!({}));
    mgr
      .update_relay_state(&app, |st| {
        st.last_client_at_ms = Some(now_ms());
      })
      .await;
    let resp = match mgr.handle_relay_rpc(&app, rpc_method, rpc_params).await {
      Ok(data) => json!({ "ok": true, "data": data }),
      Err(err) => json!({ "ok": false, "error": err }),
    };
    let out = serde_json::to_vec(&resp).unwrap_or_else(|_| br#"{"ok":false}"#.to_vec());
    write_http(&mut stream, "200 OK", "application/json; charset=utf-8", &out).await;
    return;
  }

  if method == "GET" {
    let rel = if path == "/" { "index.html" } else { path.trim_start_matches('/') };
    if rel.contains("..") || rel.contains('\\') {
      write_http(&mut stream, "403 Forbidden", "text/plain", b"Forbidden").await;
      return;
    }
    let candidate = mobile_dir.join(rel);
    if candidate.is_file() {
      if let Ok(bytes) = fs::read(&candidate) {
        write_http(&mut stream, "200 OK", mime_type(&candidate), &bytes).await;
        return;
      }
    }
    let fallback = mobile_dir.join("index.html");
    if fallback.is_file() {
      if let Ok(bytes) = fs::read(&fallback) {
        write_http(&mut stream, "200 OK", "text/html; charset=utf-8", &bytes).await;
        return;
      }
    }
    write_http(&mut stream, "404 Not Found", "text/plain", b"Mobile UI not found").await;
    return;
  }

  write_http(&mut stream, "405 Method Not Allowed", "text/plain", b"Method Not Allowed").await;
}

async fn run_remote_ws_loop(mgr: Arc<AppManager>, app: AppHandle, cfg: RelayConfig, gen: u64) {
  let key_bytes = match base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(cfg.e2ee_key.trim()) {
    Ok(k) if k.len() == 32 => k,
    _ => {
      mgr
        .update_relay_state(&app, |st| {
          st.error = Some("Invalid end-to-end encryption key — click Reset pairing key".into());
        })
        .await;
      return;
    }
  };
  let Ok(cipher) = Aes256Gcm::new_from_slice(&key_bytes) else {
    return;
  };
  let cipher = Arc::new(cipher);

  let mut base = cfg.relay_url.trim().trim_end_matches('/').to_string();
  if base.to_ascii_lowercase().starts_with("https://") {
    base = format!("wss://{}", &base[8..]);
  } else if base.to_ascii_lowercase().starts_with("http://") {
    base = format!("ws://{}", &base[7..]);
  }
  let ws_url = format!("{base}/ws?room={}&role=host", cfg.room_id);

  while RELAY_GEN.load(Ordering::SeqCst) == gen {
    let connect_res = tokio::time::timeout(Duration::from_secs(15), tokio_tungstenite::connect_async(&ws_url)).await;
    match connect_res {
      Ok(Ok((ws_stream, _))) => {
        mgr
          .update_relay_state(&app, |st| {
            st.remote_connected = true;
            st.error = None;
          })
          .await;
        let (mut write, mut read) = ws_stream.split();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();

        let write_task = tauri::async_runtime::spawn(async move {
          while let Some(txt) = rx.recv().await {
            if write.send(Message::Text(txt.into())).await.is_err() {
              break;
            }
          }
        });

        let tx_ping = tx.clone();
        let ping_task = tauri::async_runtime::spawn(async move {
          loop {
            tokio::time::sleep(Duration::from_secs(15)).await;
            if RELAY_GEN.load(Ordering::SeqCst) != gen {
              break;
            }
            if tx_ping.send(r#"{"type":"ping"}"#.to_string()).is_err() {
              break;
            }
          }
        });

        while RELAY_GEN.load(Ordering::SeqCst) == gen {
          // Ping fires every 15s; if nothing arrives for 34s (e.g. half-open socket after sleep), break & reconnect!
          let next_msg = tokio::time::timeout(Duration::from_secs(34), read.next()).await;
          let msg = match next_msg {
            Ok(Some(Ok(m))) => m,
            Ok(None) | Ok(Some(Err(_))) | Err(_) => break,
          };
          let raw_text = match msg {
            Message::Text(s) => s.to_string(),
            Message::Binary(b) => String::from_utf8_lossy(&b).to_string(),
            Message::Close(_) => break,
            _ => continue,
          };
          let Ok(obj) = serde_json::from_str::<Value>(&raw_text) else {
            continue;
          };
          let msg_type = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
          if msg_type == "presence" || msg_type == "pong" {
            let peers = obj.get("clients").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            mgr
              .update_relay_state(&app, |st| {
                st.remote_connected = true;
                st.connected_peers = peers;
              })
              .await;
            continue;
          }
          if msg_type != "e2ee" {
            continue;
          }
          let Some(iv_b64) = obj.get("iv").and_then(|v| v.as_str()) else { continue };
          let Some(ct_b64) = obj.get("ct").and_then(|v| v.as_str()) else { continue };
          let Ok(iv) = base64::engine::general_purpose::STANDARD.decode(iv_b64) else { continue };
          let Ok(ct) = base64::engine::general_purpose::STANDARD.decode(ct_b64) else { continue };
          if iv.len() != 12 {
            continue;
          }
          let Ok(plain) = cipher.decrypt(Nonce::from_slice(&iv), ct.as_ref()) else {
            continue;
          };
          let Ok(req) = serde_json::from_slice::<Value>(&plain) else {
            continue;
          };
          let req_id = req.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
          let rpc_method = req.get("method").and_then(|v| v.as_str()).unwrap_or("").to_string();
          let rpc_params = req.get("params").cloned().unwrap_or_else(|| json!({}));
          if req_id.is_empty() || rpc_method.is_empty() {
            continue;
          }

          let mgr_r = Arc::clone(&mgr);
          let app_r = app.clone();
          let cipher_r = Arc::clone(&cipher);
          let tx_r = tx.clone();
          tauri::async_runtime::spawn(async move {
            mgr_r
              .update_relay_state(&app_r, |st| {
                st.last_client_at_ms = Some(now_ms());
              })
              .await;
            let resp_val = match mgr_r.handle_relay_rpc(&app_r, &rpc_method, rpc_params).await {
              Ok(data) => json!({ "id": req_id, "ok": true, "data": data }),
              Err(err) => json!({ "id": req_id, "ok": false, "error": err }),
            };
            if let Ok(resp_bytes) = serde_json::to_vec(&resp_val) {
              let mut nonce_bytes = [0u8; 12];
              rand::rngs::OsRng.fill_bytes(&mut nonce_bytes);
              if let Ok(enc) = cipher_r.encrypt(Nonce::from_slice(&nonce_bytes), resp_bytes.as_ref()) {
                let env = json!({
                  "v": 1,
                  "type": "e2ee",
                  "id": req_id,
                  "iv": base64::engine::general_purpose::STANDARD.encode(nonce_bytes),
                  "ct": base64::engine::general_purpose::STANDARD.encode(enc),
                });
                let _ = tx_r.send(env.to_string());
              }
            }
          });
        }

        ping_task.abort();
        write_task.abort();
        mgr
          .update_relay_state(&app, |st| {
            st.remote_connected = false;
            st.connected_peers = 0;
          })
          .await;
      }
      Ok(Err(e)) => {
        mgr
          .update_relay_state(&app, |st| {
            st.remote_connected = false;
            st.connected_peers = 0;
            st.error = Some(format!("Public relay connection failed ({e}), reconnecting…"));
          })
          .await;
      }
      Err(_) => {
        mgr
          .update_relay_state(&app, |st| {
            st.remote_connected = false;
            st.connected_peers = 0;
            st.error = Some("Public relay connection timed out, reconnecting…".into());
          })
          .await;
      }
    }
    tokio::time::sleep(Duration::from_secs(3)).await;
  }
}
