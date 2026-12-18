use crate::models::{
  now_ms, ExternalAgentRecord, GroupChatRecord, MemberKey, MuseAccountRecord, PluginRecord,
  PluginWebhookAction, SkillRecord,
};
use futures_util::StreamExt;
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::time::Duration;
use tokio::process::Command;

#[derive(Debug, Clone)]
pub struct EligibleMember {
  pub key: MemberKey,
  pub alias: String,
}

#[derive(Debug, Clone)]
pub struct ParsedMentions {
  pub keys: Vec<MemberKey>,
  pub channels: Vec<String>,
  pub mention_all: bool,
}

#[derive(Debug, Clone)]
pub struct AccountQuotaEval {
  pub depleted: bool,
  pub sticky_ok: bool,
  pub tier: i32,
  pub effective_used_percent: i32,
}

#[derive(Debug, Clone)]
pub struct BuiltGroupPrompt {
  pub system_prompt: String,
  pub user_prompt: String,
  pub combined_web_prompt: String,
}

pub fn evaluate_account_quota(acc: &MuseAccountRecord) -> AccountQuotaEval {
  if let Some(d) = &acc.quota_detail {
    if d.plan_value.contains("无限") || d.plan_value.contains("Unlimited") {
      return AccountQuotaEval {
        depleted: false,
        sticky_ok: true,
        tier: 0,
        effective_used_percent: 0,
      };
    }
    if let Some(p) = d.plan_used_percent {
      if p < 100 {
        return AccountQuotaEval {
          depleted: false,
          sticky_ok: p <= 92,
          tier: 1,
          effective_used_percent: p,
        };
      }
      if let Some(e) = d.extra_used_percent {
        if e < 100 {
          return AccountQuotaEval {
            depleted: false,
            sticky_ok: e <= 95,
            tier: 2,
            effective_used_percent: e,
          };
        }
      }
      return AccountQuotaEval {
        depleted: true,
        sticky_ok: false,
        tier: 4,
        effective_used_percent: 100,
      };
    }
    return AccountQuotaEval {
      depleted: false,
      sticky_ok: true,
      tier: 3,
      effective_used_percent: 45,
    };
  }
  if let Some(pct) = acc.quota_percent {
    let used = (100 - pct).clamp(0, 100);
    return AccountQuotaEval {
      depleted: used >= 100,
      sticky_ok: used <= 92,
      tier: if used < 100 { 1 } else { 4 },
      effective_used_percent: used,
    };
  }
  AccountQuotaEval {
    depleted: false,
    sticky_ok: true,
    tier: 3,
    effective_used_percent: 50,
  }
}

/// Boundary-aware mention parsing (mirrors parseAtMentions in
/// src/shared/group-engine.ts). Aliases may be full email addresses
/// containing '@' and '.'; a naive substring search mis-routes those
/// (e.g. "@mio@dropmail.us" also contains "@dropmail...", and a short
/// alias like "mio" is a prefix of the email). Scan '@' tokens left to
/// right, longest alias first, and consume a matched mention so its
/// inner '@' is never re-scanned.
pub fn parse_at_mentions(text: &str, eligible: &[EligibleMember]) -> ParsedMentions {
  let lower = text.to_lowercase();
  if lower.len() != text.len() {
    return ParsedMentions { keys: vec![], channels: vec![], mention_all: false };
  }
  let mut sorted: Vec<&EligibleMember> = eligible.iter().collect();
  sorted.sort_by_key(|m| std::cmp::Reverse(m.alias.len()));
  let mut keys: Vec<MemberKey> = Vec::new();
  let mut channels: Vec<String> = Vec::new();
  let mut mention_all = false;
  let bytes = text.as_bytes();
  let mut idx = 0usize;
  while idx < text.len() {
    if bytes[idx] != b'@' {
      idx += text[idx..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
      continue;
    }
    let prev_alnum = idx > 0
      && text[..idx].chars().last().is_some_and(|c| c.is_ascii_alphanumeric());
    if prev_alnum {
      idx += 1;
      continue;
    }
    let after = &lower[idx + 1..];
    let after_orig = &text[idx + 1..];
    let all_hit = ["全体成员", "全体", "所有人", "semua"]
      .iter()
      .find(|w| after_orig.starts_with(**w))
      .map(|w| w.len())
      .or_else(|| {
        if after.starts_with("all")
          && !after[3..].chars().next().is_some_and(|c| c.is_ascii_alphanumeric() || c == '@')
        {
          Some(3)
        } else {
          None
        }
      });
    if let Some(n) = all_hit {
      mention_all = true;
      idx += 1 + n;
      continue;
    }
    let mut matched = false;
    for m in &sorted {
      let alias = m.alias.trim();
      if alias.is_empty() {
        continue;
      }
      let alias_lower = alias.to_lowercase();
      if alias_lower.len() != alias.len() || !after.starts_with(&alias_lower) {
        continue;
      }
      let next = after_orig[alias.len()..].chars().next();
      let last_alnum = alias.chars().last().is_some_and(|c| c.is_ascii_alphanumeric());
      // "@mio@dropmail.us" is an email token, not a mention of short
      // alias "mio" (the full-email alias, sorted first, wins instead).
      if next == Some('@') {
        continue;
      }
      if last_alnum && next.is_some_and(|c| c.is_ascii_alphanumeric()) {
        continue;
      }
      if !keys.contains(&m.key) {
        keys.push(m.key.clone());
      }
      idx += 1 + alias.len();
      matched = true;
      break;
    }
    if matched {
      continue;
    }
    for (label, kind) in [("muse", "muse"), ("api", "api"), ("cli", "cli")] {
      if after.starts_with(label)
        && !after[label.len()..]
          .chars()
          .next()
          .is_some_and(|c| c.is_ascii_alphanumeric() || c == '@')
      {
        if !channels.iter().any(|c| c == kind) {
          channels.push(kind.to_string());
        }
        idx += 1 + label.len();
        matched = true;
        break;
      }
    }
    if !matched {
      idx += 1;
    }
  }
  ParsedMentions { keys, channels, mention_all }
}

/// Strip scraped muse.ai UI chrome, including the profile/approvals
/// block and browser-permission entries that can follow it. Only exact
/// standalone known lines are removed, so legitimate sentences that
/// mention these phrases are untouched. Mirrors
/// stripUiChrome in src/shared/group-engine.ts.
pub fn strip_ui_chrome(text: &str) -> String {
  const CHROME: &[&str] = &[
    "muse", "connected", "approvals history", "approvals", "idle",
    "copy", "copy code", "regenerate", "retry", "share", "edit",
    "like", "dislike", "消息", "已连接", "已阅读", "检查下载",
    "复制", "重新生成", "重试", "分享", "编辑",
    "use your browser on another device",
    "let muse use the chrome extension on windows? muse will be able to open and read pages, click, and type there",
  ];
  fn norm(line: &str) -> String {
    line
      .trim()
      .trim_end_matches(|c: char| c == '.' || c == '…' || c.is_whitespace())
      .to_lowercase()
  }
  fn is_approval_result(t: &str) -> bool {
    let Some((status, when)) = t.split_once(" · ") else { return false };
    if !matches!(
      status,
      "allowed" | "denied" | "approved" | "rejected" | "always allowed" | "site always allowed"
    ) {
      return false;
    }
    if when == "just now" {
      return true;
    }
    let when = when.strip_suffix(" ago").unwrap_or(when);
    if let Some((num, unit)) = when.split_once(' ') {
      return !num.is_empty()
        && num.chars().all(|c| c.is_ascii_digit())
        && matches!(
          unit,
          "second" | "seconds" | "minute" | "minutes" | "hour" | "hours" | "day" | "days"
            | "week" | "weeks"
        );
    }
    if matches!(when, "a minute" | "an hour" | "a day" | "a week") {
      return true;
    }
    let mut chars = when.chars();
    match chars.next_back() {
      Some(unit) if matches!(unit, 's' | 'm' | 'h' | 'd' | 'w') => {
        let num = &when[..when.len() - unit.len_utf8()];
        !num.is_empty() && num.chars().all(|c| c.is_ascii_digit())
      }
      _ => false,
    }
  }
  fn is_chrome(line: &str) -> bool {
    let t = norm(line);
    t.is_empty()
      || CHROME.contains(&t.as_str())
      || is_approval_result(&t)
      || (t.starts_with("share info with ")
        && t["share info with ".len()..].split_whitespace().count() == 1)
      || t.starts_with("muse wants to check whether ")
  }
  fn is_anchor(lines: &[&str], i: usize) -> bool {
    let t = norm(lines[i]);
    matches!(
      t.as_str(),
      "approvals history" | "approvals" | "use your browser on another device"
    ) || (t.starts_with("share info with ")
      && t["share info with ".len()..].split_whitespace().count() == 1)
      || (t == "muse" && lines.get(i + 1).is_some_and(|next| norm(next) == "connected"))
  }

  let mut lines: Vec<&str> = text.trim_end().lines().collect();
  if let Some(anchor) = (0..lines.len()).find(|&i| is_anchor(&lines, i)) {
    let tail: Vec<&str> = lines[anchor..]
      .iter()
      .copied()
      .filter(|line| !is_chrome(line))
      .collect();
    lines.truncate(anchor);
    lines.extend(tail);
  }
  while lines.last().is_some_and(|last| is_chrome(last)) {
    lines.pop();
  }
  lines.join("\n").trim_end().to_string()
}

/// Image references embedded in a reply: markdown images,
/// sandbox:// links, and bare image/media URLs. DOM-captured images
/// travel separately (GroupChatMessage.images); this covers replies
/// where the URL only exists in the scraped text.
pub fn extract_image_refs(text: &str) -> Vec<String> {
  let mut out: Vec<String> = Vec::new();
  let mut push = |raw: &str, out: &mut Vec<String>| {
    let u = raw
      .trim()
      .trim_matches(|c| c == '<' || c == '>' || c == '"' || c == '\'')
      .trim_end_matches(|c| matches!(c, ')' | ']' | ',' | ';'));
    if u.is_empty() || out.iter().any(|x| x == u) || out.len() >= 5 {
      return;
    }
    out.push(u.to_string());
  };
  // Markdown: ![alt](url) / ![alt](<url> "title")
  let mut rest = text;
  while let Some(pos) = rest.find("![") {
    let after = &rest[pos + 2..];
    let Some(close) = after.find("](") else { break };
    let inner = &after[close + 2..];
    let end = inner.find(')').unwrap_or(inner.len());
    let target = inner[..end].trim();
    let url = target
      .strip_prefix('<')
      .and_then(|t| t.split('>').next())
      .unwrap_or_else(|| target.split_whitespace().next().unwrap_or(""));
    push(url, &mut out);
    rest = &inner[end.min(inner.len())..];
    if rest.is_empty() {
      break;
    }
  }
  // Bare sandbox:// and https:// tokens.
  for token in text.split_whitespace() {
    let t = token.trim_matches(|c| matches!(c, '(' | ')' | '[' | ']' | '<' | '>' | '"' | '\''));
    if t.starts_with("sandbox://") {
      push(t, &mut out);
    } else if t.starts_with("https://") || t.starts_with("http://") {
      let lower = t.to_lowercase();
      let path = lower.split(['?', '#']).next().unwrap_or("");
      let is_image = [".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp"]
        .iter()
        .any(|ext| path.ends_with(ext));
      let is_media = lower.contains("muse.ai")
        && (lower.contains("/media")
          || lower.contains("/image")
          || lower.contains("/file")
          || lower.contains("attachment"));
      if is_image || is_media {
        push(t, &mut out);
      }
    }
  }
  out
}

/// Remove image markdown / bare image refs from reply text when the
/// image itself is sent as a photo/attachment by a bridge.
pub fn strip_image_markdown(text: &str) -> String {
  let refs = extract_image_refs(text);
  let mut s = text.to_string();
  // Drop whole ![alt](...) constructs.
  loop {
    let Some(pos) = s.find("![") else { break };
    let after = &s[pos + 2..];
    let Some(close_rel) = after.find("](") else { break };
    let inner_start = pos + 2 + close_rel + 2;
    let Some(end_rel) = s[inner_start..].find(')') else { break };
    let end = inner_start + end_rel + 1;
    s.replace_range(pos..end, "");
  }
  for r in &refs {
    s = s.replace(r.as_str(), "");
  }
  let lines: Vec<&str> = s.lines().map(|l| l.trim_end()).collect();
  let mut out: Vec<&str> = Vec::new();
  for line in lines {
    if line.trim().is_empty() && (out.is_empty() || out.last().map(|l: &&str| l.trim().is_empty()).unwrap_or(false)) {
      continue;
    }
    out.push(line);
  }
  out.join("\n").trim().to_string()
}

/// Split a Discord message by exact mention markup ("<@&roleId>" /
/// "<@botId>") positions instead of "@alias" text, so email aliases
/// cannot mis-route. `markups` is (markup, member key, alias); alias is
/// used to render any markup left inside a segment as "@alias".
/// Returns per-member contents (shared context + own task) when at
/// least two distinct members are mentioned with non-empty tasks, a
/// single assignment with the mention removed for one member, or None
/// when ambiguous (caller falls back to whole-message delivery).
pub fn split_mention_tasks_by_markup(
  content: &str,
  markups: &[(String, MemberKey, String)],
) -> Option<Vec<(MemberKey, String)>> {
  let mut hits: Vec<(usize, usize, usize)> = Vec::new(); // start, end, markup idx
  for (mi, (markup, _, _)) in markups.iter().enumerate() {
    if markup.is_empty() {
      continue;
    }
    let mut from = 0;
    while let Some(rel) = content[from..].find(markup.as_str()) {
      let idx = from + rel;
      hits.push((idx, idx + markup.len(), mi));
      from = idx + markup.len();
    }
  }
  if hits.is_empty() {
    return None;
  }
  hits.sort_by_key(|h| h.0);
  let render = |raw: &str| -> String {
    let mut out = raw.to_string();
    for (markup, _, alias) in markups {
      out = out.replace(markup.as_str(), &format!("@{alias}"));
    }
    out
  };
  let mut distinct: Vec<MemberKey> = Vec::new();
  for h in &hits {
    let k = &markups[h.2].1;
    if !distinct.contains(k) {
      distinct.push(k.clone());
    }
  }
  if distinct.len() == 1 {
    // Single mention: the member gets the message with the mention
    // markup removed, so the prompt never shows a confusing "@email".
    let mut cleaned = content.to_string();
    for (markup, _, _) in markups {
      cleaned = cleaned.replace(markup.as_str(), " ");
    }
    let task = clean_task_segment(&cleaned);
    if task.is_empty() {
      return None;
    }
    return Some(vec![(distinct[0].clone(), task)]);
  }
  let shared = clean_task_segment(&render(&content[..hits[0].0]));
  let mut out: Vec<(MemberKey, String)> = Vec::new();
  for (i, hit) in hits.iter().enumerate() {
    let seg_end = if i + 1 < hits.len() { hits[i + 1].0 } else { content.len() };
    let task = clean_task_segment(&render(&content[hit.1..seg_end]));
    if task.is_empty() {
      return None;
    }
    let key = markups[hit.2].1.clone();
    if let Some(existing) = out.iter_mut().find(|(k, _)| *k == key) {
      existing.1 = format!("{}\n{task}", existing.1);
    } else {
      let text = if shared.is_empty() {
        task
      } else {
        format!("[Shared context]\n{shared}\n\n[Your task]\n{task}")
      };
      out.push((key, text));
    }
  }
  Some(out)
}

pub fn build_review_stage_instruction(
  stage: &str,
  draft_text: &str,
  draft_author: &str,
  critiques: &[(String, String)],
) -> String {
  match stage {
    "draft" => "You are responsible for this round's [Draft proposal] stage: give a clear, complete, structured first version so other members can review it.".into(),
    "critique" => format!(
      "You are responsible for this round's [Cross-review] stage. Below is the draft proposal by \"{draft_author}\". Focus on gaps, factual errors, edge-case risks, or better alternatives, and give concrete improvement suggestions:\n---\n{}\n---",
      draft_text.chars().take(3200).collect::<String>()
    ),
    _ => {
      let mut block = format!(
        "You are responsible for this round's [Final synthesis] stage: incorporate the draft and all review feedback, and produce the final, complete, ready-to-use version.\n[Draft · {draft_author}]:\n{}\n",
        draft_text.chars().take(2400).collect::<String>()
      );
      for (author, txt) in critiques {
        block.push_str(&format!(
          "\n[Review · {author}]:\n{}\n",
          txt.chars().take(1600).collect::<String>()
        ));
      }
      block
    }
  }
}

pub fn build_group_member_prompt(
  group: &GroupChatRecord,
  member_key: &MemberKey,
  member_alias: &str,
  eligible: &[EligibleMember],
  raw_user_content: &str,
  stage_instruction: Option<&str>,
  include_knowledge: bool,
  hop_depth: i32,
) -> BuiltGroupPrompt {
  let mut sys_parts: Vec<String> = Vec::new();
  if let Some(role) = group
    .member_roles
    .iter()
    .find(|r| &r.member == member_key)
    .map(|r| r.role.trim())
    .filter(|r| !r.is_empty())
  {
    sys_parts.push(format!("[Your role]\n{role}"));
  }
  if include_knowledge {
    if !group.shared_context.trim().is_empty() {
      sys_parts.push(format!(
        "[Group shared context]\n{}",
        group.shared_context.trim().chars().take(3600).collect::<String>()
      ));
    }
    let enabled_skills: Vec<String> = group
      .shared_skills
      .iter()
      .filter(|s| s.enabled && !s.content.trim().is_empty())
      .map(|s| format!("### {}\n{}", s.name, s.content.trim()))
      .collect();
    if !enabled_skills.is_empty() {
      sys_parts.push(format!("[Enabled shared skills]\n{}", enabled_skills.join("\n\n")));
    }
  }
  if group.workflow_mode == "a2a_relay" && hop_depth < group.max_relay_hops {
    let peers: Vec<String> = eligible
      .iter()
      .filter(|m| &m.key != member_key)
      .map(|m| format!("@{}", m.alias))
      .collect();
    if !peers.is_empty() {
      sys_parts.push(format!(
        "[A2A handoff]\nYou are the group member \"{member_alias}\". If another member should handle the next step, mention them at the end of your reply (options: {}).",
        peers.join(" ")
      ));
    }
  }

  let system_prompt = sys_parts.join("\n\n");
  let mut user_parts = Vec::new();
  if let Some(st) = stage_instruction {
    if !st.trim().is_empty() {
      user_parts.push(format!("[Stage requirements]\n{}", st.trim()));
    }
  }
  user_parts.push(format!("[Current question]\n{}", raw_user_content.trim()));
  let user_prompt = user_parts.join("\n\n");

  let mut web_parts = Vec::new();
  if !system_prompt.is_empty() {
    web_parts.push(system_prompt.clone());
  }
  web_parts.push(user_prompt.clone());
  web_parts.push("(Answer the 'Current question' directly; do not repeat the bracketed headings above)".into());

  BuiltGroupPrompt {
    system_prompt,
    user_prompt,
    combined_web_prompt: web_parts.join("\n\n"),
  }
}

fn clean_task_segment(raw: &str) -> String {
  raw
    .trim_matches(|c: char| c.is_whitespace() || ":：,，、;；-–—".contains(c))
    .trim()
    .to_string()
}

/// Splits a normal group-chat message like "@mio do task A, @yer do task B"
/// into one task per mentioned member. Text before the first mention becomes
/// shared context. Returns None (caller falls back to whole-message delivery)
/// when ambiguous: fewer than two distinct mentioned members, an empty task
/// segment, or an @all/@muse routing mention is present.
/// Mirrors splitMentionTasks in src/shared/group-engine.ts.
pub fn split_mention_tasks(
  content: &str,
  eligible: &[EligibleMember],
) -> Option<Vec<(MemberKey, String)>> {
  let lower = content.to_lowercase();
  // Byte indices into `lower` are used to slice `content`; bail out if
  // lowercasing changed byte lengths (rare Unicode cases) to stay safe.
  if lower.len() != content.len() {
    return None;
  }
  for routing in ["@all", "@muse", "@api", "@cli"] {
    let mut from = 0;
    while let Some(rel) = lower[from..].find(routing) {
      let idx = from + rel;
      let prev_ok = idx == 0 || !content[..idx].chars().last().is_some_and(|c| c.is_ascii_alphanumeric());
      let next = content[idx + routing.len()..].chars().next();
      if prev_ok && next != Some('@') && !next.is_some_and(|c| c.is_ascii_alphanumeric()) {
        return None;
      }
      from = idx + routing.len();
    }
  }
  if content.contains("@全体") || content.contains("@所有人") {
    return None;
  }

  // (start, end, member index) byte ranges of mention hits.
  let mut hits: Vec<(usize, usize, usize)> = Vec::new();
  for (mi, m) in eligible.iter().enumerate() {
    let alias = m.alias.trim();
    if alias.is_empty() {
      continue;
    }
    let needle = format!("@{}", alias.to_lowercase());
    let mut from = 0;
    while let Some(rel) = lower[from..].find(&needle) {
      let idx = from + rel;
      let end = idx + needle.len();
      let prev_ok = idx == 0 || !content[..idx].chars().last().is_some_and(|c| c.is_ascii_alphanumeric());
      let next = content[end..].chars().next();
      let last_alnum = alias.chars().last().is_some_and(|c| c.is_ascii_alphanumeric());
      if prev_ok
        && next != Some('@')
        && !(last_alnum && next.is_some_and(|c| c.is_ascii_alphanumeric()))
      {
        hits.push((idx, end, mi));
      }
      from = end;
    }
  }
  hits.sort_by_key(|h| h.0);
  let mut clean: Vec<(usize, usize, usize)> = Vec::new();
  for hit in hits {
    if clean.last().is_some_and(|last| hit.0 < last.1) {
      continue;
    }
    clean.push(hit);
  }
  let mut distinct: Vec<usize> = Vec::new();
  for h in &clean {
    if !distinct.contains(&h.2) {
      distinct.push(h.2);
    }
  }
  if distinct.len() < 2 {
    return None;
  }

  let shared = clean_task_segment(&content[..clean[0].0]);
  let mut out: Vec<(MemberKey, String)> = Vec::new();
  for (i, hit) in clean.iter().enumerate() {
    let seg_end = if i + 1 < clean.len() { clean[i + 1].0 } else { content.len() };
    let task = clean_task_segment(&content[hit.1..seg_end]);
    if task.is_empty() {
      return None;
    }
    let key = eligible[hit.2].key.clone();
    if let Some(existing) = out.iter_mut().find(|(k, _)| *k == key) {
      existing.1 = format!("{}\n{task}", existing.1);
    } else {
      let text = if shared.is_empty() {
        task
      } else {
        format!("[Shared context]\n{shared}\n\n[Your task]\n{task}")
      };
      out.push((key, text));
    }
  }
  Some(out)
}

pub fn summarize_latest_round(group: &GroupChatRecord) -> Option<String> {
  let last_user_idx = group.messages.iter().rposition(|m| m.role == "user")?;
  let q = group.messages[last_user_idx].content.trim();
  let replies: Vec<String> = group.messages[last_user_idx + 1..]
    .iter()
    .filter(|m| m.role == "assistant" && m.status == "done" && !m.content.trim().is_empty())
    .map(|m| {
      format!(
        "- **{}**: {}",
        m.sender_name,
        m.content.trim().chars().take(480).collect::<String>()
      )
    })
    .collect();
  if replies.is_empty() {
    return None;
  }
  Some(format!("### Topic: {q}\n{}", replies.join("\n")))
}

pub async fn execute_openai_api_turn<F>(
  agent: &ExternalAgentRecord,
  system_prompt: &str,
  user_prompt: &str,
  mut on_partial: F,
) -> Result<String, String>
where
  F: FnMut(String),
{
  let base = agent
    .base_url
    .as_deref()
    .unwrap_or("https://api.openai.com/v1")
    .trim()
    .trim_end_matches('/');
  let endpoint = if base.ends_with("/chat/completions") {
    base.to_string()
  } else {
    format!("{base}/chat/completions")
  };
  let model = agent
    .model
    .as_deref()
    .unwrap_or("gpt-4o-mini")
    .trim();
  let mut messages = Vec::new();
  if !system_prompt.trim().is_empty() {
    messages.push(serde_json::json!({ "role": "system", "content": system_prompt }));
  }
  messages.push(serde_json::json!({ "role": "user", "content": user_prompt }));
  let body = serde_json::json!({
    "model": model,
    "messages": messages,
    "stream": true
  });
  let client = reqwest::Client::builder()
    .timeout(Duration::from_secs(120))
    .build()
    .map_err(|e| e.to_string())?;
  let mut req = client.post(&endpoint).json(&body);
  if let Some(key) = &agent.api_key {
    if !key.trim().is_empty() {
      req = req.bearer_auth(key.trim());
    }
  }
  let resp = req.send().await.map_err(|e| format!("API request failed: {e}"))?;
  if !resp.status().is_success() {
    let code = resp.status().as_u16();
    let txt = resp.text().await.unwrap_or_default();
    return Err(format!(
      "API returned HTTP {code}: {}",
      txt.chars().take(180).collect::<String>()
    ));
  }

  let mut full = String::new();
  let mut buf = String::new();
  let mut stream = resp.bytes_stream();
  while let Some(chunk) = stream.next().await {
    let bytes = chunk.map_err(|e| e.to_string())?;
    buf.push_str(&String::from_utf8_lossy(&bytes));
    while let Some(pos) = buf.find('\n') {
      let line = buf[..pos].trim().to_string();
      buf = buf[pos + 1..].to_string();
      if let Some(data) = line.strip_prefix("data:") {
        let d = data.trim();
        if d == "[DONE]" || d.is_empty() {
          continue;
        }
        if let Ok(val) = serde_json::from_str::<Value>(d) {
          if let Some(delta) = val
            .pointer("/choices/0/delta/content")
            .and_then(|v| v.as_str())
          {
            full.push_str(delta);
            on_partial(full.clone());
          }
        }
      }
    }
  }
  if full.trim().is_empty() {
    return Err("API returned no valid text content".into());
  }
  Ok(full)
}

pub async fn execute_local_cli_turn<F>(
  agent: &ExternalAgentRecord,
  full_prompt: &str,
  mut on_partial: F,
) -> Result<String, String>
where
  F: FnMut(String),
{
  let cmd_name = agent
    .command
    .as_deref()
    .map(str::trim)
    .filter(|s| !s.is_empty())
    .ok_or_else(|| "No local CLI command configured".to_string())?;
  let mut args: Vec<String> = Vec::new();
  let mut substituted = false;
  for a in &agent.args {
    if a.contains("{{prompt}}") {
      args.push(a.replace("{{prompt}}", full_prompt));
      substituted = true;
    } else {
      args.push(a.clone());
    }
  }
  if !substituted {
    args.push(full_prompt.to_string());
  }
  let mut cmd = Command::new(cmd_name);
  cmd.args(&args);
  if let Some(wd) = &agent.workdir {
    if !wd.trim().is_empty() {
      cmd.current_dir(wd.trim());
    }
  }
  let output = tokio::time::timeout(Duration::from_secs(120), cmd.output())
    .await
    .map_err(|_| "Local CLI timed out".to_string())?
    .map_err(|e| format!("Failed to start CLI: {e}"))?;
  let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
  let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
  if !output.status.success() && stdout.is_empty() {
    return Err(if stderr.is_empty() {
      format!("CLI exit code {:?}", output.status.code())
    } else {
      stderr
    });
  }
  on_partial(stdout.clone());
  Ok(stdout)
}

pub async fn execute_plugin_webhook(
  action: &PluginWebhookAction,
  input: &str,
  account: &str,
  url_str: &str,
) -> Result<String, String> {
  if !action.url.starts_with("https://") && !action.url.starts_with("http://127.0.0.1") && !action.url.starts_with("http://localhost") {
    return Err("Webhooks must use HTTPS or a localhost address".into());
  }
  let client = reqwest::Client::builder()
    .timeout(Duration::from_secs(20))
    .build()
    .map_err(|e| e.to_string())?;
  let method = reqwest::Method::from_bytes(action.method.to_uppercase().as_bytes())
    .unwrap_or(reqwest::Method::POST);
  let mut req = client.request(method, &action.url);
  if let Some(hdrs) = &action.headers {
    for (k, v) in hdrs {
      req = req.header(k, v);
    }
  }
  if let Some(tpl) = &action.body_template {
    let rendered = tpl
      .replace("{{input}}", input)
      .replace("{{account}}", account)
      .replace("{{url}}", url_str);
    req = req
      .header("Content-Type", "application/json")
      .body(rendered);
  }
  let resp = req.send().await.map_err(|e| format!("Webhook request failed: {e}"))?;
  let txt = resp.text().await.unwrap_or_default();
  Ok(txt)
}

pub fn slugify_skill_name(raw: &str) -> String {
  let out: String = raw
    .trim()
    .to_lowercase()
    .chars()
    .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
    .collect();
  let trimmed = out.trim_matches('-').to_string();
  if trimmed.is_empty() {
    format!("skill-{}", &uuid::Uuid::new_v4().to_string()[..6])
  } else {
    trimmed
  }
}

pub fn parse_skill_markdown(
  raw: &str,
  fallback_name: &str,
  source_path: Option<String>,
) -> SkillRecord {
  let mut name = fallback_name.to_string();
  let mut description = String::new();
  let mut category = "Custom".to_string();
  let mut scope = "global".to_string();
  let mut body = raw.trim().to_string();

  if let Some(rest) = raw.trim_start().strip_prefix("---") {
    if let Some(end) = rest.find("\n---") {
      let fm = &rest[..end];
      body = rest[end + 4..].trim().to_string();
      for line in fm.lines() {
        if let Some((k, v)) = line.split_once(':') {
          let val = v.trim().trim_matches('"').trim_matches('\'').to_string();
          match k.trim().to_lowercase().as_str() {
            "name" | "title" if !val.is_empty() => name = val,
            "description" => description = val,
            "category" if !val.is_empty() => category = val,
            "scope" if !val.is_empty() => scope = val,
            _ => {}
          }
        }
      }
    }
  }
  SkillRecord {
    id: uuid::Uuid::new_v4().to_string(),
    slug: slugify_skill_name(&name),
    name,
    description,
    category,
    content: body,
    enabled: true,
    scope,
    source_path,
    plugin_id: None,
    updated_at_ms: now_ms(),
  }
}

pub fn serialize_skill_markdown(sk: &SkillRecord) -> String {
  format!(
    "---\nname: {}\ndescription: {}\ncategory: {}\nscope: {}\n---\n\n{}\n",
    sk.name, sk.description, sk.category, sk.scope, sk.content
  )
}

pub fn scan_local_skills_directory(dir: &Path) -> Vec<SkillRecord> {
  let mut out = Vec::new();
  let Ok(entries) = fs::read_dir(dir) else {
    return out;
  };
  for entry in entries.flatten() {
    let p = entry.path();
    if p.is_file() && p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("md")) {
      if let Ok(raw) = fs::read_to_string(&p) {
        let fb = p.file_stem().and_then(|s| s.to_str()).unwrap_or("skill");
        out.push(parse_skill_markdown(&raw, fb, Some(p.to_string_lossy().to_string())));
      }
    } else if p.is_dir() {
      let candidate = p.join("SKILL.md");
      if candidate.is_file() {
        if let Ok(raw) = fs::read_to_string(&candidate) {
          let fb = p.file_name().and_then(|s| s.to_str()).unwrap_or("skill");
          out.push(parse_skill_markdown(
            &raw,
            fb,
            Some(candidate.to_string_lossy().to_string()),
          ));
        }
      }
    }
  }
  out
}

pub fn validate_custom_plugin_manifest(raw: &str) -> Result<PluginRecord, String> {
  let mut pl: PluginRecord =
    serde_json::from_str(raw).map_err(|_| "Invalid plugin manifest JSON".to_string())?;
  if pl.id.trim().is_empty() || pl.name.trim().is_empty() {
    return Err("Plugin must include id and name fields".into());
  }
  pl.builtin = false;
  pl.updated_at_ms = now_ms();
  if let Some(whs) = &pl.webhooks {
    for w in whs {
      if !w.url.starts_with("https://")
        && !w.url.starts_with("http://127.0.0.1")
        && !w.url.starts_with("http://localhost")
      {
        return Err(format!("Plugin webhook \"{}\" must use HTTPS or localhost", w.name));
      }
    }
  }
  Ok(pl)
}
