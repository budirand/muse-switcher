import qrcode from "qrcode-generator";
import { evaluateAccountQuota, formatRemainingExpiry } from "../shared/quota";
import { accountShortName } from "../shared/group-engine";
import { BUILTIN_SKILL_PRESETS, SAMPLE_CUSTOM_PLUGIN_MANIFEST } from "../shared/skills-plugins";
import type {
  AppSection,
  DownloadItemRecord,
  ExternalAgentKind,
  GroupChatRecord,
  GroupSharedSkill,
  GroupWorkflowMode,
  LanguageMode,
  ManagerSnapshot,
  MemberKey,
  MemberKind,
  MuseAccountRecord,
  ScheduledTaskItem,
  SharedCapabilityItem,
  SkillScope,
} from "../shared/types";
import type { MuseDesktopApi } from "./bridge";
import { createNativeMuseApi } from "./bridge";
import {
  buildAuditCapabilitiesPrompt,
  buildBatchImportCapabilitiesPrompt,
  parseCapabilitiesReply,
  wrapGroupMemoryIsolationPrompt,
} from "./capability-sync";
import { loadLanguagePref, resolveLang, saveLanguagePref, t } from "./i18n";
import { applyDomI18nPass, pickLocalizedReleaseNotes, translateEnToId, translateZhToEn } from "./i18n-dom";
import { BRAND_LOGO_SVG, ICO } from "./icons";

const api: MuseDesktopApi = createNativeMuseApi();
let snapshot: ManagerSnapshot | null = null;
let localToast: { text: string; isError: boolean } | null = null;
let dismissedSnapshotNotice: string | null = null;
let toastTimer: number | null = null;

// Local UI state
let sidebarCollapsed = false;
let accountSearch = "";
let selectedAccountTag = "";
let skillsTab: "skills" | "plugins" | "sync_hub" = "skills";
let skillSearch = "";
let languagePref: LanguageMode = loadLanguagePref();
const CAP_STORAGE_KEY = "muse_shared_capabilities_v1";
let sharedCapabilities: SharedCapabilityItem[] = (() => {
  try {
    const raw = localStorage.getItem(CAP_STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw);
      if (Array.isArray(parsed)) return parsed;
    }
  } catch {
    // ignore
  }
  return [];
})();
let capSourceAccountId = "";
let capTargetAccountId = "";
let capPasteOpen = false;
let capPasteText = "";
let miniMode = false;
let splitSecondaryAccountId: string | null = null;
let splitRatio = 0.5;
let preSplitSidebarCollapsed: boolean | null = null;
let splitDualSend = false;

function isSplitViewActive(): boolean {
  if (miniMode || !snapshot || !splitSecondaryAccountId) return false;
  if (splitSecondaryAccountId === snapshot.activeAccountId) return false;
  return snapshot.accounts.some((a) => a.id === splitSecondaryAccountId);
}

async function openSplitView(preferredSecondaryId?: string): Promise<void> {
  if (!snapshot) return;
  if (miniMode) {
    showToast(bi("请先退出迷你模式再开启分屏", "Exit Mini Mode to use Split View"), false);
    return;
  }
  const activeId = snapshot.activeAccountId;
  const candidates = snapshot.accounts.filter((a) => a.id !== activeId);
  if (candidates.length === 0) {
    showToast(bi("至少需要 2 个账号才能开启分屏对照", "Add at least 2 accounts to use Split View"), false);
    return;
  }
  const targetId =
    preferredSecondaryId && candidates.some((a) => a.id === preferredSecondaryId)
      ? preferredSecondaryId
      : candidates.find((a) => snapshot!.warmAccountIds.includes(a.id))?.id || candidates[0].id;

  const wasActive = isSplitViewActive();
  splitSecondaryAccountId = targetId;
  if (!wasActive) {
    preSplitSidebarCollapsed = sidebarCollapsed;
    if (!sidebarCollapsed) {
      sidebarCollapsed = true;
      await api.setSidebarCollapsed(true);
    }
  }
  if (snapshot.activeSection !== "accounts") {
    await api.setSection("accounts");
  }
  const res = await api.setSplitView(targetId, splitRatio);
  splitSecondaryAccountId = res.secondaryAccountId || targetId;
  if (typeof res.ratio === "number" && res.ratio > 0) splitRatio = res.ratio;
  render();
}

async function closeSplitView(): Promise<void> {
  if (!splitSecondaryAccountId) return;
  splitSecondaryAccountId = null;
  splitDualSend = false;
  await api.setSplitView(null);
  if (preSplitSidebarCollapsed !== null) {
    const restore = preSplitSidebarCollapsed;
    preSplitSidebarCollapsed = null;
    if (sidebarCollapsed !== restore) {
      sidebarCollapsed = restore;
      await api.setSidebarCollapsed(restore);
    }
  }
  render();
}

async function swapSplitAccounts(): Promise<void> {
  if (!snapshot || !isSplitViewActive() || !splitSecondaryAccountId || !snapshot.activeAccountId) return;
  const prevActive = snapshot.activeAccountId;
  const nextActive = splitSecondaryAccountId;
  splitSecondaryAccountId = prevActive;
  await api.selectAccount(nextActive);
  await api.setSplitView(prevActive, splitRatio);
  render();
}
let groupIsolateMemory = (() => {
  try { return localStorage.getItem("muse_group_isolate_mem_v1") === "1"; } catch { return false; }
})();
let dynamicAvatarAccent = (() => {
  try { return localStorage.getItem("muse_dynamic_accent_v1") === "1"; } catch { return false; }
})();
let privacyPin = (() => {
  try { return localStorage.getItem("muse_privacy_pin_v1") || ""; } catch { return ""; }
})();
let appLocked = Boolean(privacyPin);
let lockError = "";
let lastAccentAvatarKey = "";
let lastRenderedShellHtml = "";
let lastRenderedShellLang = "";

function applyDynamicAvatarAccent(): void {
  const root = document.documentElement;
  if (!dynamicAvatarAccent || !snapshot) {
    if (lastAccentAvatarKey) {
      root.style.removeProperty("--primary");
      root.style.removeProperty("--primary-soft");
      lastAccentAvatarKey = "";
    }
    return;
  }
  const acc = snapshot.accounts.find((a) => a.id === snapshot?.activeAccountId);
  const src = acc?.avatarUrl || "";
  if (!src) {
    root.style.removeProperty("--primary");
    root.style.removeProperty("--primary-soft");
    lastAccentAvatarKey = "";
    return;
  }
  if (src === lastAccentAvatarKey) return;
  lastAccentAvatarKey = src;
  const img = new Image();
  img.crossOrigin = "anonymous";
  img.onload = () => {
    try {
      const c = document.createElement("canvas");
      c.width = 16;
      c.height = 16;
      const ctx = c.getContext("2d");
      if (!ctx) return;
      ctx.drawImage(img, 0, 0, 16, 16);
      const data = ctx.getImageData(0, 0, 16, 16).data;
      let rSum = 0, gSum = 0, bSum = 0, count = 0;
      for (let i = 0; i < data.length; i += 4) {
        if (data[i + 3] < 128) continue;
        const r = data[i], g = data[i + 1], b = data[i + 2];
        const max = Math.max(r, g, b), min = Math.min(r, g, b);
        if (max - min < 22 || max < 40 || min > 225) continue;
        rSum += r; gSum += g; bSum += b; count += 1;
      }
      if (count < 4) return;
      const r = Math.max(24, Math.min(205, Math.round(rSum / count)));
      const g = Math.max(24, Math.min(185, Math.round(gSum / count)));
      const b = Math.max(24, Math.min(215, Math.round(bSum / count)));
      root.style.setProperty("--primary", `rgb(${r}, ${g}, ${b})`);
      root.style.setProperty("--primary-soft", `rgba(${r}, ${g}, ${b}, 0.12)`);
    } catch {
      // ignore cross-origin canvas taint
    }
  };
  img.src = src;
}

function bi(zh: string, en: string): string {
  // id-ID intentionally returns English here; applyDomI18nPass (and the
  // toast translator) then turn that English into Bahasa Indonesia.
  return resolveLang(languagePref) === "zh-CN" ? zh : en;
}

/** Topbar / command-palette language cycle: EN -> ID -> 中 -> EN. */
function nextLanguageMode(): LanguageMode {
  const cur = resolveLang(languagePref);
  return cur === "en-US" ? "id-ID" : cur === "id-ID" ? "zh-CN" : "en-US";
}

function saveSharedCapabilities(): void {
  try {
    localStorage.setItem(CAP_STORAGE_KEY, JSON.stringify(sharedCapabilities));
  } catch {
    // ignore
  }
}

function mergeSharedCapabilities(incoming: SharedCapabilityItem[]): number {
  let addedOrUpdated = 0;
  for (const item of incoming) {
    const idx = sharedCapabilities.findIndex(
      (x) => x.kind === item.kind && x.name.toLowerCase() === item.name.toLowerCase()
    );
    if (idx >= 0) {
      const prev = sharedCapabilities[idx];
      const mergedSynced = Array.from(new Set([...prev.syncedAccountIds, ...item.syncedAccountIds]));
      sharedCapabilities[idx] = { ...prev, ...item, id: prev.id, syncedAccountIds: mergedSynced };
    } else {
      sharedCapabilities.unshift(item);
    }
    addedOrUpdated += 1;
  }
  saveSharedCapabilities();
  return addedOrUpdated;
}
let groupSplitByMention = (() => {
  try { return localStorage.getItem("muse_group_split_mention_v1") !== "0"; } catch { return true; }
})();
let selectedGroupTargets: MemberKey[] = [];
let selectedAutoChannels: MemberKind[] = [];
let groupDraftInput = "";
let syncPassphrase = "";

const AVATAR_GRADIENTS = [
  "linear-gradient(135deg, #0058d6, #2589ff)",
  "linear-gradient(135deg, #0284c7, #06b6d4)",
  "linear-gradient(135deg, #059669, #10b981)",
  "linear-gradient(135deg, #d97706, #f59e0b)",
  "linear-gradient(135deg, #4f46e5, #6366f1)",
  "linear-gradient(135deg, #0f766e, #0284c7)",
];

function avatarGradientFor(seed: string): string {
  let hash = 0;
  for (let i = 0; i < seed.length; i += 1) {
    hash = (hash * 31 + seed.charCodeAt(i)) >>> 0;
  }
  return AVATAR_GRADIENTS[hash % AVATAR_GRADIENTS.length];
}

type ModalState =
  | null
  | {
      kind: "account";
      editingId: string | null;
      alias: string;
      email: string;
      note: string;
      tags: string;
      proxyUrl: string;
      timezone: string;
      cookieText: string;
      proxyTestMsg: string;
      autoApproveMode: AutoApproveMode;
    }
  | {
      kind: "quick_prompts";
      editingId: string | null;
      label: string;
      content: string;
    }
  | {
      kind: "group";
      editingId: string | null;
      name: string;
      members: MemberKey[];
    }
  | {
      kind: "external_agents";
      editingId: string | null;
      agentKind: ExternalAgentKind;
      name: string;
      baseUrl: string;
      apiKey: string;
      model: string;
      command: string;
      args: string;
      workdir: string;
    }
  | {
      kind: "group_knowledge";
      groupId: string;
      tab: "context" | "skills" | "roles";
      sharedContext: string;
      sharedSkills: GroupSharedSkill[];
      memberRoles: Record<string, string>;
    }
  | {
      kind: "skill_editor";
      editingId: string | null;
      name: string;
      slug: string;
      description: string;
      category: string;
      scope: SkillScope;
      content: string;
    }
  | {
      kind: "plugin_install";
      rawJson: string;
    }
  | {
      kind: "plugin_config";
      pluginId: string;
      customCss: string;
      extraDanger: string;
      cooldownMs: number;
      intervalMins: number;
    }
  | {
      kind: "update";
    }
  | {
      kind: "downloads";
    }
  | {
      kind: "tasks";
      loading: boolean;
      items: ScheduledTaskItem[];
    }
  | {
      kind: "command_palette";
      query: string;
    }
  | {
      kind: "pin_setup";
      pin1: string;
      pin2: string;
      error: string;
    }
  | {
      kind: "relay";
      tab: "lan" | "remote";
      selectedLanIdx: number;
      portInput: string;
      relayUrlInput: string;
      testing?: boolean;
      diagResult?: {
        ok: boolean;
        normalizedUrl: string;
        summary: string;
        hint: string;
        steps: Array<{ id: string; label: string; ok: boolean; detail: string; ms?: number }>;
      } | null;
      troubleshootOpen?: boolean;
      troubleshootInput?: string;
      troubleshootOutcome?: {
        status: "ok" | "warn" | "err";
        title: string;
        reason: string;
        solution: string;
        fixCommand?: string;
        extractedUrl?: string;
      } | null;
    };

function diagnoseRelayLogText(raw: string): {
  status: "ok" | "warn" | "err";
  title: string;
  reason: string;
  solution: string;
  fixCommand?: string;
  extractedUrl?: string;
} {
  const txt = (raw || "").trim();
  const urlMatch = txt.match(/(?:wss?|https?):\/\/[a-z0-9._-]+(?::\d+)?(?:\/[^\s"'<>]*)?/i);
  const extractedUrl = urlMatch ? urlMatch[0].replace(/[.,;)]+$/, "") : undefined;

  if (/Could not detect a directory containing static files/i.test(txt)) {
    return {
      status: "err",
      title: "Wrong deploy directory or command (static-site detection was triggered by mistake)",
      reason: "You ran the deploy command from the wrong directory (relay-worker/wrangler.toml was not found), so Wrangler assumed you were deploying a static site.",
      solution: "First cd into the relay-worker folder in the repo, then run npx wrangler deploy (do not use pages deploy).",
      fixCommand: "cd relay-worker && npx wrangler deploy",
    };
  }
  if (/new_sqlite_classes|must use.*sqlite|Durable Objects.*free plan|10097/i.test(txt)) {
    return {
      status: "err",
      title: "Cloudflare free plan requires the SQLite Durable Object migration",
      reason: "Deploying Durable Objects on a free account requires new_sqlite_classes (already included in the latest version of this repo).",
      solution: "Make sure you have pulled the latest relay-worker/wrangler.toml, then deploy again from the relay-worker directory.",
      fixCommand: "cd relay-worker && npx wrangler deploy",
    };
  }
  if (/workers\.dev subdomain|register a workers\.dev|10063/i.test(txt)) {
    return {
      status: "warn",
      title: "Cloudflare account has no workers.dev subdomain yet",
      reason: "Before deploying a Worker for the first time, a newly registered Cloudflare account needs to claim a free workers.dev subdomain in the web dashboard.",
      solution: "Open dash.cloudflare.com → “Workers & Pages” on the left → follow the prompts to set up a free subdomain once, then run the deploy command again.",
      fixCommand: "cd relay-worker && npx wrangler deploy",
    };
  }
  if (/Authentication error|not logged in|CLOUDFLARE_API_TOKEN|10000|Unable to authenticate/i.test(txt)) {
    return {
      status: "err",
      title: "Not signed in to Cloudflare, or the sign-in has expired",
      reason: "Wrangler in the terminal has no Cloudflare authorization token.",
      solution: "Run the login command first and click “Allow” in the browser to authorize, then deploy.",
      fixCommand: "cd relay-worker && npx wrangler login && npx wrangler deploy",
    };
  }
  if (/Missing entry-point|No wrangler\.(toml|json)|Could not resolve.*index\.js/i.test(txt)) {
    return {
      status: "err",
      title: "Current directory is missing the relay config file (wrangler.toml)",
      reason: "The terminal is not inside the relay-worker directory.",
      solution: "Enter the relay-worker directory in the muse-switcher repo first, then deploy.",
      fixCommand: "cd relay-worker && npx wrangler deploy",
    };
  }
  if (/ENOTFOUND|ETIMEDOUT|ECONNRESET|ECONNREFUSED|fetch failed|certificate/i.test(txt)) {
    return {
      status: "err",
      title: "Terminal network cannot reach the Cloudflare API",
      reason: "The current terminal is not using a proxy, or the local network blocks api.cloudflare.com.",
      solution: "Set the proxy environment variable (HTTPS_PROXY) in the terminal, or turn on system enhanced mode, then retry the deploy.",
    };
  }
  if (/Uploaded|Published|Deployed/i.test(txt) && extractedUrl) {
    return {
      status: "ok",
      title: "Logs show the deploy succeeded! Testing connectivity for you…",
      reason: `Relay address identified from the logs: ${extractedUrl}`,
      solution: "It has been filled into the input above and /health plus the encrypted-channel handshake are being tested — see the results above.",
      extractedUrl,
    };
  }
  if (extractedUrl) {
    return {
      status: "ok",
      title: "Relay address identified, testing whether it works…",
      reason: `Address identified: ${extractedUrl}`,
      solution: "It has been filled into the input above and 3 connectivity self-checks are running — you will see the result in a few seconds.",
      extractedUrl,
    };
  }
  if (/ERROR|✘|failed|Exception|TypeError/i.test(txt)) {
    return {
      status: "err",
      title: "Terminal error detected",
      reason: "This log contains error output; the Worker deploy has not finished.",
      solution: "Please check: 1) Node.js >= 18; 2) the terminal is in the relay-worker directory; 3) you have run npx wrangler login to sign in to Cloudflare.",
      fixCommand: "cd relay-worker && npx wrangler login && npx wrangler deploy",
    };
  }
  return {
    status: "warn",
    title: "No specific error or relay domain identified",
    reason: "You can paste the full terminal output (including error lines or a workers.dev URL), or enter the relay address above and click “Test relay”.",
    solution: "The standard one-click deploy command is:",
    fixCommand: "cd relay-worker && npx wrangler login && npx wrangler deploy",
  };
}

function makeQrSvg(text: string): string {
  try {
    const qr = qrcode(0, "M");
    qr.addData(text);
    qr.make();
    return qr.createSvgTag({ scalable: true, margin: 2 });
  } catch {
    return `<div class="hint-text">Failed to generate QR code</div>`;
  }
}

let modal: ModalState = null;
let modalNeedsAnim = false;
const DISMISSED_UPDATE_KEY = "muse_dismissed_update_ver_v1";
let autoPromptedUpdateVer: string | null = null;

function getDismissedUpdateVersion(): string {
  try {
    return localStorage.getItem(DISMISSED_UPDATE_KEY) || "";
  } catch {
    return "";
  }
}

function rememberDismissedUpdateVersion(ver?: string | null): void {
  if (!ver) return;
  try {
    localStorage.setItem(DISMISSED_UPDATE_KEY, ver);
  } catch {
    // ignore
  }
}

function maybeAutoPromptUpdate(snap: ManagerSnapshot | null): void {
  const upd = snap?.updateState;
  if (!upd?.hasUpdate || !upd.latestVersion || upd.status !== "available") return;
  if (modal !== null) return;
  const ver = upd.latestVersion;
  if (autoPromptedUpdateVer === ver || getDismissedUpdateVersion() === ver) return;
  autoPromptedUpdateVer = ver;
  void openModal({ kind: "update" });
}

/** Proxy label safe to show anywhere: scheme://host:port, never credentials. */
function maskedProxyLabel(proxyUrl: string): string {
  try {
    const u = new URL(proxyUrl.includes("://") ? proxyUrl : `http://${proxyUrl}`);
    return `${u.protocol}//${u.hostname}${u.port ? `:${u.port}` : ""}`;
  } catch {
    return "Dedicated proxy";
  }
}

/**
 * Clear per-account proxy indicator (iOS badge parity + proof):
 * saved (set, account closed) vs on (view open through it) vs
 * active (exit IP inside the account verified against the proxy
 * exit) vs error/mismatch (shown red — a dead proxy never silently
 * falls back to the real IP). Label is host:port, never credentials.
 */
function proxyBadgeHtml(acc: MuseAccountRecord): string {
  if (!acc.proxyUrl) return "";
  const label = maskedProxyLabel(acc.proxyUrl);
  const st = (snapshot?.proxyStates || []).find((s) => s.accountId === acc.id);
  const state = st && st.label === label
    ? st.state
    : snapshot?.warmAccountIds.includes(acc.id) ? "on" : "saved";
  const exit = st?.exitIp ? ` · exit ${st.exitIp}` : "";
  const byState: Record<string, { cls: string; text: string; title: string }> = {
    saved: {
      cls: "muted",
      text: `Proxy saved · ${label}`,
      title: "Set for this account; it applies as soon as the account opens. Saving a proxy applies immediately — no app restart.",
    },
    applying: {
      cls: "warn",
      text: `Proxy applying… · ${label}`,
      title: st?.message || "Reloading the account through the new proxy and checking its exit IP…",
    },
    on: {
      cls: "ok",
      text: `Proxy on · ${label}`,
      title: "This account's view is open through this proxy. Use Check IP to prove the exit IP inside the account.",
    },
    active: {
      cls: "ok",
      text: `Proxy active · ${label}${exit}`,
      title: "Verified: the exit IP inside this account matches the proxy's exit IP.",
    },
    mismatch: {
      cls: "danger",
      text: `Proxy NOT in effect · ${label}${exit}`,
      title: st?.message || "The exit IP inside this account is not the proxy's exit IP.",
    },
    error: {
      cls: "danger",
      text: `Proxy error · ${label}`,
      title: st?.message || "The proxy is unreachable; the account is not falling back to your real IP.",
    },
  };
  const b = byState[state] || byState.saved;
  return `<span class="badge ${b.cls}" title="${esc(b.title)}">${esc(b.text)}</span>`;
}

async function checkProxyExitFor(accountId: string): Promise<void> {
  showToast("Checking exit IP inside the account…");
  const res = await runAction(() => api.checkProxyExit(accountId));
  if (res) showToast(res.message, !res.ok);
}

function esc(s: unknown): string {
  return String(s ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

function showToast(text: string, isError = false): void {
  const toastLang = resolveLang(languagePref);
  const displayText =
    toastLang === "id-ID" ? translateEnToId(text) : toastLang === "en-US" ? translateZhToEn(text) : text;
  localToast = { text: displayText, isError };
  if (toastTimer) window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    localToast = null;
    render();
  }, 4500);
  render();
}

function applyTheme(): void {
  if (snapshot?.platform) {
    document.documentElement.dataset.platform = snapshot.platform;
  }
  const mode = snapshot?.settings.theme ?? "system";
  const prefersDark = window.matchMedia?.("(prefers-color-scheme: dark)").matches;
  const resolved = mode === "system" ? (prefersDark ? "dark" : "light") : mode;
  document.documentElement.dataset.theme = resolved;
}

async function openModal(next: ModalState): Promise<void> {
  modalNeedsAnim = Boolean(next) && (!modal || modal.kind !== next?.kind);
  modal = next;
  await api.setModalOpen(Boolean(next));
  render();
}

async function toggleSidebar(): Promise<void> {
  sidebarCollapsed = !sidebarCollapsed;
  await api.setSidebarCollapsed(sidebarCollapsed);
  render();
}

async function runAction<T>(fn: () => Promise<T>, successMsg?: string): Promise<T | null> {
  try {
    const res = await fn();
    if (successMsg) showToast(successMsg, false);
    return res;
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    showToast(msg.replace(/^Error invoking remote method '[^']+':\s*(Error:\s*)?/, ""), true);
    return null;
  }
}

function memberId(k: MemberKey): string {
  return `${k.kind}:${k.id}`;
}

function resolveMemberName(k: MemberKey): string {
  if (!snapshot) return k.id;
  if (k.kind === "muse") {
    return snapshot.accounts.find((a) => a.id === k.id)?.alias || "Deleted Muse account";
  }
  return snapshot.externalAgents.find((e) => e.id === k.id)?.name || "External Agent";
}

function getActiveGroup(): GroupChatRecord | null {
  if (!snapshot || !snapshot.activeGroupId) return null;
  return snapshot.groupChats.find((g) => g.id === snapshot!.activeGroupId) || null;
}

function getActiveAccount(): MuseAccountRecord | null {
  if (!snapshot || !snapshot.activeAccountId) return null;
  return snapshot.accounts.find((a) => a.id === snapshot!.activeAccountId) || null;
}

function formatBytes(bytes?: number | null): string {
  if (!bytes || bytes <= 0) return "";
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function formatDownloadSize(bytes?: number | null): string {
  const n = Number(bytes || 0);
  if (!Number.isFinite(n) || n <= 0) return "0 KB";
  if (n >= 1024 * 1024 * 1024) return `${(n / (1024 * 1024 * 1024)).toFixed(2)} GB`;
  if (n >= 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(1)} MB`;
  return `${Math.max(1, Math.round(n / 1024))} KB`;
}

function summarizeDownloads(items: DownloadItemRecord[] | undefined) {
  const list = items || [];
  const active = list.filter((d) => d.status === "downloading");
  const done = list.filter((d) => d.status === "done");
  const received = active.reduce((acc, d) => acc + Math.max(0, d.receivedBytes || 0), 0);
  const total = active.reduce((acc, d) => acc + Math.max(0, d.totalBytes || 0), 0);
  const hasKnownTotal = active.length > 0 && active.every((d) => (d.totalBytes || 0) > 0) && total > 0;
  const pct = hasKnownTotal ? Math.max(2, Math.min(100, (received / total) * 100)) : 0;
  const metaText = hasKnownTotal
    ? `${formatDownloadSize(received)} / ${formatDownloadSize(total)}`
    : received > 0
      ? `${formatDownloadSize(received)}`
      : "Preparing…";
  return { list, active, done, received, total, hasKnownTotal, pct, metaText };
}

function renderSidebarDownloadPill(): string {
  const summary = summarizeDownloads(snapshot?.downloads);
  if (summary.active.length > 0) {
    const label = `${summary.active.length} files`;
    return `
      <button class="dl-pill" id="btn-open-downloads-modal" title="View download progress and files">
        <span class="dl-pill-count">${esc(label)}</span>
        <span class="dl-pill-meta" data-dl-pill-meta="1">${esc(summary.metaText)}</span>
        <span class="dl-pill-chev" aria-hidden="true">
          <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><polyline points="9 18 15 12 9 6"/></svg>
        </span>
        <span class="dl-pill-track">
          <span class="dl-pill-fill ${summary.hasKnownTotal ? "" : "indeterminate"}" data-dl-pill-bar="1" style="width:${summary.hasKnownTotal ? summary.pct.toFixed(1) : "38"}%"></span>
        </span>
      </button>
    `;
  }
  if (summary.done.length > 0) {
    const latest = summary.done[0];
    return `
      <button class="dl-pill done" id="btn-open-downloads-modal" title="View recently downloaded files">
        <span class="dl-pill-dot"></span>
        <span class="dl-pill-count">${summary.done.length} saved</span>
        <span class="dl-pill-meta">${esc(latest.filename)}</span>
        <span class="dl-pill-chev" aria-hidden="true">
          <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><polyline points="9 18 15 12 9 6"/></svg>
        </span>
        <span class="dl-pill-track">
          <span class="dl-pill-fill done" style="width:100%"></span>
        </span>
      </button>
    `;
  }
  return "";
}

function sectionHasSidebar(sec: AppSection): boolean {
  return sec === "dashboard" || sec === "accounts" || sec === "groups" || sec === "skills_plugins" || sec === "discord" || sec === "telegram";
}

// ------------------------------------------------------------------ Unified Top Bar

function renderTopBar(): string {
  if (!snapshot) return "";
  if (miniMode) {
    const chips = snapshot.accounts
      .map((acc) => {
        const active = acc.id === snapshot?.activeAccountId;
        const avHtml = acc.avatarUrl
          ? `<img src="${esc(acc.avatarUrl)}" alt="" />`
          : esc((acc.alias || "M").slice(0, 1).toUpperCase());
        return `
          <button class="mini-acc-chip ${active ? "active" : ""}" data-mini-select-acc="${esc(acc.id)}" data-no-drag="1" title="${esc(acc.alias)}">
            <span class="mini-acc-av" style="${acc.avatarUrl ? "" : `background:${avatarGradientFor(acc.id)}`}">${avHtml}</span>
            <span>${esc(acc.alias.slice(0, 10))}</span>
          </button>
        `;
      })
      .join("");
    return `
      <header class="topbar mini-topbar" data-window-drag="1">
        <div class="topbar-left" style="gap:6px;flex:1;min-width:0">
          <div class="mini-acc-rail" data-no-drag="1">${chips}</div>
        </div>
        <div class="topbar-right" style="gap:4px">
          <button class="top-icon-btn" id="btn-toggle-mini-mode" data-no-drag="1" title="${t("miniExpand", languagePref)} (${modKeyLabel()}M)">${ICO.layout}</button>
        </div>
      </header>
    `;
  }
  const sec = snapshot.activeSection;
  const isDark = document.documentElement.dataset.theme === "dark";
  const hasSidebar = sectionHasSidebar(sec);
  const upd = snapshot.updateState;

  let updateBtnHtml = "";
  if (upd?.status === "downloading" || upd?.status === "installing") {
    const pct = Math.round((upd.progress || 0) * 100);
    updateBtnHtml = `<button class="update-pill" id="btn-open-update-modal" data-no-drag="1">${ICO.download} ${t("updating", languagePref)} ${pct}%</button>`;
  } else if (upd?.hasUpdate && upd.latestVersion) {
    updateBtnHtml = `<button class="update-pill pulse" id="btn-open-update-modal" data-no-drag="1" title="${bi("发现新版本，点击查看并自动更新", "New version available")}">${ICO.sparkles} ${t("updatePrefix", languagePref)} v${esc(upd.latestVersion)}</button>`;
  }

  let primaryCta = `<button class="btn sm primary" id="btn-top-primary-cta" data-no-drag="1">${ICO.plus} ${t("addAccount", languagePref)}</button>`;
  if (sec === "groups") {
    primaryCta = `<button class="btn sm primary" id="btn-top-primary-cta" data-no-drag="1">${ICO.plus} ${t("newGroup", languagePref)}</button>`;
  } else if (sec === "skills_plugins") {
    primaryCta =
      skillsTab === "skills"
        ? `<button class="btn sm primary" id="btn-top-primary-cta" data-no-drag="1">${ICO.plus} ${t("newSkill", languagePref)}</button>`
        : skillsTab === "plugins"
          ? `<button class="btn sm primary" id="btn-top-primary-cta" data-no-drag="1">${ICO.plus} ${t("installPlugin", languagePref)}</button>`
          : `<button class="btn sm primary" id="btn-top-primary-cta" data-no-drag="1">${ICO.refresh} ${bi("盘点当前账号", "Audit Active Account")}</button>`;
  } else if (sec === "discord" || sec === "telegram") {
    primaryCta = `<button class="btn sm" id="btn-back-workspace" data-no-drag="1">${t("backWorkspace", languagePref)}</button>`;
  } else if (sec === "sync" || sec === "settings") {
    primaryCta = `<button class="btn sm" id="btn-back-workspace" data-no-drag="1">${t("backWorkspace", languagePref)}</button>`;
  }

  const pendingAuthIds = new Set(
    (snapshot.accountBotStates || []).filter((b) => b.status === "needs_auth").map((b) => b.accountId)
  );
  const pendingAuthCount = snapshot.accounts.filter((a) => pendingAuthIds.has(a.id)).length;

  return `
    <header class="topbar" data-window-drag="1">
      <div class="topbar-left">
        ${
          hasSidebar
            ? `<button class="top-icon-btn ${sidebarCollapsed ? "" : "active"} ${sidebarCollapsed && pendingAuthCount > 0 ? "has-alert-dot" : ""}" id="btn-toggle-sidebar" data-no-drag="1" title="${pendingAuthCount > 0 ? `${pendingAuthCount} accounts awaiting confirmation — expand the sidebar to review` : "Expand / collapse sidebar (" + modKeyLabel() + String.fromCharCode(92) + ")"}">${ICO.sidebar}</button>`
            : ""
        }
        <div class="brand-pill">
          <div class="brand-mark">${BRAND_LOGO_SVG}</div>
          <span class="brand-name">Muse Switcher</span>
        </div>
      </div>

      <nav class="topbar-nav" data-no-drag="1">
        <button class="nav-pill ${sec === "dashboard" ? "active" : ""}" data-nav="dashboard">
          ${ICO.home}
          <span>Dashboard</span>
        </button>
        <button class="nav-pill ${sec === "accounts" ? "active" : ""}" data-nav="accounts">
          ${ICO.layers}
          <span>${t("navAccounts", languagePref)}</span>
          ${
            pendingAuthCount > 0
              ? `<span class="nav-alert-pill" title="${bi(`${pendingAuthCount} 个账号等待确认/批准`, `${pendingAuthCount} account(s) awaiting approval`)}">${t("pendingApprovalCount", languagePref)} ${pendingAuthCount}</span>`
              : snapshot.accounts.length > 0
                ? `<span class="nav-count">${snapshot.accounts.length}</span>`
                : ""
          }
        </button>
        <button class="nav-pill ${sec === "groups" ? "active" : ""}" data-nav="groups">
          ${ICO.groups}
          <span>${t("navGroups", languagePref)}</span>
          ${snapshot.groupChats.length > 0 ? `<span class="nav-count">${snapshot.groupChats.length}</span>` : ""}
        </button>
        <button class="nav-pill ${sec === "skills_plugins" ? "active" : ""}" data-nav="skills_plugins">
          ${ICO.puzzle}
          <span>${t("navSkills", languagePref)}</span>
        </button>
        ${
          discordPluginEnabled()
            ? `<button class="nav-pill ${sec === "discord" ? "active" : ""}" data-nav="discord">
          ${ICO.messageCircle}
          <span>Discord</span>
          ${snapshot.discordState?.status === "connected" ? `<span class="nav-count">●</span>` : ""}
        </button>`
            : ""
        }
        ${
          telegramPluginEnabled()
            ? `<button class="nav-pill ${sec === "telegram" ? "active" : ""}" data-nav="telegram">
          ${ICO.messageCircle}
          <span>Telegram</span>
          ${snapshot.telegramState?.status === "connected" ? `<span class="nav-count">●</span>` : ""}
        </button>`
            : ""
        }
      </nav>

      <div class="topbar-right">
        ${updateBtnHtml}
        ${snapshot.accounts.length > 1 ? `<button class="top-icon-btn ${isSplitViewActive() ? "active" : ""}" id="btn-toggle-split-view" data-no-drag="1" title="${bi(`双号分屏对照 (${modKeyLabel()}⇧\\)`, `Split View (${modKeyLabel()}Shift+\\)`)}">${ICO.columns}</button>` : ""}
        <button class="top-icon-btn" id="btn-open-tasks-modal" data-no-drag="1" title="${t("tasksTitle", languagePref)}">${ICO.calendar}</button>
        <button class="top-icon-btn" id="btn-toggle-mini-mode" data-no-drag="1" title="${t("miniModeTitle", languagePref)}">${ICO.miniWin}</button>
        ${privacyPin ? `<button class="top-icon-btn" id="btn-lock-now" data-no-drag="1" title="${t("settingsPinLockNow", languagePref)}">${ICO.lock}</button>` : ""}
        <button class="top-icon-btn ${snapshot.relayState?.running ? "has-online-dot" : ""}" id="btn-open-relay-modal" data-no-drag="1" title="${snapshot.relayState?.running ? bi("手机互联运行中 · 点击查看扫码配对", "Phone Link running · Click to view QR pairing") : bi("手机互联（Muse Relay）· 手机扫码连接多个 Muse 账号", "Phone Link (Muse Relay) · Scan with your phone to connect multiple Muse accounts")}">${ICO.phone}</button>
        <button class="top-icon-btn ${sec === "sync" ? "active" : ""}" data-nav="sync" data-no-drag="1" title="${bi("加密备份与 WebDAV 同步", "Encrypted backup & WebDAV sync")}">${ICO.sync}</button>
        <button class="top-icon-btn ${sec === "settings" ? "active" : ""}" data-nav="settings" data-no-drag="1" title="${bi("偏好设置与检查更新", "Preferences & check for updates")}">${ICO.settings}</button>
        <button class="top-icon-btn top-lang-btn" id="btn-toggle-lang" data-no-drag="1" data-no-i18n="1" title="${resolveLang(languagePref) === "en-US" ? "Ganti ke Bahasa Indonesia" : resolveLang(languagePref) === "id-ID" ? "切换为简体中文" : "Switch to English"}">${resolveLang(languagePref) === "en-US" ? "ID" : resolveLang(languagePref) === "id-ID" ? "中" : "EN"}</button>
        <button class="top-icon-btn" id="btn-toggle-theme" data-no-drag="1" title="${bi("切换深浅色主题", "Switch light/dark theme")}">${isDark ? ICO.sun : ICO.moon}</button>
        <div class="top-divider"></div>
        ${primaryCta}
      </div>
    </header>
  `;
}

// ------------------------------------------------------------------ Sidebar

let draggedAccountId: string | null = null;

type AutoApproveMode = "off" | "filtered" | "full";

function autoApproveModeOf(acc: MuseAccountRecord): AutoApproveMode {
  if (acc.autoApproveMode === "filtered" || acc.autoApproveMode === "full") return acc.autoApproveMode;
  if (acc.autoApproveMode === "off") return "off";
  return acc.autoApprove ? "filtered" : "off";
}

function renderAccountCard(acc: MuseAccountRecord, idx: number): string {
  if (!snapshot) return "";
  const isActive = snapshot.activeAccountId === acc.id;
  const isWarm = snapshot.warmAccountIds.includes(acc.id);
  const isSyncing = (snapshot.syncingAccountIds || []).includes(acc.id);
  const pageErr = snapshot.accountErrors.find((e) => e.accountId === acc.id);
  const botState = (snapshot.accountBotStates || []).find((b) => b.accountId === acc.id)?.status || "idle";
  const statusCls = pageErr
    ? "err"
    : acc.authState === "logged_out"
      ? "err"
      : botState === "needs_auth"
        ? "warn pulse"
        : botState === "working"
          ? "working pulse"
          : acc.authState === "authenticated"
            ? "ok"
            : "warn";
  const expiry = formatRemainingExpiry(acc.cookieExpiresAtMs, acc.cookieSessionOnly);
  const initial = (acc.alias || "M").slice(0, 1).toUpperCase();
  const grad = avatarGradientFor(acc.id || acc.alias);

  let quotaHtml = "";
  if (acc.quotaDetail) {
    const d = acc.quotaDetail;
    const pct = d.planUsedPercent ?? 0;
    const fillCls = pct >= 95 ? "danger" : pct >= 80 ? "warn" : "";
    const extraPct = typeof d.extraUsedPercent === "number" ? d.extraUsedPercent : null;
    const extraFillCls = extraPct !== null ? (extraPct >= 95 ? "danger" : extraPct >= 80 ? "warn" : "") : "";
    quotaHtml = `
      <div class="quota-box">
        <div class="quota-row">
          <span class="quota-label">${esc(d.planLabel)}</span>
          <strong class="quota-val">${esc(d.planValue)}</strong>
        </div>
        ${
          typeof d.planUsedPercent === "number"
            ? `<div class="quota-bar"><div class="quota-fill ${fillCls}" style="width:${pct}%"></div></div>`
            : ""
        }
        ${d.planSubtext ? `<div class="quota-row"><span style="color:var(--text-muted)">${esc(d.planSubtext)}</span></div>` : ""}
        ${
          d.extraLabel
            ? `<div class="quota-row quota-row-extra">
                <span class="quota-label">${esc(d.extraLabel)}</span>
                <strong class="quota-val">${esc(d.extraValue || "")}</strong>
              </div>
              ${extraPct !== null ? `<div class="quota-bar"><div class="quota-fill ${extraFillCls}" style="width:${extraPct}%"></div></div>` : ""}`
            : ""
        }
      </div>
    `;
  } else if (acc.quotaText && acc.quotaText !== "正在同步额度…") {
    quotaHtml = `<div class="quota-box"><div class="quota-row"><span>Quota</span><strong>${esc(acc.quotaText)}</strong></div></div>`;
  } else if (isSyncing && acc.authState !== "logged_out") {
    quotaHtml = `<div class="quota-box"><div class="quota-row"><span style="color:var(--text-muted)">Syncing quota and status…</span></div><div class="quota-bar"><div class="quota-fill syncing" style="width:45%"></div></div></div>`;
  }

  // Only the currently active account is expanded; prewarmed background accounts stay cleanly collapsed
  const isExpanded = isActive;
  const subText =
    acc.email ||
    acc.note ||
    (acc.authState === "authenticated"
      ? isSyncing
        ? "Signed in · Syncing email and quota…"
        : "Signed in (click the email icon to identify)"
      : "Awaiting sign-in");

  if (!isExpanded) {
    let compactBarPct: number | null = null;
    let compactBarCls = "";
    let compactQuotaLabel = "";
    if (acc.authState === "logged_out") {
      compactQuotaLabel = "Not signed in";
    } else if (pageErr) {
      compactQuotaLabel = "Status error";
    } else if (acc.quotaDetail) {
      const d = acc.quotaDetail;
      const pPct = typeof d.planUsedPercent === "number" ? d.planUsedPercent : null;
      const ePct = typeof d.extraUsedPercent === "number" ? d.extraUsedPercent : null;
      if (pPct !== null && pPct >= 100 && ePct !== null) {
        compactBarPct = ePct;
        compactBarCls = ePct >= 95 ? "danger" : ePct >= 80 ? "warn" : "";
        compactQuotaLabel = `Basic full · Extra ${ePct}%`;
      } else if (pPct !== null) {
        compactBarPct = pPct;
        compactBarCls = pPct >= 95 ? "danger" : pPct >= 80 ? "warn" : "";
        compactQuotaLabel = `${d.planLabel} ${pPct}%`;
      } else {
        compactQuotaLabel = d.planValue || d.planLabel;
      }
    } else if (isSyncing) {
      compactQuotaLabel = "Syncing quota…";
    } else if (acc.quotaText && acc.quotaText !== "正在同步额度…") {
      compactQuotaLabel = acc.quotaText;
    } else {
      compactQuotaLabel = acc.email || "Click to switch";
    }

    const compactExpiry =
      acc.authState !== "logged_out"
        ? expiry.text.replace(/^剩余\s*/, "").replace(/ remaining$/, "")
        : "Not signed in";

    const needsAuth = botState === "needs_auth";
    const compactTitle = `${acc.email || acc.alias}${needsAuth ? " · Awaiting confirmation / approval — click to go" : isWarm ? " · Prewarmed in background — click for instant switch" : ""}`;
    const warmPill =
      needsAuth
        ? `<span class="compact-warm-pill warn pulse-badge">Awaiting confirmation</span>`
        : botState === "working"
          ? `<span class="compact-warm-pill working">Working</span>`
          : isWarm
            ? `<span class="compact-warm-pill" title="Prewarmed in background — click for instant switch">Instant switch</span>`
            : "";
    const pinBadge = acc.pinned ? `<span class="acc-pin-badge" title="Pinned">${ICO.pin}</span>` : "";
    const aaMode = autoApproveModeOf(acc);
    const autoApprovePill = aaMode !== "off" ? `<span class="compact-warm-pill warn" title="Auto-approve ${aaMode === "full" ? "FULL: every standard one-time Allow card is clicked automatically" : "Filtered: ordinary tool Allow buttons are clicked automatically; payment, pure deletes, passwords and sending to people stay manual"}">Auto-approve: ${aaMode === "full" ? "FULL" : "Filtered"}</span>` : "";
    const tagPills =
      acc.tags && acc.tags.length > 0
        ? `<div class="acc-tag-row compact">${acc.tags.slice(0, 3).map((t) => `<span class="acc-tag-pill">${esc(t)}</span>`).join("")}</div>`
        : "";

    return `
      <div class="acc-card compact ${isWarm ? "warm-ready" : ""} ${acc.pinned ? "pinned" : ""} ${needsAuth ? "needs-auth" : ""}" data-select-account="${esc(acc.id)}" draggable="true" title="${esc(compactTitle)}">
        <div class="acc-head">
          <div class="acc-avatar-wrap">
            <div class="acc-avatar compact ${acc.avatarUrl ? "has-photo" : ""}" style="${acc.avatarUrl ? "" : `background:${grad}`}">
              ${acc.avatarUrl ? `<img src="${esc(acc.avatarUrl)}" alt="" draggable="false" />` : esc(initial)}
            </div>
            <span class="acc-status-ring ${statusCls}"></span>
          </div>
          <div class="acc-main">
            <div class="acc-name-row">
              ${pinBadge}
              <span class="acc-name">${esc(acc.alias)}</span>
              ${idx < 9 ? `<span class="kbd">${modKeyLabel()}${idx + 1}</span>` : ""}
            </div>
            <div class="acc-badge-row">
              ${autoApprovePill}
              ${warmPill}
              <span class="compact-expiry ${expiry.tone}">${esc(compactExpiry)}</span>
            </div>
            ${
              needsAuth
                ? `<div class="compact-auth-hint">Awaiting confirmation / approval · Click to handle</div>`
                : `<div class="compact-quota-row">
                    ${
                      isSyncing && compactBarPct === null
                        ? `<div class="quota-bar compact"><div class="quota-fill syncing" style="width:45%"></div></div>`
                        : compactBarPct !== null
                          ? `<div class="quota-bar compact"><div class="quota-fill ${compactBarCls}" style="width:${compactBarPct}%"></div></div>`
                          : ""
                    }
                    <span class="compact-quota-text ${pageErr || acc.authState === "logged_out" ? "danger" : ""}">${esc(compactQuotaLabel)}</span>
                  </div>`
            }
            ${tagPills}
          </div>
          <div class="compact-hover-ops" data-stop-prop="1">
            <button class="icon-op ${splitSecondaryAccountId === acc.id ? "active" : ""}" data-split-open="${esc(acc.id)}" title="${bi("在右侧分屏打开", "Open in Split View")}">${ICO.columns}</button>
            <button class="icon-op ${acc.pinned ? "active" : ""}" data-pin-account="${esc(acc.id)}" title="${acc.pinned ? "Unpin account" : "Pin account"}">${ICO.pin}</button>
            <button class="icon-op" data-edit-account="${esc(acc.id)}" title="Configure account">${ICO.sliders}</button>
            <button class="icon-op danger" data-delete-account="${esc(acc.id)}" title="Delete account">${ICO.trash}</button>
          </div>
        </div>
      </div>
    `;
  }

  return `
    <div class="acc-card ${isActive ? "active" : ""} ${acc.pinned ? "pinned" : ""} ${botState === "needs_auth" ? "needs-auth" : ""}" data-select-account="${esc(acc.id)}" draggable="true">
      <div class="acc-head">
        <div class="acc-avatar-wrap">
          <div class="acc-avatar ${acc.avatarUrl ? "has-photo" : ""}" style="${acc.avatarUrl ? "" : `background:${grad}`}">
            ${acc.avatarUrl ? `<img src="${esc(acc.avatarUrl)}" alt="" draggable="false" />` : esc(initial)}
          </div>
          <span class="acc-status-ring ${statusCls}" title="${esc(pageErr?.message || (botState === "working" ? "Muse Bot is working" : botState === "needs_auth" ? "Awaiting authorization" : acc.authState))}"></span>
        </div>
        <div class="acc-main">
          <div class="acc-name-row">
            ${acc.pinned ? `<span class="acc-pin-badge" title="Pinned">${ICO.pin}</span>` : ""}
            <span class="acc-name">${esc(acc.alias)}</span>
            ${idx < 9 ? `<span class="kbd">${modKeyLabel()}${idx + 1}</span>` : ""}
          </div>
          <div class="acc-sub">${esc(subText)}</div>
        </div>
      </div>

      ${pageErr ? `<div class="msg-err">${esc(pageErr.message)}</div>` : ""}
      ${quotaHtml}

      <div class="acc-meta-row acc-badge-row">
        ${acc.authState !== "logged_out" ? `<span class="badge ${expiry.tone}">${esc(expiry.text)}</span>` : `<span class="badge danger">Not signed in</span>`}
        ${proxyBadgeHtml(acc)}
        ${autoApproveModeOf(acc) !== "off" ? `<span class="badge warn" title="Auto-approve ${autoApproveModeOf(acc) === "full" ? "FULL: every standard one-time Allow card is clicked automatically" : "Filtered: ordinary tool Allow buttons are clicked automatically; payment, pure deletes, passwords and sending to people stay manual"}">Auto-approve: ${autoApproveModeOf(acc) === "full" ? "FULL" : "Filtered"}</span>` : ""}
        ${botState === "working" ? `<span class="badge">Working</span>` : botState === "needs_auth" ? `<span class="badge warn">Awaiting authorization</span>` : isWarm ? `<span class="badge ok">Online</span>` : ""}
        ${isSyncing ? `<span class="badge muted">Syncing…</span>` : ""}
        ${(acc.tags || []).map((t) => `<span class="acc-tag-pill">${esc(t)}</span>`).join("")}
      </div>

      <div class="acc-ops" data-stop-prop="1">
        <button class="btn xs ghost" data-edit-account="${esc(acc.id)}" title="Account settings / Tags / Proxy / Cookie">${ICO.sliders} Configure</button>
        ${acc.proxyUrl ? `<button class="btn xs ghost" data-check-proxy="${esc(acc.id)}" title="Measure the exit IP inside this account's container and compare it with the proxy's exit IP">Check IP</button>` : ""}
        <div class="spacer"></div>
        <button class="icon-op ${acc.pinned ? "active" : ""}" data-pin-account="${esc(acc.id)}" title="${acc.pinned ? "Unpin account" : "Pin account"}">${ICO.pin}</button>
        <button class="icon-op" data-copy-cookie="${esc(acc.id)}" title="Copy Cookie (Netscape)">${ICO.cookie}</button>
        <button class="icon-op" data-meta-center="${esc(acc.id)}" title="Open Meta Account Center to identify email">${ICO.mail}</button>
        <button class="icon-op" data-clear-account="${esc(acc.id)}" title="Clear container and sign in again">${ICO.logout}</button>
        <button class="icon-op danger" data-delete-account="${esc(acc.id)}" title="Delete account">${ICO.trash}</button>
      </div>
    </div>
  `;
}

const GITHUB_REPO_URL = "https://github.com/fallahibagaskara/muse-switcher";
const GITHUB_ISSUE_URL = "https://github.com/fallahibagaskara/muse-switcher/issues/new";

function renderSidebarCommunityBanner(): string {
  return `
    <div class="gh-dock">
      <button class="gh-dock-btn star" data-open-url="${GITHUB_REPO_URL}" title="Like it? Star us on GitHub">
        <span class="gh-dock-ico">${ICO.github}</span>
        <span>Star</span>
      </button>
      <span class="gh-dock-sep"></span>
      <button class="gh-dock-btn issue" data-open-url="${GITHUB_ISSUE_URL}" title="Want more features? File an issue">
        <span class="gh-dock-ico">${ICO.messageCircle}</span>
        <span>File an issue</span>
      </button>
    </div>
  `;
}

function isWinPlatform(): boolean {
  return snapshot?.platform === "win32";
}

function modKeyLabel(): string {
  return isWinPlatform() ? "Ctrl+" : "⌘";
}

function revealInFolderLabel(): string {
  return isWinPlatform() ? "Show in Explorer" : "Show in Finder";
}

function renderSidebar(): string {
  if (!snapshot || !sectionHasSidebar(snapshot.activeSection)) return "";

  const showSnapshotNotice = snapshot.notice && snapshot.notice !== dismissedSnapshotNotice;
  const noticeHtml = localToast
    ? `<div class="notice-bar ${localToast.isError ? "error" : ""}">
        <span class="notice-bar-text">${esc(localToast.text)}</span>
        <button class="notice-bar-close" id="btn-dismiss-notice" title="Dismiss">${ICO.close}</button>
      </div>`
    : showSnapshotNotice
      ? `<div class="notice-bar">
          <span class="notice-bar-text">${esc(snapshot.notice!)}</span>
          <button class="notice-bar-close" id="btn-dismiss-notice" title="Dismiss">${ICO.close}</button>
        </div>`
      : "";

  const collapsedCls = sidebarCollapsed ? "collapsed" : "";

  if (snapshot.activeSection === "accounts" || snapshot.activeSection === "dashboard") {
    const q = accountSearch.trim().toLowerCase();
    const allTags = Array.from(
      new Set(snapshot.accounts.flatMap((a) => a.tags || []).map((t) => t.trim()).filter(Boolean))
    );
    if (selectedAccountTag && !allTags.includes(selectedAccountTag)) {
      selectedAccountTag = "";
    }
    const filtered = snapshot.accounts
      .map((acc, idx) => ({ acc, idx }))
      .filter(({ acc }) => {
        if (selectedAccountTag && !(acc.tags || []).includes(selectedAccountTag)) return false;
        if (!q) return true;
        return (
          acc.alias.toLowerCase().includes(q) ||
          (acc.email || "").toLowerCase().includes(q) ||
          (acc.note || "").toLowerCase().includes(q) ||
          (acc.tags || []).some((t) => t.toLowerCase().includes(q))
        );
      })
      .sort((a, b) => Number(Boolean(b.acc.pinned)) - Number(Boolean(a.acc.pinned)) || a.idx - b.idx);

    const tagBarHtml =
      allTags.length > 0
        ? `<div class="tag-filter-row">
            <button class="tag-chip ${selectedAccountTag === "" ? "active" : ""}" data-filter-tag="">All</button>
            ${allTags.map((t) => `<button class="tag-chip ${selectedAccountTag === t ? "active" : ""}" data-filter-tag="${esc(t)}">${esc(t)}</button>`).join("")}
          </div>`
        : "";

    const cards =
      snapshot.accounts.length === 0
        ? `<div class="hint-text" style="padding:18px 8px;text-align:center">No Muse accounts yet.<br/>Click “Add account” at the top right to get started.</div>`
        : filtered.length === 0
          ? `<div class="hint-text" style="padding:16px 8px;text-align:center">No matching accounts found.</div>`
          : filtered.map(({ acc, idx }) => renderAccountCard(acc, idx)).join("");

    const bgPendingAuth = snapshot.accounts.filter(
      (a) =>
        a.id !== snapshot!.activeAccountId &&
        (snapshot!.accountBotStates || []).some((b) => b.accountId === a.id && b.status === "needs_auth")
    );
    const pendingAuthBanner =
      bgPendingAuth.length > 0
        ? `<button class="auth-alert-banner" data-select-account="${esc(bgPendingAuth[0].id)}" title="Click to switch to this account and handle the confirmation">
            <span class="auth-alert-dot"></span>
            <span class="auth-alert-text">${
              bgPendingAuth.length === 1
                ? `“${esc(bgPendingAuth[0].alias)}” awaiting confirmation / approval`
                : `${bgPendingAuth.length} accounts awaiting confirmation: ${bgPendingAuth.slice(0, 2).map((a) => esc(a.alias)).join(", ")}`
            }</span>
            <span class="auth-alert-go">Go →</span>
          </button>`
        : "";

    return `
      <aside class="sidebar ${collapsedCls}">
        <button class="sidebar-nav-item ${snapshot.activeSection === "dashboard" ? "active" : ""}" data-nav="dashboard">
          <span class="sidebar-nav-left">${ICO.home}<span>Dashboard</span></span>
        </button>
        <div class="sidebar-top">
          <div class="search-box">
            <span class="search-box-ico">${ICO.search}</span>
            <input class="search-input" id="account-search-input" placeholder="Filter accounts / email / tags…" value="${esc(accountSearch)}" />
          </div>
          <button class="icon-op" id="btn-refresh-all" title="Refresh quota for all accounts">${ICO.refresh}</button>
        </div>
        ${tagBarHtml}
        ${pendingAuthBanner}
        ${noticeHtml}
        <div class="sidebar-body">${cards}</div>
        ${renderSidebarDownloadPill()}
        ${renderSidebarCommunityBanner()}
        <div class="sidebar-foot">
          <span>${snapshot.accounts.length} accounts · ${snapshot.warmAccountIds.length} prewarmed</span>
          <span class="kbd">${modKeyLabel()}1-9 to switch accounts</span>
        </div>
      </aside>
    `;
  }

  if (snapshot.activeSection === "groups") {
    const groupCards =
      snapshot.groupChats.length === 0
        ? `<div class="hint-text" style="padding:18px 8px;text-align:center">No group chats yet.<br/>Add multiple Muse accounts or external agents to one group chat to collaborate.</div>`
        : snapshot.groupChats
            .map((g) => {
              const active = snapshot!.activeGroupId === g.id;
              const modeLabel =
                g.workflowMode === "review"
                  ? "Review flow"
                  : g.workflowMode === "a2a_relay"
                    ? "A2A handoff"
                    : "Parallel";
              return `
                <div class="acc-card ${active ? "active" : ""}" data-select-group="${esc(g.id)}">
                  <div class="acc-name-row">
                    <span class="acc-name">${esc(g.name)}</span>
                  </div>
                  <div class="acc-badge-row">
                    <span class="badge">${modeLabel}</span>
                    <span class="badge muted">${g.members.length} members</span>
                  </div>
                  <div class="acc-sub">${g.messages.length} messages · ${g.sharedSkills.filter((s) => s.enabled).length} skills enabled</div>
                  <div class="acc-ops" data-stop-prop="1">
                    <button class="btn xs ghost" data-edit-group="${esc(g.id)}">${ICO.edit} Members</button>
                    <div class="spacer"></div>
                    <button class="icon-op danger" data-delete-group="${esc(g.id)}" title="Delete group chat">${ICO.trash}</button>
                  </div>
                </div>
              `;
            })
            .join("");

    return `
      <aside class="sidebar ${collapsedCls}">
        <div class="sidebar-section-head">
          <span class="sidebar-section-title">Group chat list</span>
          <button class="btn xs" id="btn-manage-ext">${ICO.terminal} API/CLI (${snapshot.externalAgents.length})</button>
        </div>
        ${noticeHtml}
        <div class="sidebar-body">${groupCards}</div>
        ${renderSidebarDownloadPill()}
        <div class="sidebar-foot">
          <span>${snapshot.groupChats.length} group chats · ${snapshot.externalAgents.length} external members</span>
        </div>
      </aside>
    `;
  }

  // skills_plugins
  const enabledSkills = snapshot.skills.filter((s) => s.enabled).length;
  const enabledPlugins = snapshot.plugins.filter((p) => p.enabled).length;
  return `
    <aside class="sidebar ${collapsedCls}">
      <div class="sidebar-section-head">
        <span class="sidebar-section-title">${bi("扩展分类", "Extensions")}</span>
      </div>
      ${noticeHtml}
      <div class="sidebar-body">
        <button class="sidebar-nav-item ${skillsTab === "skills" ? "active" : ""}" data-sp-tab="skills">
          <span class="sidebar-nav-left">${ICO.book}<span>${bi("Skill 技能库", "Skills Library")}</span></span>
          <span class="badge muted">${enabledSkills}/${snapshot.skills.length}</span>
        </button>
        <button class="sidebar-nav-item ${skillsTab === "sync_hub" ? "active" : ""}" data-sp-tab="sync_hub">
          <span class="sidebar-nav-left">${ICO.sync}<span>${bi("跨号能力同步", "Skill & MCP Sync")}</span></span>
          <span class="badge muted">${sharedCapabilities.length}</span>
        </button>
        <button class="sidebar-nav-item ${skillsTab === "plugins" && snapshot.activeSection !== "discord" && snapshot.activeSection !== "telegram" ? "active" : ""}" data-sp-tab="plugins">
          <span class="sidebar-nav-left">${ICO.puzzle}<span>${bi("Muse 插件管理", "Plugins")}</span></span>
          <span class="badge muted">${enabledPlugins}/${snapshot.plugins.length}</span>
        </button>
        ${
          discordPluginEnabled()
            ? `<button class="sidebar-nav-item ${snapshot.activeSection === "discord" ? "active" : ""}" data-nav="discord">
          <span class="sidebar-nav-left">${ICO.messageCircle}<span>Discord</span></span>
          <span class="badge ${snapshot.discordState?.status === "connected" ? "ok" : "muted"}">${snapshot.discordState?.status || "disconnected"}</span>
        </button>`
            : ""
        }
        ${
          telegramPluginEnabled()
            ? `<button class="sidebar-nav-item ${snapshot.activeSection === "telegram" ? "active" : ""}" data-nav="telegram">
          <span class="sidebar-nav-left">${ICO.messageCircle}<span>Telegram</span></span>
          <span class="badge ${snapshot.telegramState?.status === "connected" ? "ok" : "muted"}">${snapshot.telegramState?.status || "disconnected"}</span>
        </button>`
            : ""
        }
        <div class="divider-h"></div>
        <span class="sidebar-section-title" style="padding:2px 4px">${bi("快捷操作", "Quick Actions")}</span>
        <button class="btn sm" id="btn-new-skill" style="justify-content:flex-start">${ICO.plus} ${bi("新建自定义 Skill", "New Custom Skill")}</button>
        <button class="btn sm" id="btn-import-skill-md" style="justify-content:flex-start">${ICO.fileText} ${bi("导入 SKILL.md 文件", "Import SKILL.md")}</button>
        <button class="btn sm" id="btn-scan-skill-dir" style="justify-content:flex-start">${ICO.folder} ${bi("扫描本地 Skills 目录", "Scan Local Folder")}</button>
        <button class="btn sm" id="btn-install-plugin" style="justify-content:flex-start">${ICO.zap} ${bi("安装自定义插件 JSON", "Install Plugin JSON")}</button>
        <button class="btn sm" id="btn-import-plugin-file" style="justify-content:flex-start">${ICO.upload} ${bi("从文件导入插件", "Import Plugin File")}</button>
        <div class="panel-card" style="margin-top:auto;padding:12px">
          <div class="panel-card-title" style="font-size:12px">${ICO.sparkles} ${bi("使用提示", "Tips")}</div>
          <div class="hint-text">
            ${bi(
              "• 在 Muse 输入框输入 <code>/slug</code> 可直接呼出 Skill 快捷补全。<br/>• 「跨号能力同步」可盘点当前号的 Skill/MCP 并一键同步给其他账号。",
              "• Type <code>/slug</code> in Muse composer for quick Skill autocomplete.<br/>• Use Skill & MCP Sync to audit one account and batch-sync to others."
            )}
          </div>
        </div>
      </div>
    </aside>
  `;
}

// ------------------------------------------------------------------ Stages

function renderDashboardStage(): string {
  if (!snapshot) return `<main class="stage"></main>`;
  if (snapshot.accounts.length === 0) {
    return `
      <main class="stage dotted">
        <div class="atelier-empty">
          <div class="atelier-card">
            <div class="atelier-left">
              <div class="atelier-emblem">${BRAND_LOGO_SVG}</div>
              <div class="atelier-kicker">MUSE SWITCHER · MACOS NATIVE</div>
              <h2>Your accounts,<br/>at a glance</h2>
              <p>Add your first Muse account to see its quota, session status, and last sync here — then open it in one click.</p>
              <div class="atelier-actions">
                <button class="btn primary" id="btn-empty-add">${ICO.plus} Sign in or import a Muse account</button>
              </div>
            </div>
          </div>
        </div>
      </main>
    `;
  }

  const cards = snapshot.accounts
    .map((acc) => {
      const q = evaluateAccountQuota(acc);
      const expiry = formatRemainingExpiry(acc.cookieExpiresAtMs, acc.cookieSessionOnly);
      const sessionLabel =
        acc.authState === "logged_out"
          ? "Not signed in"
          : acc.authState === "authenticated"
            ? `Signed in · ${expiry.text}`
            : `Session: ${expiry.text}`;
      const sessionBadgeCls = acc.authState === "logged_out" ? "danger" : q.depleted ? "danger" : q.effectiveUsedPercent >= 80 ? "warn" : "ok";

      let quotaHtml = "";
      if (acc.quotaDetail) {
        const d = acc.quotaDetail;
        const pPct = typeof d.planUsedPercent === "number" ? d.planUsedPercent : null;
        const pCls = pPct !== null && pPct >= 95 ? "danger" : pPct !== null && pPct >= 80 ? "warn" : "";
        quotaHtml = `
          <div class="dash-row"><span class="dash-muted">Quota · </span>${esc(d.planLabel)}${pPct !== null ? ` · ${pPct}% used` : ""}${d.planValue ? ` (${esc(d.planValue)})` : ""}</div>
          ${pPct !== null ? `<div class="dash-quota-bar"><div class="dash-quota-fill ${pCls}" style="width:${Math.min(100, pPct)}%"></div></div>` : ""}
          ${d.extraLabel ? `<div class="dash-row"><span class="dash-muted">Extra · </span>${esc(d.extraLabel)}${typeof d.extraUsedPercent === "number" ? ` · ${d.extraUsedPercent}% used` : ""}${d.extraValue ? ` (${esc(d.extraValue)})` : ""}</div>` : ""}`;
      } else if (acc.quotaText && acc.quotaText !== "正在同步额度…") {
        quotaHtml = `<div class="dash-row"><span class="dash-muted">Quota · </span>${esc(acc.quotaText)}</div>`;
      } else {
        quotaHtml = `<div class="dash-row"><span class="dash-muted">Quota · </span>Syncing quota…</div>`;
      }

      const lastSynced = acc.lastSyncedAtMs
        ? new Date(acc.lastSyncedAtMs).toLocaleString()
        : "Never synced";

      return `
        <div class="dash-card">
          <div class="dash-card-head">
            <div class="dash-card-name">${esc(acc.alias)}${acc.email ? ` <span class="dash-muted">· ${esc(acc.email)}</span>` : ""}</div>
            <span class="badge ${sessionBadgeCls}">${esc(sessionLabel)}</span>
          </div>
          ${quotaHtml}
          <div class="dash-row"><span class="dash-muted">Last synced · </span>${esc(lastSynced)}</div>
          <div class="dash-actions">
            <button class="btn primary sm" data-dash-open="${esc(acc.id)}">Open account</button>
            <button class="btn sm" data-dash-usage="${esc(acc.id)}">View usage</button>
          </div>
        </div>`;
    })
    .join("");

  return `
    <main class="stage">
      <div class="stage-body">
        <div class="centered-canvas" style="max-width:1020px">
          <div class="dash-head"><h2>Dashboard</h2></div>
          <p class="dash-sub">${snapshot.accounts.length} account${snapshot.accounts.length === 1 ? "" : "s"} · ${snapshot.warmAccountIds.length} prewarmed · click a card's button to open it</p>
          <div class="dash-grid">${cards}</div>
        </div>
      </div>
    </main>
  `;
}

function renderAccountsStage(): string {
  const acc = getActiveAccount();
  if (!acc || !snapshot) {
    return `
      <main class="stage dotted">
        <div class="atelier-empty">
          <div class="atelier-card">
            <div class="atelier-left">
              <div class="atelier-emblem">${BRAND_LOGO_SVG}</div>
              <div class="atelier-kicker">MUSE SWITCHER · MACOS NATIVE</div>
              <h2>Drive multiple Muse accounts<br/>in parallel, from one desktop</h2>
              <p>No more repeated QR scans in the browser or cookies leaking between accounts. Each Meta Muse account gets its own WebKit container, proxy, and quota detection — plus multi-account group chats and SKILL.md extensions.</p>
              <div class="atelier-actions">
                <button class="btn primary" id="btn-empty-add">${ICO.plus} Sign in or import a Muse account</button>
                <button class="btn" id="btn-empty-legacy">${ICO.upload} Migrate a legacy extension backup</button>
              </div>
              <div class="hint-text" style="margin-top:4px;display:flex;align-items:center;gap:6px;flex-wrap:wrap">
                <span>Current version v${esc(snapshot?.appVersion || "1.8.4")}</span>
                <span>·</span>
                <button class="btn xs ghost" id="btn-empty-check-update" style="padding:1px 6px">Check for updates</button>
                <span>·</span>
                <button class="btn xs ghost" data-open-url="${GITHUB_REPO_URL}" title="Like it? Star us on GitHub" style="padding:1px 6px">${ICO.github} Star</button>
                <button class="btn xs ghost" data-open-url="${GITHUB_ISSUE_URL}" title="Want more features? File an issue" style="padding:1px 6px">${ICO.messageCircle} Feedback</button>
              </div>
            </div>
            <div class="atelier-right">
              <div class="atelier-steps">
                <div class="atelier-step">
                  <div class="step-num">01</div>
                  <div>
                    <strong>Native container isolation</strong>
                    <span>Each account has its own WKWebsiteDataStore, cookies, proxy, and time zone — instant switching with no refresh and no cross-account leaks.</span>
                  </div>
                </div>
                <div class="atelier-step">
                  <div class="step-num">02</div>
                  <div>
                    <strong>Multi-account group chats</strong>
                    <span>Bring multiple Muse accounts and external API/CLI agents into one group chat, with parallel discussion, review flows, and smart account selection by quota.</span>
                  </div>
                </div>
                <div class="atelier-step">
                  <div class="step-num">03</div>
                  <div>
                    <strong>Skill & plugin workflows</strong>
                    <span>Compatible with standard SKILL.md, in-page /slash skill completion, automatic tool-permission approval, and one-click conversation export.</span>
                  </div>
                </div>
              </div>
              <div class="atelier-shortcuts">
                <span>Shortcuts:</span>
                <span class="kbd" style="margin-left:0">${modKeyLabel()}1–9 switch accounts</span>
                <span class="kbd" style="margin-left:0">${modKeyLabel()}[ / ] prev / next account</span>
                <span class="kbd" style="margin-left:0">${modKeyLabel()}\\ sidebar</span>
              </div>
            </div>
          </div>
        </div>
      </main>
    `;
  }

  const enabledSkills = snapshot.skills.filter((s) => s.enabled && s.scope !== "group_chat");
  const skillOptions = enabledSkills
    .map((s) => `<option value="${esc(s.id)}">/${esc(s.slug)} · ${esc(s.name)}</option>`)
    .join("");
  const grad = avatarGradientFor(acc.id || acc.alias);
  const initial = (acc.alias || "M").slice(0, 1).toUpperCase();
  const hasMultipleAccounts = snapshot.accounts.length > 1;
  const planPct = acc.quotaDetail?.planUsedPercent ?? null;
  const isQuotaTight = planPct !== null && planPct >= 90;
  const quickPrompts = snapshot.quickPrompts || [];

  return `
    <main class="stage">
      <div class="subbar">
        <div class="nav-icon-group">
          <button class="icon-op" id="btn-muse-back" title="Back">${ICO.arrowLeft}</button>
          <button class="icon-op" id="btn-muse-forward" title="Forward">${ICO.arrowRight}</button>
          <button class="icon-op" id="btn-muse-home" title="New chat / Back to Muse home">${ICO.home}</button>
        </div>
        <div class="acc-avatar ${acc.avatarUrl ? "has-photo" : ""}" style="width:22px;height:22px;border-radius:6px;font-size:10.5px;${acc.avatarUrl ? "" : `background:${grad}`}">
          ${acc.avatarUrl ? `<img src="${esc(acc.avatarUrl)}" alt="" draggable="false" />` : esc(initial)}
        </div>
        <span class="subbar-title">${esc(acc.alias)}</span>
        ${proxyBadgeHtml(acc)}
        ${acc.proxyUrl ? `<button class="btn sm" id="btn-check-proxy" title="Measure the exit IP inside this account's container and compare it with the proxy's exit IP">Check IP</button>` : ""}
        <div class="spacer"></div>
        ${
          hasMultipleAccounts
            ? `<button class="btn sm ${isQuotaTight ? "warn-soft" : ""}" id="btn-switch-best-quota" title="Automatically switch to the account with the most remaining quota">${ICO.zap} ${isQuotaTight ? "Quota almost full · Switch to a fuller account" : "Fullest account"}</button>
               <button class="btn sm" id="btn-continue-best" title="Extract the current chat context and continue on the account with the most quota">${ICO.cornerUpRight} Continue chat</button>`
            : ""
        }
        <button class="btn sm" id="btn-open-spaces" title="Open Muse Spaces">${ICO.layout} Spaces</button>
        <button class="btn sm" id="btn-export-md" title="Export the current Muse chat as Markdown">${ICO.download} Export</button>
        <button class="btn sm" id="btn-refresh-cur-quota" title="Sync current account quota">${ICO.zap} Quota</button>
        <button class="icon-op" id="btn-muse-copy-url" title="Copy current page link">${ICO.link}</button>
        <button class="icon-op" id="btn-reload-muse" title="Refresh current page">${ICO.refresh}</button>
      </div>
      <div class="prompt-bar">
        <span class="prompt-bar-label">${ICO.sparkles} Quick prompts</span>
        ${
          isSplitViewActive()
            ? `<button class="prompt-dual-toggle ${splitDualSend ? "active" : ""}" id="btn-toggle-split-dual" title="${bi("开启后点击常用指令或 Skill 将同时填入左右两个账号", "Send prompts/skills to both split panes")}">${ICO.columns} ${splitDualSend ? bi("双号同发", "Both Panes") : bi("仅左屏", "Left Only")}</button>`
            : ""
        }
        <div class="prompt-pills">
          ${quickPrompts
            .map(
              (qp) =>
                `<button class="prompt-pill" data-run-prompt="${esc(qp.id)}" title="${esc(qp.content)}(Click to insert, Shift+Click to send directly)">${esc(qp.label)}</button>`
            )
            .join("")}
          <button class="prompt-pill manage" id="btn-manage-prompts" title="Manage custom quick prompts">${ICO.plus} Manage</button>
        </div>
        <select class="select prompt-skill-select" id="quick-inject-skill">
          <option value="">Quick inject Skill…</option>
          ${skillOptions}
        </select>
      </div>
      ${(() => {
        if (!isSplitViewActive() || !splitSecondaryAccountId) {
          return `
            <div class="stage-empty-simple" style="opacity:0.42;pointer-events:none">
              <p>Loading the dedicated Muse session container for “${esc(acc.alias)}”…</p>
            </div>
          `;
        }
        const secAcc = snapshot!.accounts.find((a) => a.id === splitSecondaryAccountId);
        if (!secAcc) return "";
        const secGrad = avatarGradientFor(secAcc.alias);
        const secInitial = (secAcc.alias || "M").slice(0, 1).toUpperCase();
        const pct = (Math.max(0.28, Math.min(0.72, splitRatio)) * 100).toFixed(2);
        const otherOptions = snapshot!.accounts
          .filter((a) => a.id !== acc.id)
          .map(
            (a) =>
              `<option value="${esc(a.id)}" ${a.id === secAcc.id ? "selected" : ""}>${esc(a.alias)}</option>`
          )
          .join("");
        return `
          <div class="split-stage-shell" id="split-stage-shell">
            <div class="split-header-bar" style="grid-template-columns:calc(${pct}% - 3px) 6px 1fr">
              <div class="split-pane-head primary">
                <div class="acc-avatar ${acc.avatarUrl ? "has-photo" : ""}" style="width:18px;height:18px;border-radius:5px;font-size:9.5px;${acc.avatarUrl ? "" : `background:${grad}`}">
                  ${acc.avatarUrl ? `<img src="${esc(acc.avatarUrl)}" alt="" draggable="false" />` : esc(initial)}
                </div>
                <span class="split-pane-name">${esc(acc.alias)}</span>
                <span class="split-pane-tag">${bi("左屏", "Left")}</span>
              </div>
              <div class="split-header-cap" data-split-drag="1" title="${bi("拖动调整左右比例 · 双击复位 50/50", "Drag to resize · Double-click to reset")}"></div>
              <div class="split-pane-head secondary">
                <div class="acc-avatar ${secAcc.avatarUrl ? "has-photo" : ""}" style="width:18px;height:18px;border-radius:5px;font-size:9.5px;${secAcc.avatarUrl ? "" : `background:${secGrad}`}">
                  ${secAcc.avatarUrl ? `<img src="${esc(secAcc.avatarUrl)}" alt="" draggable="false" />` : esc(secInitial)}
                </div>
                <select class="split-pane-select" id="split-secondary-select" title="${bi("切换右侧分屏账号", "Switch right pane account")}">
                  ${otherOptions}
                </select>
                <span class="split-pane-tag secondary">${bi("右屏", "Right")}</span>
                <div class="spacer"></div>
                <button class="icon-op" id="btn-split-swap" title="${bi("互换左右账号", "Swap left and right")}">${ICO.swap}</button>
                <button class="icon-op" id="btn-split-close" title="${bi("退出分屏", "Exit Split View")}">${ICO.close}</button>
              </div>
            </div>
            <div class="split-divider-track">
              <div class="split-divider" id="split-divider" data-split-drag="1" style="left:calc(${pct}% - 3px)" title="${bi("拖动调整左右比例 · 双击复位 50/50", "Drag to resize · Double-click to reset")}"></div>
            </div>
          </div>
        `;
      })()}
    </main>
  `;
}

function renderGroupStage(): string {
  const g = getActiveGroup();
  if (!g || !snapshot) {
    return `
      <main class="stage dotted">
        <div class="stage-empty-simple">
          <div style="width:54px;height:54px;border-radius:16px;background:var(--primary-soft);color:var(--primary);display:flex;align-items:center;justify-content:center">${ICO.groups}</div>
          <h2 style="font-size:19px;font-weight:750;color:var(--text-main)">Create a multi-account Muse group chat</h2>
          <p style="max-width:440px;line-height:1.6">Bring multiple isolated Muse accounts and OpenAI-compatible API / local CLI agents into a group chat, with parallel discussion, review pipelines, A2A handoffs, and automatic account selection by quota.</p>
          <button class="btn primary" id="btn-empty-group">${ICO.plus} Create group chat</button>
        </div>
      </main>
    `;
  }

  const membersList = g.members.map((m) => ({ key: m, name: resolveMemberName(m) }));
  const isAllSelected = selectedGroupTargets.length === 0 && selectedAutoChannels.length === 0;
  const hasMuseMember = g.members.some((m) => m.kind === "muse");

  const messagesHtml =
    g.messages.length === 0
      ? `<div class="stage-empty-simple"><p>Ask a question below. Mention a specific member, use “@Muse auto-select” to route by remaining quota, or send to all members.</p></div>`
      : g.messages
          .map((msg) => {
            const statusText =
              msg.status === "queued"
                ? "Queued…"
                : msg.status === "sending"
                  ? "Sending…"
                  : msg.status === "streaming"
                    ? "Generating…"
                    : msg.status === "needs_auth"
                      ? "Awaiting authorization"
                      : msg.status === "error"
                        ? "Failed"
                        : "";
            return `
              <div class="msg-card ${msg.role}">
                <div class="msg-head">
                  <span>${esc(msg.senderName)}</span>
                  ${msg.stageLabel ? `<span class="badge">${esc(msg.stageLabel)}</span>` : ""}
                  ${msg.autoRoutedChannel ? `<span class="badge ok">Auto-selected:${esc(msg.autoRoutedChannel)}</span>` : ""}
                  ${statusText ? `<span class="badge ${msg.status === "error" || msg.status === "needs_auth" ? "danger" : "warn"}">${statusText}</span>` : ""}
                </div>
                <div class="msg-body" data-no-i18n="1">${esc(msg.content || (msg.status === "streaming" ? "Waiting for a reply…" : ""))}</div>
                ${msg.error ? `<div class="msg-err">${esc(msg.error)}</div>` : ""}
                ${
                  msg.role === "assistant"
                    ? `<div class="msg-foot">
                        ${msg.content ? `<button class="btn xs ghost" data-pin-msg="${esc(msg.id)}">${ICO.pin} Save context</button>` : ""}
                        ${
                          msg.status === "error" || msg.status === "needs_auth"
                            ? `<button class="btn xs" data-retry-msg="${esc(msg.id)}">${ICO.refresh} Retry</button>`
                            : ""
                        }
                      </div>`
                    : ""
                }
              </div>
            `;
          })
          .join("");

  return `
    <main class="stage">
      <div class="group-wrap">
        <div class="subbar">
          <span class="subbar-title">${esc(g.name)}</span>
          <span class="badge muted">${g.members.length} members</span>
          <div class="spacer"></div>
          <button class="btn sm" id="btn-group-knowledge">${ICO.book} Knowledge & skills (${g.sharedSkills.filter((s) => s.enabled).length})</button>
          <button class="btn sm" id="btn-group-pin-round">${ICO.pin} Save this round</button>
          <button class="btn sm" id="btn-group-new-topic">${ICO.sparkles} New topic</button>
        </div>

        <div class="workflow-bar">
          <span style="color:var(--text-sub);font-weight:550">Collaboration mode</span>
          <div class="seg-group">
            <button class="seg-btn ${g.workflowMode === "parallel" ? "active" : ""}" data-wf-mode="parallel">Parallel</button>
            <button class="seg-btn ${g.workflowMode === "review" ? "active" : ""}" data-wf-mode="review">Review flow</button>
            <button class="seg-btn ${g.workflowMode === "a2a_relay" ? "active" : ""}" data-wf-mode="a2a_relay">A2A handoff</button>
          </div>
          ${
            g.workflowMode === "a2a_relay"
              ? `<span style="color:var(--text-sub)">Handoff limit</span>
                 <div class="seg-group">
                   ${[1, 2, 3]
                     .map(
                       (h) =>
                         `<button class="seg-btn ${g.maxRelayHops === h ? "active" : ""}" data-wf-hops="${h}">${h} hops</button>`
                     )
                     .join("")}
                 </div>`
              : ""
          }
          <span class="hint-text">
            ${
              g.workflowMode === "review"
                ? bi("第1位出初稿 → 中间成员交叉评审 → 末位综合定稿", "1st drafts → middle review → last synthesizes")
                : g.workflowMode === "a2a_relay"
                  ? bi("成员可在回复中 @其他成员 自动接力", "Members can @mention each other to relay")
                  : bi("所有目标成员并行响应", "All target members reply in parallel")
            }
          </span>
          <div class="spacer"></div>
          <button class="btn xs ${groupIsolateMemory ? "primary" : ""}" id="btn-toggle-group-isolate" title="${t("groupIsolateMemTip", languagePref)}">
            ${ICO.shield} ${t("groupIsolateMem", languagePref)}
          </button>
        </div>

        <div class="chat-feed" id="chat-feed">${messagesHtml}</div>

        <div class="chat-composer">
          <div class="chip-row">
            <button class="chip ${isAllSelected ? "active" : ""}" id="chip-target-all">@All members</button>
            ${
              hasMuseMember
                ? `<button class="chip ${selectedAutoChannels.includes("muse") ? "active" : ""}" data-auto-channel="muse">${ICO.zap} @Muse auto-select</button>`
                : ""
            }
            ${membersList
              .map((m) => {
                const active = selectedGroupTargets.some((t) => memberId(t) === memberId(m.key));
                return `<button class="chip ${active ? "active" : ""}" data-toggle-target="${esc(memberId(m.key))}">@${esc(m.name)}</button>`;
              })
              .join("")}
            <div class="spacer"></div>
            <button class="chip ${groupSplitByMention ? "active" : ""}" id="chip-split-mention" title="When on, '@mio task A @yer task B' sends each member only their own task (normal mode only)">${ICO.groups} Split tasks by mention</button>
          </div>
          <div class="composer-box">
            <div class="mention-menu" id="mention-menu" hidden></div>
            <textarea id="group-input" rows="2" placeholder="Ask a group chat question (⌘/Ctrl + Enter to send, supports @member or @Muse)…">${esc(groupDraftInput)}</textarea>
            <button class="btn primary" id="btn-group-send" style="height:36px;padding:0 16px">${ICO.send} Send</button>
          </div>
        </div>
      </div>
    </main>
  `;
}


// ------------------------------------------------------------------ Discord Bridge

interface DiscordFormState {
  dirty: boolean;
  botToken: string;
  channelId: string;
  groupId: string;
  /** cfg.groupId at last sync; a change means a remote /grup switch. */
  syncedGroupId: string;
  streaming: boolean;
  notifyOnComplete: boolean;
  notifyThresholdSecs: number;
  mappingsText: string;
  memberTokens: Record<string, string>;
  reactionReceipts: boolean;
  sensitiveApproval: boolean;
  approverUserId: string;
}

let discordForm: DiscordFormState | null = null;

function discordPluginEnabled(): boolean {
  return Boolean(
    snapshot?.plugins.some((p) => p.id === "builtin-discord-bridge" && p.enabled)
  );
}

function syncDiscordForm(): DiscordFormState {
  const cfg = snapshot?.discordConfig;
  if (discordForm?.dirty && cfg && cfg.groupId !== discordForm.syncedGroupId) {
    // Remote /grup switch: adopt the new group even with unsaved
    // edits elsewhere, so the dropdown reflects it and a later Save
    // does not overwrite it with the stale selection.
    discordForm.groupId = cfg.groupId;
    discordForm.syncedGroupId = cfg.groupId;
  }
  if (!discordForm || !discordForm.dirty) {
    discordForm = {
      dirty: false,
      botToken: "",
      channelId: cfg?.channelId || "",
      groupId: cfg?.groupId || "",
      syncedGroupId: cfg?.groupId || "",
      streaming: cfg?.streaming !== false,
      notifyOnComplete: cfg?.notifyOnComplete !== false,
      notifyThresholdSecs: cfg?.notifyThresholdSecs ?? 60,
      mappingsText: (cfg?.channelMappings || [])
        .map((m) => `${m.channelId}|${m.memberAliases.join(",")}`)
        .join("\n"),
      memberTokens: {},
      reactionReceipts: cfg?.reactionReceipts !== false,
      sensitiveApproval: cfg?.sensitiveApproval !== false,
      approverUserId: cfg?.approverUserId || "",
    };
  }
  return discordForm;
}

function renderDiscordStage(): string {
  if (!snapshot) return `<main class="stage"></main>`;
  const form = syncDiscordForm();
  const cfg = snapshot.discordConfig;
  const st = snapshot.discordState;
  const status = st?.status || "disconnected";
  const statusBadge =
    status === "connected"
      ? `<span class="badge ok">Connected${st?.botUsername ? ` as ${esc(st.botUsername)}` : ""}</span>`
      : status === "connecting"
        ? `<span class="badge warn">Connecting…</span>`
        : `<span class="badge muted">Disconnected</span>`;
  const groupOpts = snapshot.groupChats
    .map(
      (g) =>
        `<option value="${esc(g.id)}" ${form.groupId === g.id ? "selected" : ""}>${esc(g.name)}</option>`
    )
    .join("");
  const memberRows = snapshot.accounts
    .map((acc) => {
      const key = `muse:${acc.id}`;
      const has = cfg?.memberBotTokenKeys.includes(key);
      const botInfo = st?.memberBots?.[key];
      return `
        <div class="field">
          <label>Bot token for @${esc(accountShortName(acc))} ${has ? "(saved)" : ""} ${botInfo ? `· ${esc(botInfo)}` : ""}</label>
          <input class="input" type="password" data-discord-member-token="${esc(key)}"
            placeholder="${has ? "•••••••• (leave empty to keep, __CLEAR__ to remove)" : "Optional: separate bot for this Muse"}"
            value="${esc(form.memberTokens[key] || "")}" autocomplete="off" />
        </div>`;
    })
    .join("");
  const logText = (st?.log || []).slice(-60).join("\n");
  return `
    <main class="stage">
      <div class="subbar">
        <span class="subbar-title">${ICO.messageCircle} Discord Bridge</span>
        ${statusBadge}
        <div class="spacer"></div>
        <button class="btn sm" id="btn-discord-sync-roles">Sync @roles</button>
        ${
          status === "connected" || status === "connecting"
            ? `<button class="btn sm" id="btn-discord-disconnect">Disconnect</button>`
            : `<button class="btn sm primary" id="btn-discord-connect">Connect</button>`
        }
      </div>
      <div class="stage-body">
        <div class="centered-canvas">
          <div class="panel-card" style="padding:16px">
            <div class="panel-card-title">Main bot & group channel</div>
            <div class="panel-card-desc" style="margin-bottom:12px">
              One bot, one group channel. Mention members with @roles (run Sync @roles once),
              @semua for everyone. Commands: !daftar · !kuota · !syncroles · !stop @member · !baru @member · !grup / !grup &lt;name&gt; / !grup-baru &lt;name&gt; (remote group switch).
              Tokens are stored encrypted on this device only.
            </div>
            <div class="field">
              <label>Bot Token ${cfg?.hasBotToken ? "(saved)" : ""}</label>
              <input class="input" id="discord-bot-token" type="password" autocomplete="off"
                placeholder="${cfg?.hasBotToken ? "•••••••• (leave empty to keep, __CLEAR__ to remove)" : "Paste bot token from Discord Developer Portal"}"
                value="${esc(form.botToken)}" />
            </div>
            <div class="field-row" style="gap:12px;align-items:flex-end">
              <div class="field" style="flex:1">
                <label>Channel ID</label>
                <input class="input" id="discord-channel-id" placeholder="e.g. 123456789012345678" value="${esc(form.channelId)}" />
              </div>
              <div class="field" style="flex:1">
                <label>Group chat</label>
                <select class="select" id="discord-group-id">
                  <option value="">Active / first group</option>
                  ${groupOpts}
                </select>
              </div>
            </div>
            <div class="field-row" style="gap:18px;flex-wrap:wrap;margin-top:6px">
              <label class="hint-text"><input type="checkbox" id="discord-streaming" ${form.streaming ? "checked" : ""} /> Streaming replies (edit every ~2.5s)</label>
              <label class="hint-text"><input type="checkbox" id="discord-notify" ${form.notifyOnComplete ? "checked" : ""} /> Ping requester when done</label>
              <label class="hint-text">after
                <input class="input" id="discord-notify-threshold" type="number" min="0" max="3600" style="width:76px;display:inline-block;padding:3px 7px" value="${form.notifyThresholdSecs}" /> seconds
              </label>
            </div>
            <div class="field-row" style="gap:18px;flex-wrap:wrap;margin-top:6px">
              <label class="hint-text"><input type="checkbox" id="discord-reactions" ${form.reactionReceipts ? "checked" : ""} /> Reaction receipts (⏳ working · ✅ done · ❌ error; bot needs Add Reactions)</label>
              <label class="hint-text"><input type="checkbox" id="discord-sensitive-approval" ${form.sensitiveApproval ? "checked" : ""} /> Sensitive-action approval in Discord (delete / send / payment / credential / settings cards ask ✅ Setuju / ❌ Tolak here first, overriding auto-approve)</label>
            </div>
            <div class="field" style="margin-top:10px">
              <label>Approver Discord user ID (only this user can press Setuju/Tolak)</label>
              <input class="input" id="discord-approver-id" placeholder="e.g. 123456789012345678 (Developer Mode → right-click your profile → Copy User ID)" value="${esc(form.approverUserId)}" />
            </div>
            <div class="field" style="margin-top:10px">
              <label>Multi-channel mappings (one per line: channelId|alias1,alias2 — empty aliases = all members)</label>
              <textarea class="textarea mono" id="discord-mappings" rows="3" placeholder="123456789012345678|mio,yer">${esc(form.mappingsText)}</textarea>
            </div>
            <div class="card-actions">
              <button class="btn primary" id="btn-discord-save">Save settings</button>
              <span class="hint-text">Save first, then Connect. Bot needs Message Content Intent + View Channel, Send Messages, Read Message History, Manage Webhooks, Manage Roles, Add Reactions.</span>
            </div>
          </div>
          <div class="panel-card" style="padding:16px;margin-top:14px">
            <div class="panel-card-title">Separate bot per Muse (optional)</div>
            <div class="panel-card-desc" style="margin-bottom:12px">
              Give a member its own bot so @mentions are real user mentions and replies come from that bot.
              Each bot must be invited to the server with the same permissions.
            </div>
            ${memberRows || `<div class="hint-text">No accounts yet.</div>`}
          </div>
          <div class="panel-card" style="padding:16px;margin-top:14px">
            <div class="panel-card-title">Status & log</div>
            ${st?.error ? `<div class="notice-bar error" style="margin:8px 0">${esc(st.error)}</div>` : ""}
            <pre class="discord-log">${esc(logText || "No log yet.")}</pre>
          </div>
        </div>
      </div>
    </main>
  `;
}

function readDiscordFormFromDom(): void {
  const form = syncDiscordForm();
  const val = (id: string) =>
    (document.getElementById(id) as HTMLInputElement | null)?.value ?? "";
  form.botToken = val("discord-bot-token");
  form.channelId = val("discord-channel-id");
  form.groupId = (document.getElementById("discord-group-id") as HTMLSelectElement | null)?.value || "";
  form.streaming = Boolean((document.getElementById("discord-streaming") as HTMLInputElement | null)?.checked);
  form.notifyOnComplete = Boolean((document.getElementById("discord-notify") as HTMLInputElement | null)?.checked);
  form.notifyThresholdSecs = Number(val("discord-notify-threshold") || 60);
  form.mappingsText = (document.getElementById("discord-mappings") as HTMLTextAreaElement | null)?.value || "";
  form.reactionReceipts = Boolean((document.getElementById("discord-reactions") as HTMLInputElement | null)?.checked);
  form.sensitiveApproval = Boolean((document.getElementById("discord-sensitive-approval") as HTMLInputElement | null)?.checked);
  form.approverUserId = val("discord-approver-id");
  document.querySelectorAll<HTMLInputElement>("[data-discord-member-token]").forEach((el) => {
    form.memberTokens[el.dataset.discordMemberToken!] = el.value;
  });
  form.dirty = true;
}

async function saveDiscordForm(): Promise<void> {
  readDiscordFormFromDom();
  const form = syncDiscordForm();
  const channelMappings = form.mappingsText
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean)
    .map((line) => {
      const [channelId, aliases] = line.split("|");
      return {
        channelId: (channelId || "").trim(),
        memberAliases: (aliases || "")
          .split(",")
          .map((a) => a.trim())
          .filter(Boolean),
      };
    })
    .filter((m) => m.channelId);
  await api.updateDiscordConfig({
    botToken: form.botToken,
    channelId: form.channelId,
    groupId: form.groupId,
    streaming: form.streaming,
    notifyOnComplete: form.notifyOnComplete,
    notifyThresholdSecs: form.notifyThresholdSecs,
    channelMappings,
    memberBotTokens: form.memberTokens,
    reactionReceipts: form.reactionReceipts,
    sensitiveApproval: form.sensitiveApproval,
    approverUserId: form.approverUserId,
  });
  if (discordForm) discordForm.dirty = false;
}


// ------------------------------------------------------------------ Telegram Bridge

interface TelegramFormState {
  dirty: boolean;
  botToken: string;
  chatId: string;
  groupId: string;
  /** cfg.groupId at last sync; a change means a remote /grup switch. */
  syncedGroupId: string;
  streaming: boolean;
  notifyOnComplete: boolean;
  notifyThresholdSecs: number;
  memberTokens: Record<string, string>;
}

let telegramForm: TelegramFormState | null = null;

function telegramPluginEnabled(): boolean {
  return Boolean(snapshot?.plugins.some((p) => p.id === "builtin-telegram-bridge" && p.enabled));
}

function syncTelegramForm(): TelegramFormState {
  const cfg = snapshot?.telegramConfig;
  if (telegramForm?.dirty && cfg && cfg.groupId !== telegramForm.syncedGroupId) {
    telegramForm.groupId = cfg.groupId;
    telegramForm.syncedGroupId = cfg.groupId;
  }
  if (!telegramForm || !telegramForm.dirty) {
    telegramForm = {
      dirty: false,
      botToken: "",
      chatId: cfg?.chatId || "",
      groupId: cfg?.groupId || "",
      syncedGroupId: cfg?.groupId || "",
      streaming: cfg?.streaming !== false,
      notifyOnComplete: cfg?.notifyOnComplete !== false,
      notifyThresholdSecs: cfg?.notifyThresholdSecs ?? 60,
      memberTokens: {},
    };
  }
  return telegramForm;
}

function renderTelegramStage(): string {
  if (!snapshot) return `<main class="stage"></main>`;
  const form = syncTelegramForm();
  const cfg = snapshot.telegramConfig;
  const st = snapshot.telegramState;
  const status = st?.status || "disconnected";
  const statusBadge =
    status === "connected"
      ? `<span class="badge ok">Connected${st?.botUsername ? ` as @${esc(st.botUsername)}` : ""}</span>`
      : status === "connecting"
        ? `<span class="badge warn">Connecting…</span>`
        : `<span class="badge muted">Disconnected</span>`;
  const groupOpts = snapshot.groupChats
    .map(
      (g) =>
        `<option value="${esc(g.id)}" ${form.groupId === g.id ? "selected" : ""}>${esc(g.name)}</option>`
    )
    .join("");
  const memberRows = snapshot.accounts
    .map((acc) => {
      const key = `muse:${acc.id}`;
      const has = cfg?.memberBotTokenKeys?.includes(key);
      const username = st?.memberBots?.[key] || (cfg?.memberBotUsernames?.[key] ? `@${cfg.memberBotUsernames[key]}` : "");
      return `
        <div class="field">
          <label>Bot token for @${esc(accountShortName(acc))} ${has ? "(saved)" : ""} ${username ? `· ${esc(username)}` : ""}</label>
          <input class="input" type="password" data-telegram-member-token="${esc(key)}"
            placeholder="${has ? "•••••••• (leave empty to keep, __CLEAR__ to remove)" : "Optional: separate @BotFather bot for this Muse"}"
            value="${esc(form.memberTokens[key] || "")}" autocomplete="off" />
        </div>`;
    })
    .join("");
  const logText = (st?.log || []).slice(-60).join("\n");
  return `
    <main class="stage">
      <div class="subbar">
        <span class="subbar-title">${ICO.messageCircle} Telegram Bridge</span>
        ${statusBadge}
        <div class="spacer"></div>
        ${
          status === "connected" || status === "connecting"
            ? `<button class="btn sm" id="btn-telegram-disconnect">Disconnect</button>`
            : `<button class="btn sm primary" id="btn-telegram-connect">Connect</button>`
        }
      </div>
      <div class="stage-body">
        <div class="centered-canvas">
          <div class="panel-card" style="padding:16px">
            <div class="panel-card-title">Bot & chat</div>
            <div class="panel-card-desc" style="margin-bottom:12px">
              Create a bot with @BotFather, paste its token here, then send /start to your bot:
              it replies with your Chat ID. Only that chat ID is accepted.
              Mention members with @shortname, @semua for everyone.
              Commands: !daftar · !kuota · !stop @member · !baru @member · /grup / /grup &lt;name&gt; / /grup_baru &lt;name&gt; (remote group switch).
              Token is stored encrypted on this device only.
            </div>
            <div class="field">
              <label>Bot Token ${cfg?.hasBotToken ? "(saved)" : ""}</label>
              <input class="input" id="telegram-bot-token" type="password" autocomplete="off"
                placeholder="${cfg?.hasBotToken ? "•••••••• (leave empty to keep, __CLEAR__ to remove)" : "Paste bot token from @BotFather"}"
                value="${esc(form.botToken)}" />
            </div>
            <div class="field-row" style="gap:12px;align-items:flex-end">
              <div class="field" style="flex:1">
                <label>Chat ID (only this chat is accepted)</label>
                <input class="input" id="telegram-chat-id" placeholder="e.g. 123456789 or -1001234567890" value="${esc(form.chatId)}" />
              </div>
              <div class="field" style="flex:1">
                <label>Group chat</label>
                <select class="select" id="telegram-group-id">
                  <option value="">Active / first group</option>
                  ${groupOpts}
                </select>
              </div>
            </div>
            <div class="field-row" style="gap:18px;flex-wrap:wrap;margin-top:6px">
              <label class="hint-text"><input type="checkbox" id="telegram-streaming" ${form.streaming ? "checked" : ""} /> Streaming replies (edit every ~2.5s)</label>
              <label class="hint-text"><input type="checkbox" id="telegram-notify" ${form.notifyOnComplete ? "checked" : ""} /> Notify when done</label>
              <label class="hint-text">after
                <input class="input" id="telegram-notify-threshold" type="number" min="0" max="3600" style="width:76px;display:inline-block;padding:3px 7px" value="${form.notifyThresholdSecs}" /> seconds
              </label>
            </div>
            <div class="card-actions">
              <button class="btn primary" id="btn-telegram-save">Save settings</button>
              <span class="hint-text">Save first, then Connect. For group chats, disable the bot's privacy mode in @BotFather (/setprivacy) so it can read mentions.</span>
            </div>
          </div>
          <div class="panel-card" style="padding:16px;margin-top:14px">
            <div class="panel-card-title">Separate bot per Muse (optional)</div>
            <div class="panel-card-desc" style="margin-bottom:12px">
              Give a member its own @BotFather bot so @username mentions autocomplete in Telegram
              and replies come from that bot. Chat privately with a member bot to talk only to
              that Muse; in a group, mention its @username (plain @shortname split tasks stay
              with the main bot). Add each bot to the group and disable its privacy mode
              (/setprivacy in @BotFather) for group use. Same Chat ID access control applies.
            </div>
            ${memberRows || `<div class="hint-text">No accounts yet.</div>`}
          </div>
          <div class="panel-card" style="padding:16px;margin-top:14px">
            <div class="panel-card-title">Status & log</div>
            ${st?.error ? `<div class="notice-bar error" style="margin:8px 0">${esc(st.error)}</div>` : ""}
            <pre class="discord-log">${esc(logText || "No log yet.")}</pre>
          </div>
        </div>
      </div>
    </main>
  `;
}

function readTelegramFormFromDom(): void {
  const form = syncTelegramForm();
  const val = (id: string) =>
    (document.getElementById(id) as HTMLInputElement | null)?.value ?? "";
  form.botToken = val("telegram-bot-token");
  form.chatId = val("telegram-chat-id");
  form.groupId = (document.getElementById("telegram-group-id") as HTMLSelectElement | null)?.value || "";
  form.streaming = Boolean((document.getElementById("telegram-streaming") as HTMLInputElement | null)?.checked);
  form.notifyOnComplete = Boolean((document.getElementById("telegram-notify") as HTMLInputElement | null)?.checked);
  form.notifyThresholdSecs = Number(val("telegram-notify-threshold") || 60);
  document.querySelectorAll<HTMLInputElement>("[data-telegram-member-token]").forEach((el) => {
    form.memberTokens[el.dataset.telegramMemberToken!] = el.value;
  });
  form.dirty = true;
}

async function saveTelegramForm(): Promise<void> {
  readTelegramFormFromDom();
  const form = syncTelegramForm();
  await api.updateTelegramConfig({
    botToken: form.botToken,
    chatId: form.chatId,
    groupId: form.groupId,
    streaming: form.streaming,
    notifyOnComplete: form.notifyOnComplete,
    notifyThresholdSecs: form.notifyThresholdSecs,
    memberBotTokens: form.memberTokens,
  });
  if (telegramForm) telegramForm.dirty = false;
}

function renderSkillsPluginsStage(): string {
  if (!snapshot) return `<main class="stage"></main>`;

  if (skillsTab === "skills") {
    const q = skillSearch.trim().toLowerCase();
    const filtered = snapshot.skills.filter(
      (s) =>
        !q ||
        s.name.toLowerCase().includes(q) ||
        s.slug.toLowerCase().includes(q) ||
        s.description.toLowerCase().includes(q) ||
        s.category.toLowerCase().includes(q)
    );

    const presetChips = BUILTIN_SKILL_PRESETS.map((p, idx) => {
      const exists = snapshot!.skills.some((s) => s.slug === p.slug);
      return `<button class="btn xs" data-add-preset-skill="${idx}" ${exists ? "disabled" : ""}>${exists ? "✓" : "+"} ${esc(p.name)}</button>`;
    }).join("");

    const groupOpts = snapshot.groupChats
      .map((g) => `<option value="${esc(g.id)}">${esc(g.name)}</option>`)
      .join("");

    const cards = filtered
      .map(
        (sk) => `
          <div class="panel-card ${sk.enabled ? "" : "disabled-card"}">
            <div class="panel-card-head">
              <div>
                <div class="panel-card-title">
                  <span>${esc(sk.name)}</span>
                  <span class="badge">/${esc(sk.slug)}</span>
                  <span class="badge muted">${esc(sk.category)}</span>
                  ${sk.pluginId ? `<span class="badge ok">Included with plugin</span>` : ""}
                </div>
                <div class="panel-card-desc">${esc(sk.description || "No description")}</div>
              </div>
              <input type="checkbox" class="switch" data-toggle-skill="${esc(sk.id)}" ${sk.enabled ? "checked" : ""} />
            </div>
            <div class="skill-preview">${esc(sk.content)}</div>
            <div class="card-actions">
              <button class="btn xs primary" data-inject-skill="${esc(sk.id)}" title="Insert into the current Muse chat box">${ICO.send} Send to Muse</button>
              ${
                snapshot!.groupChats.length > 0
                  ? `<button class="btn xs" data-attach-skill-group="${esc(sk.id)}">${ICO.plus} Add to group chat</button>`
                  : ""
              }
              <div class="spacer"></div>
              <button class="icon-op" data-export-skill="${esc(sk.id)}" title="Export SKILL.md">${ICO.download}</button>
              <button class="icon-op" data-edit-skill="${esc(sk.id)}" title="Edit">${ICO.edit}</button>
              <button class="icon-op danger" data-delete-skill="${esc(sk.id)}" title="Delete">${ICO.trash}</button>
            </div>
          </div>
        `
      )
      .join("");

    return `
      <main class="stage">
        <div class="subbar">
          <span class="subbar-title">${ICO.book} Skill library (SKILL.md compatible)</span>
          <div class="spacer"></div>
          <input class="input" id="skill-search-input" style="width:220px;padding:5px 10px;font-size:12px" placeholder="Search by skill name / slug / category…" value="${esc(skillSearch)}" />
          ${
            snapshot.groupChats.length > 0
              ? `<select class="select" id="attach-target-group" style="width:155px;padding:5px 9px;font-size:12px">${groupOpts}</select>`
              : ""
          }
        </div>
        <div class="stage-body">
          <div class="panel-card" style="margin-bottom:14px;padding:12px 14px">
            <div class="field-row" style="flex-wrap:wrap">
              <span style="font-weight:600;font-size:12.5px">Built-in presets:</span>
              ${presetChips}
              <div class="spacer"></div>
              <span class="hint-text">Directory:<code>${esc(snapshot.settings.skillsWatchDir || snapshot.skillsDir)}</code></span>
            </div>
          </div>
          <div class="section-grid">${cards || `<div class="hint-text">No matching skills.</div>`}</div>
        </div>
      </main>
    `;
  }

  if (skillsTab === "sync_hub") {
    const accounts = snapshot.accounts;
    const defaultSource =
      (capSourceAccountId && accounts.some((a) => a.id === capSourceAccountId)
        ? capSourceAccountId
        : snapshot.activeAccountId || accounts[0]?.id) || "";
    const defaultTarget =
      (capTargetAccountId && accounts.some((a) => a.id === capTargetAccountId)
        ? capTargetAccountId
        : accounts.find((a) => a.id !== defaultSource)?.id || accounts[0]?.id) || "";
    const sourceOpts = accounts
      .map((a) => `<option value="${esc(a.id)}" ${a.id === defaultSource ? "selected" : ""}>${esc(a.alias)}</option>`)
      .join("");
    const targetOpts = accounts
      .map((a) => {
        const unsynced = sharedCapabilities.filter((c) => !c.syncedAccountIds.includes(a.id)).length;
        const suffix = sharedCapabilities.length > 0 ? ` (${bi(`待同步 ${unsynced}`, `${unsynced} pending`)})` : "";
        return `<option value="${esc(a.id)}" ${a.id === defaultTarget ? "selected" : ""}>${esc(a.alias)}${suffix}</option>`;
      })
      .join("");

    const unsyncedForTarget = sharedCapabilities.filter((c) => defaultTarget && !c.syncedAccountIds.includes(defaultTarget));

    const capCards = sharedCapabilities
      .map((c) => {
        const isSyncedToTarget = Boolean(defaultTarget && c.syncedAccountIds.includes(defaultTarget));
        const detailLine =
          c.kind === "mcp"
            ? [c.mcpTransport, c.mcpUrl, c.mcpCommand].filter(Boolean).join(" · ")
            : (c.content || "").slice(0, 220);
        return `
          <div class="panel-card">
            <div class="panel-card-head">
              <div>
                <div class="panel-card-title">
                  <span class="badge ${c.kind === "mcp" ? "ok" : ""}">${c.kind === "mcp" ? "MCP" : "Skill"}</span>
                  <span>${esc(c.name)}</span>
                  <span class="badge muted">${bi("来源", "From")}: ${esc(c.sourceAccountAlias)}</span>
                  ${isSyncedToTarget ? `<span class="badge ok">${t("capSyncedTag", languagePref)}</span>` : ""}
                </div>
                <div class="panel-card-desc">${esc(c.description || bi("无说明", "No description"))}</div>
              </div>
              <button class="icon-op danger" data-delete-cap="${esc(c.id)}" title="${t("capDelete", languagePref)}">${ICO.trash}</button>
            </div>
            ${detailLine ? `<div class="skill-preview">${esc(detailLine)}</div>` : ""}
            <div class="card-actions">
              <button class="btn xs primary" data-sync-one-cap="${esc(c.id)}" ${!defaultTarget ? "disabled" : ""}>${ICO.send} ${bi("同步到目标账号", "Sync to Target")}</button>
              <div class="spacer"></div>
              <span class="hint-text">${bi(`已同步 ${c.syncedAccountIds.length} 个号`, `Synced to ${c.syncedAccountIds.length}`)}</span>
            </div>
          </div>
        `;
      })
      .join("");

    return `
      <main class="stage">
        <div class="subbar">
          <span class="subbar-title">${ICO.sync} ${t("capHubTitle", languagePref)}</span>
          <div class="spacer"></div>
          ${
            accounts.length > 0 && sharedCapabilities.length > 0
              ? `<span class="hint-text">${t("capSyncSelected", languagePref)}</span>
                 <select class="select" id="cap-target-select" style="width:185px;padding:5px 9px;font-size:12px">${targetOpts}</select>
                 <button class="btn sm primary" id="btn-cap-batch-sync" ${unsyncedForTarget.length === 0 ? "disabled" : ""}>${ICO.zap} ${t("capBatchSync", languagePref)} (${unsyncedForTarget.length})</button>`
              : ""
          }
        </div>
        <div class="stage-body">
          <div class="panel-card" style="margin-bottom:14px;padding:14px 16px">
            <div class="panel-card-desc" style="margin-bottom:10px">${t("capHubDesc", languagePref)}</div>
            <div class="field-row" style="flex-wrap:wrap;gap:8px">
              ${
                accounts.length > 0
                  ? `<select class="select" id="cap-source-select" style="width:160px;padding:5px 9px;font-size:12px">${sourceOpts}</select>`
                  : ""
              }
              <button class="btn sm primary" id="btn-cap-send-audit" ${accounts.length === 0 ? "disabled" : ""}>${ICO.send} ${t("capStepAudit", languagePref)}</button>
              <button class="btn sm" id="btn-cap-read-reply" ${accounts.length === 0 ? "disabled" : ""}>${ICO.download} ${t("capStepRead", languagePref)}</button>
              <button class="btn sm" id="btn-cap-toggle-paste">${ICO.fileText} ${t("capStepPaste", languagePref)}</button>
            </div>
            ${
              capPasteOpen
                ? `<div style="margin-top:10px;display:flex;flex-direction:column;gap:8px">
                    <textarea id="cap-paste-textarea" class="textarea mono" rows="5" placeholder="${bi("粘贴 Muse 返回的 JSON 代码块…", "Paste JSON code block returned by Muse…")}">${esc(capPasteText)}</textarea>
                    <div class="field-row">
                      <button class="btn sm primary" id="btn-cap-import-pasted">${ICO.plus} ${bi("解析并入库", "Parse & Import")}</button>
                    </div>
                  </div>`
                : ""
            }
          </div>
          <div class="section-grid">${capCards || `<div class="hint-text">${t("capEmpty", languagePref)}</div>`}</div>
        </div>
      </main>
    `;
  }

  const pluginCards = snapshot.plugins
    .map((pl) => {
      const featureBadges = [
        pl.builtin ? `<span class="badge">Built-in</span>` : `<span class="badge ok">Custom</span>`,
        `<span class="badge muted">v${esc(pl.version)}</span>`,
        pl.customCss ? `<span class="badge muted">CSS</span>` : "",
        pl.slashCommands?.length ? `<span class="badge muted">${pl.slashCommands.length} Slash</span>` : "",
        pl.webhooks?.length ? `<span class="badge muted">${pl.webhooks.length} Webhook</span>` : "",
        pl.bundledSkills?.length ? `<span class="badge muted">${pl.bundledSkills.length} skills</span>` : "",
      ]
        .filter(Boolean)
        .join("");

      const webhooksHtml =
        pl.enabled && pl.webhooks?.length
          ? `<div style="display:flex;flex-direction:column;gap:6px;padding-top:8px;border-top:1px dashed var(--border)">
              ${pl.webhooks
                .map(
                  (wh) => `
                <div class="field-row">
                  <input class="input" data-wh-input="${esc(pl.id)}:${esc(wh.id)}" placeholder="Enter arguments to pass to ${esc(wh.name)}…" style="padding:5px 9px;font-size:12px" />
                  <button class="btn xs primary" data-run-wh="${esc(pl.id)}:${esc(wh.id)}">${ICO.play} ${esc(wh.name)}</button>
                </div>`
                )
                .join("")}
            </div>`
          : "";

      return `
        <div class="panel-card ${pl.enabled ? "" : "disabled-card"}">
          <div class="panel-card-head">
            <div>
              <div class="panel-card-title">
                <span>${esc(pl.name)}</span>
                ${featureBadges}
              </div>
              <div class="panel-card-desc">${esc(pl.description)}</div>
            </div>
            ${pl.id === "builtin-auto-approve" ? `<span class="badge warn" title="Enable per account in the account's Configure dialog">Per-account</span>` : `<input type="checkbox" class="switch" data-toggle-plugin="${esc(pl.id)}" ${pl.enabled ? "checked" : ""} />`}
          </div>
          ${webhooksHtml}
          <div class="card-actions">
            ${
              pl.id === "builtin-auto-approve" ||
              pl.id === "builtin-custom-theme-css" ||
              pl.id === "builtin-quota-keepalive" ||
              pl.id === "builtin-discord-bridge" ||
              pl.id === "builtin-telegram-bridge" ||
              !pl.builtin
                ? `<button class="btn xs" data-config-plugin="${esc(pl.id)}">${ICO.sliders} Configure</button>`
                : ""
            }
            <div class="spacer"></div>
            <button class="icon-op" data-export-plugin="${esc(pl.id)}" title="Export plugin JSON">${ICO.download}</button>
            ${!pl.builtin ? `<button class="icon-op danger" data-delete-plugin="${esc(pl.id)}" title="Uninstall plugin">${ICO.trash}</button>` : ""}
          </div>
        </div>
      `;
    })
    .join("");

  return `
    <main class="stage">
      <div class="subbar">
        <span class="subbar-title">${ICO.puzzle} Muse plugin manager</span>
        <div class="spacer"></div>
        <button class="btn sm primary" id="btn-top-install-plugin">${ICO.plus} Install custom plugin</button>
      </div>
      <div class="stage-body">
        <div class="section-grid">${pluginCards}</div>
      </div>
    </main>
  `;
}

function renderSyncStage(): string {
  if (!snapshot) return `<main class="stage"></main>`;
  const wd = snapshot.settings.webdav;
  const noticeHtml = localToast
    ? `<div class="notice-bar ${localToast.isError ? "error" : ""}" style="margin:0">${esc(localToast.text)}</div>`
    : snapshot.notice
      ? `<div class="notice-bar" style="margin:0">${esc(snapshot.notice)}</div>`
      : "";

  return `
    <main class="stage">
      <div class="stage-body">
        <div class="centered-canvas">
          <div class="canvas-header">
            <div>
              <h1>Encrypted backup & cloud sync</h1>
              <p>All account cookies, proxy settings, group chat history, and Skills/plugins are protected with local AES-256-GCM end-to-end encryption.</p>
            </div>
          </div>
          ${noticeHtml}

          <div class="panel-card">
            <div class="panel-card-title">${ICO.lock} Local encrypted backup file (.musebackup)</div>
            <div class="panel-card-desc">The passphrase is only used locally for PBKDF2-SHA256 key derivation and encryption — it is never uploaded. Import merges incrementally and never overwrites existing local data.</div>
            <div class="field">
              <label>Encryption / decryption passphrase (at least 4 characters)</label>
              <input id="sync-passphrase" class="input" type="password" placeholder="Enter a custom passphrase…" value="${esc(syncPassphrase)}" />
            </div>
            <div class="field-row">
              <button class="btn primary" id="btn-export-backup">${ICO.download} Export encrypted backup</button>
              <button class="btn" id="btn-import-backup">${ICO.upload} Import & merge incrementally</button>
            </div>
          </div>

          <div class="panel-card">
            <div class="panel-card-title">${ICO.cookie} Plain cookies backup (JSON)</div>
            <div class="panel-card-desc">Export every account's name and cookies to a single plain JSON file, or restore accounts from such a file. Unlike the encrypted backup above, this file is not protected by a passphrase — treat it like a password and do not share it.</div>
            <div class="field-row">
              <button class="btn primary" id="btn-export-all-cookies">${ICO.download} Export all cookies</button>
              <button class="btn" id="btn-import-plain-backup">${ICO.upload} Import backup</button>
            </div>
          </div>

          <div class="panel-card">
            <div class="panel-card-title">${ICO.sync} WebDAV end-to-end encrypted cloud sync</div>
            <div class="panel-card-desc">Compatible with standard WebDAV services such as Nutstore, Nextcloud, AList / OpenList, and NAS (HTTPS required on public networks, HTTP allowed on LAN).</div>
            <div class="field">
              <label>WebDAV directory URL</label>
              <input id="wd-url" class="input" placeholder="e.g. https://dav.jianguoyun.com/dav/muse-switcher/" value="${esc(wd.url)}" />
            </div>
            <div class="field-row">
              <div class="field" style="flex:1">
                <label>Username</label>
                <input id="wd-user" class="input" value="${esc(wd.username)}" />
              </div>
              <div class="field" style="flex:1">
                <label>App password</label>
                <input id="wd-pass" class="input" type="password" value="${esc(wd.password)}" />
              </div>
              <div class="field" style="flex:1">
                <label>Sync file name</label>
                <input id="wd-file" class="input" value="${esc(wd.filename)}" />
              </div>
            </div>
            <div class="field-row">
              <button class="btn" id="btn-wd-test">Test connection</button>
              <button class="btn primary" id="btn-wd-push">${ICO.upload} Encrypt & upload</button>
              <button class="btn" id="btn-wd-pull">${ICO.download} Pull & merge</button>
            </div>
          </div>

          <div class="panel-card">
            <div class="panel-card-title">${ICO.puzzle} Migrate from the legacy Chrome extension</div>
            <div class="panel-card-desc">Select a <code>muse-accounts-YYYY-MM-DD.json</code> file exported by the legacy extension to migrate all accounts and sign-in state into isolated desktop containers in one click.</div>
            <div><button class="btn" id="btn-import-legacy-chrome">${ICO.upload} Import legacy extension JSON</button></div>
          </div>
        </div>
      </div>
    </main>
  `;
}

function renderSettingsStage(): string {
  if (!snapshot) return `<main class="stage"></main>`;
  const st = snapshot.settings;
  const upd = snapshot.updateState;
  const isChecking = upd?.status === "checking";
  const isUpdating = upd?.status === "downloading" || upd?.status === "installing";
  const pct = Math.round((upd?.progress || 0) * 100);

  const noticeHtml = localToast
    ? `<div class="notice-bar ${localToast.isError ? "error" : ""}" style="margin:0">${esc(localToast.text)}</div>`
    : snapshot.notice
      ? `<div class="notice-bar" style="margin:0">${esc(snapshot.notice)}</div>`
      : "";

  return `
    <main class="stage">
      <div class="stage-body">
        <div class="centered-canvas">
          <div class="canvas-header">
            <div>
              <h1>${t("settingsTitle", languagePref)}</h1>
              <p>Muse Switcher v${esc(snapshot.appVersion)} · ${isWinPlatform() ? "Native Windows Tauri + WebView2" : "Native macOS AppKit + WKWebView"}</p>
            </div>
          </div>
          ${noticeHtml}

          <div class="panel-card">
            <div class="panel-card-head">
              <div>
                <div class="panel-card-title">
                  ${ICO.sparkles} Software updates & auto-upgrade
                  <span class="badge muted">Current v${esc(snapshot.appVersion)}</span>
                  ${
                    upd?.hasUpdate && upd.latestVersion
                      ? `<span class="badge">New version v${esc(upd.latestVersion)}</span>`
                      : upd?.status === "up_to_date"
                        ? `<span class="badge ok">Up to date</span>`
                        : ""
                  }
                </div>
                <div class="panel-card-desc">${esc(upd?.message || "Check GitHub Releases for new versions, with one-click download, automatic replacement, and restart.")}</div>
              </div>
              <div class="field-row">
                <button class="btn sm" id="btn-check-updates" ${isChecking || isUpdating ? "disabled" : ""}>${ICO.refresh} ${isChecking ? "Checking…" : "Check for updates"}</button>
                ${
                  upd?.hasUpdate
                    ? `<button class="btn sm primary" id="btn-open-update-modal-settings" ${isUpdating ? "disabled" : ""}>${ICO.download} ${isUpdating ? `Updating ${pct}%` : "Update automatically now"}</button>`
                    : ""
                }
              </div>
            </div>
            ${
              isUpdating
                ? `<div class="update-banner">
                    <div class="quota-row"><strong data-upd-progress-msg="1">${esc(upd?.message || "Updating…")}</strong><span data-upd-progress-pct="1">${pct}%</span></div>
                    <div class="quota-bar"><div class="quota-fill" data-upd-progress-bar="1" style="width:${pct}%"></div></div>
                  </div>`
                : ""
            }
            <div class="toggle-row" style="border-top:1px solid var(--border);padding-top:10px">
              <div>
                <strong>Check for updates on launch</strong>
                <small>Silently checks GitHub Releases in the background and shows a subtle notice in the top bar when an update is available.</small>
              </div>
              <input type="checkbox" class="switch" id="set-auto-updates" ${st.autoCheckUpdates !== false ? "checked" : ""} />
            </div>
          </div>

          <div class="panel-card">
            <div class="panel-card-title">General & keep-alive</div>
            <div class="toggle-row">
              <div>
                <strong>Auto-approve tool permissions — per account, off by default</strong>
                <small>There is no global switch. Open an account's Configure dialog and choose Off, Filtered or Full for that account only; its card then shows the mode badge, and the account is watched in the background even if you never open its chat. Only exact one-time “Allow”/“Approve” buttons on standard tool-approval cards are clicked, and “Always allow” is never clicked in either mode. Filtered keeps payment/purchase, sending email or messages to people, pure deletes, password/credential/security changes and anything ambiguous manual, while publish/post/upload/schedule cards pass. Full allows every standard one-time Allow card, including payment, deletes and passwords. The setting is local to this device and is not included in cookie backups or sync.</small>
                <small>${(snapshot.accounts || []).filter((a) => autoApproveModeOf(a) !== "off").length} account(s) currently marked (${(snapshot.accounts || []).filter((a) => autoApproveModeOf(a) === "filtered").length} Filtered, ${(snapshot.accounts || []).filter((a) => autoApproveModeOf(a) === "full").length} Full).</small>
                ${
                  (snapshot.autoApproveLog || []).length > 0
                    ? `<small>Recent auto-approvals: ${(snapshot.autoApproveLog || []).slice(-10).reverse().map((e) => `${esc(new Date(e.atMs).toLocaleString())} · ${esc(e.alias)} · “${esc(e.label)}”${e.mode ? ` (${esc(e.mode)})` : ""}`).join(" &nbsp;|&nbsp; ")}</small>`
                    : `<small>No auto-approvals logged yet.</small>`
                }
              </div>
            </div>
            <div class="toggle-row">
              <div>
                <strong>Max prewarmed accounts on the same network</strong>
                <small>Accounts without a dedicated proxy share the same network exit. By default, at most 2 recently used accounts are prewarmed, balancing instant switching and account safety. Accounts with a dedicated proxy are not subject to this limit.</small>
              </div>
              <select id="set-same-proxy-limit" class="select" style="min-width:205px">
                ${[
                  { v: 1, label: "Only the current 1 (safest)" },
                  { v: 2, label: "At most 2 (recommended)" },
                  { v: 3, label: "At most 3 (smoother)" },
                  { v: 8, label: "At most 8 (prewarm all)" },
                ]
                  .map((opt) => {
                    const cur = st.isolateSameProxyKeepAlive ? 1 : (st.sameProxyWarmLimit ?? 2);
                    const matched = cur === opt.v || (opt.v === 8 && cur > 3);
                    return `<option value="${opt.v}" ${matched ? "selected" : ""}>${opt.label}</option>`;
                  })
                  .join("")}
              </select>
            </div>
            <div class="toggle-row">
              <div>
                <strong>Silently hibernate background accounts (reduces same-IP risk controls)</strong>
                <small>After switching away, automatically pauses hidden accounts' background connections and heartbeat requests, and unloads idle hidden WebViews after 4 minutes to save memory and battery; resumes seamlessly when you switch back. Accounts with auto-approve on stay loaded so their watcher keeps running.</small>
              </div>
              <input type="checkbox" class="switch" id="set-pause-bg-conns" ${st.pauseBackgroundConnections !== false ? "checked" : ""} />
            </div>
            <div class="toggle-row">
              <div>
                <strong>Free background memory now</strong>
                <small>Immediately unloads hidden background WebView processes to reclaim RAM (login sessions and cookies stay saved on disk). Accounts with auto-approve on are kept running so their watcher never stops.</small>
              </div>
              <button class="btn sm" id="btn-free-bg-memory">${ICO.zap} Free RAM</button>
            </div>
            <div class="toggle-row">
              <div>
                <strong>Background task & authorization alerts (macOS notifications)</strong>
                <small>Sends a system notification when a background or minimized Muse account finishes replying or is awaiting authorization — click to jump straight to that account.</small>
              </div>
              <input type="checkbox" class="switch" id="set-desktop-notify" ${st.desktopNotifications !== false ? "checked" : ""} />
            </div>
            <div class="toggle-row">
              <div>
                <strong>Minimize to the system tray when the window closes</strong>
                <small>Keeps the menu-bar shortcut and background keep-alive state.</small>
              </div>
              <input type="checkbox" class="switch" id="set-tray" ${st.minimizeToTray ? "checked" : ""} />
            </div>
            <div class="toggle-row">
              <div>
                <strong>Background silent keep-alive / quota check interval</strong>
                <small>Set to 0 for manual refresh only.</small>
              </div>
              <select id="set-sync-interval" class="select" style="width:140px">
                ${[0, 5, 15, 30, 60]
                  .map(
                    (m) =>
                      `<option value="${m}" ${st.silentSyncIntervalMins === m ? "selected" : ""}>${m === 0 ? "Manual only (0)" : `Every ${m} minutes`}</option>`
                  )
                  .join("")}
              </select>
            </div>
            <div class="toggle-row">
              <div>
                <strong>${t("settingsLangTitle", languagePref)}</strong>
                <small>${t("settingsLangDesc", languagePref)}</small>
              </div>
              <select id="set-language" class="select" style="width:140px">
                <option value="auto" ${languagePref === "auto" ? "selected" : ""}>${t("settingsLangAuto", languagePref)}</option>
                <option value="zh-CN" ${languagePref === "zh-CN" ? "selected" : ""}>简体中文</option>
                <option value="en-US" ${languagePref === "en-US" ? "selected" : ""}>English</option>
                <option value="id-ID" ${languagePref === "id-ID" ? "selected" : ""}>Bahasa Indonesia</option>
              </select>
            </div>
            <div class="toggle-row">
              <div>
                <strong>${t("settingsThemeTitle", languagePref)}</strong>
                <small>${t("settingsThemeDesc", languagePref)}</small>
              </div>
              <select id="set-theme" class="select" style="width:140px">
                <option value="system" ${st.theme === "system" ? "selected" : ""}>${t("settingsThemeAuto", languagePref)}</option>
                <option value="light" ${st.theme === "light" ? "selected" : ""}>${t("settingsThemeLight", languagePref)}</option>
                <option value="dark" ${st.theme === "dark" ? "selected" : ""}>${t("settingsThemeDark", languagePref)}</option>
              </select>
            </div>
            <div class="toggle-row">
              <div>
                <strong>${bi("随头像动态强调色（可选）", "Dynamic Avatar Accent (Optional)")}</strong>
                <small>${bi("开启后自动提取当前 Muse 头像主色调微调界面强调色；关闭则保持默认主题色。", "Subtly adapts accent color from active Muse avatar; off keeps default accent.")}</small>
              </div>
              <input type="checkbox" class="switch" id="set-dynamic-accent" ${dynamicAvatarAccent ? "checked" : ""} />
            </div>
            <div class="toggle-row">
              <div>
                <strong>${t("settingsPinTitle", languagePref)}</strong>
                <small>${t("settingsPinDesc", languagePref)}</small>
              </div>
              <div class="field-row" style="gap:6px">
                <button class="btn sm" id="btn-open-pin-setup">${ICO.lock} ${privacyPin ? t("settingsPinChange", languagePref) : t("settingsPinSet", languagePref)}</button>
                ${privacyPin ? `<button class="btn sm" id="btn-settings-lock-now">${t("settingsPinLockNow", languagePref)}</button>` : ""}
                ${privacyPin ? `<button class="btn sm danger" id="btn-clear-pin">${t("settingsPinClear", languagePref)}</button>` : ""}
              </div>
            </div>
          </div>

          <div class="panel-card">
            <div class="panel-card-title">Muse site selector adapter overrides (Advanced)</div>
            <div class="panel-card-desc">If a muse.ai front-end DOM update stops group chat from finding the input box or reply area, override the selector configuration here (JSON array).</div>
            <textarea id="site-adapters-json" class="textarea mono" rows="8" placeholder="Leave blank to use the built-in Muse adapter rules…">${esc(snapshot.siteAdapters.overrideJson || JSON.stringify(snapshot.siteAdapters.adapters[0], null, 2))}</textarea>
            <div class="field-row">
              <button class="btn primary" id="btn-save-adapters">Save adapter overrides</button>
              <button class="btn" id="btn-reset-adapters">Restore defaults</button>
            </div>
          </div>

          <div class="panel-card">
            <div class="panel-card-head">
              <div>
                <div class="panel-card-title">${ICO.github} Open-source repo & feedback</div>
                <div class="panel-card-desc">If you like it, please Star the repo. For feature requests or issues, file an Issue.</div>
              </div>
              <div class="field-row">
                <button class="btn sm primary" data-open-url="${GITHUB_REPO_URL}">${ICO.github} Star</button>
                <button class="btn sm" data-open-url="${GITHUB_ISSUE_URL}">${ICO.messageCircle} File an issue</button>
              </div>
            </div>
          </div>

          <div class="panel-card">
            <div class="panel-card-title">Local data directory</div>
            <div class="hint-text">Data directory:<code>${esc(snapshot.userDataDir)}</code><br/>Skills directory:<code>${esc(snapshot.skillsDir)}</code></div>
          </div>
        </div>
      </div>
    </main>
  `;
}

// ------------------------------------------------------------------ Modals

function renderModal(): string {
  if (!modal || !snapshot) return "";

  const modalBackdropCls = modalNeedsAnim ? "modal-backdrop animate-in" : "modal-backdrop";
  const modalBoxCls = modalNeedsAnim ? "modal-box animate-in" : "modal-box";

  if (modal.kind === "relay") {
    const rm = modal;
    const cfg = snapshot.settings.relay || {
      enabled: false,
      port: 17420,
      token: "",
      relayUrl: "",
      roomId: "",
      e2eeKey: "",
      mobileBaseUrl: "https://fallahibagaskara.github.io/muse-switcher/mobile/",
    };
    const st = snapshot.relayState;
    const lanUrls = st?.lanUrls || [];
    const safeIdx = Math.min(rm.selectedLanIdx, Math.max(0, lanUrls.length - 1));
    const activeLanBase = lanUrls[safeIdx] || "";
    const activeLanPairUrl = activeLanBase && cfg.token ? `${activeLanBase}/#pair=${cfg.token}` : st?.pairUrl || "";
    const remotePairUrl = st?.remotePairUrl || "";

    const statusBadge = !cfg.enabled
      ? `<span class="relay-status-pill">Not enabled</span>`
      : rm.tab === "remote"
        ? st?.remoteConnected
          ? `<span class="relay-status-pill ok">● Public encrypted relay connected${st.connectedPeers > 0 ? ` · ${st.connectedPeers} phones online` : ""}</span>`
          : `<span class="relay-status-pill">${cfg.relayUrl ? "Connecting to the public relay…" : "No relay address entered"}</span>`
        : st?.running
          ? `<span class="relay-status-pill ok">● LAN service running (port ${st.port})</span>`
          : `<span class="relay-status-pill">Starting LAN service…</span>`;

    return `
      <div class="${modalBackdropCls}" id="modal-backdrop">
        <div class="${modalBoxCls}" style="max-width:560px">
          <div class="modal-head">
            <span>${ICO.phone} Phone Link · Muse Relay</span>
            <button class="icon-op" id="btn-close-modal">${ICO.close}</button>
          </div>
          <div class="modal-body" style="gap:14px">
            <div style="display:flex;align-items:center;justify-content:space-between;gap:12px">
              <div>
                <div style="font-weight:650;font-size:14px">Enable remote connection from your phone</div>
                <div class="hint-text">While the computer stays on, scan the QR code with your phone browser to control all Muse accounts and group chats like an app</div>
              </div>
              <button class="btn sm ${cfg.enabled ? "primary" : ""}" id="btn-relay-toggle">
                ${cfg.enabled ? "Enabled · Click to disable" : "Enable now"}
              </button>
            </div>

            <div style="display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap">
              <div class="seg-group">
                <button class="seg-btn ${rm.tab === "lan" ? "active" : ""}" id="btn-relay-tab-lan">LAN / Tailscale direct</button>
                <button class="seg-btn ${rm.tab === "remote" ? "active" : ""}" id="btn-relay-tab-remote">Public encrypted relay (4G/5G)</button>
              </div>
              ${statusBadge}
            </div>

            ${st?.error ? `<div class="msg-err">${esc(st.error)}</div>` : ""}

            ${
              rm.tab === "lan"
                ? `
              ${
                cfg.enabled && activeLanPairUrl
                  ? `
                <div class="relay-qr-wrap">
                  <div class="relay-qr-box">${makeQrSvg(activeLanPairUrl)}</div>
                  <div class="relay-qr-info">
                    <div style="font-weight:650;font-size:13.5px">Scan with your phone camera to use (can be added to the Home Screen)</div>
                    ${
                      lanUrls.length > 1
                        ? `<div class="field" style="margin:0">
                            <select id="m-relay-lan-select" class="input" style="padding:5px 8px;font-size:12px">
                              ${lanUrls
                                .map(
                                  (u, i) =>
                                    `<option value="${i}" ${i === safeIdx ? "selected" : ""}>${esc(u)}${u.includes("100.") ? " (Tailscale)" : ""}</option>`
                                )
                                .join("")}
                            </select>
                          </div>`
                        : ""
                    }
                    <div class="relay-url-box">${esc(activeLanPairUrl)}</div>
                    <div style="display:flex;gap:8px;flex-wrap:wrap">
                      <button class="btn sm primary" id="btn-copy-lan-pair">Copy pairing link</button>
                      <button class="btn sm" id="btn-open-lan-preview">Preview in this computer's browser</button>
                    </div>
                  </div>
                </div>
              `
                  : `<div class="hint-text" style="padding:18px;text-align:center;background:var(--panel-subtle);border-radius:12px">After clicking “Enable now” above, a LAN / Tailscale QR pairing code will be generated automatically.</div>`
              }
              <div class="field" style="display:flex;flex-direction:row;align-items:center;gap:10px;margin:0">
                <label style="margin:0;white-space:nowrap">Listen port</label>
                <input id="m-relay-port" class="input" type="number" min="1024" max="65535" value="${esc(rm.portInput)}" style="width:110px" />
                <button class="btn sm" id="btn-save-relay-port">Apply port</button>
                <span class="hint-text">Your phone must be on the same Wi-Fi or Tailscale virtual LAN as your computer</span>
              </div>
            `
                : `
              <div class="field" style="margin:0">
                <label>Cloudflare Worker relay address (AES-256-GCM end-to-end encryption — the server cannot see plaintext)</label>
                <div style="display:flex;gap:8px;flex-wrap:wrap">
                  <input id="m-relay-url" class="input mono" value="${esc(rm.relayUrlInput)}" placeholder="e.g. wss://muse-switcher-relay.your-name.workers.dev" style="flex:1;min-width:220px" />
                  <button class="btn sm" id="btn-test-relay-url" ${rm.testing ? "disabled" : ""}>${rm.testing ? "Checking…" : "Test relay"}</button>
                  <button class="btn sm primary" id="btn-save-relay-url" ${rm.testing ? "disabled" : ""}>Save & connect</button>
                </div>
                <div class="hint-text">
                  Free self-hosted (100,000 free requests per day — paste https:// or wss:// directly):
                  <a href="#" data-open-url="https://github.com/fallahibagaskara/muse-switcher/tree/main/relay-worker">See the 1-minute deploy guide</a>
                </div>
              </div>

              ${
                rm.diagResult
                  ? `<div class="relay-diag-card ${rm.diagResult.ok ? "ok" : "err"}">
                      <div class="relay-diag-head">
                        <span>${rm.diagResult.ok ? "✅" : "❌"} ${esc(rm.diagResult.summary)}</span>
                      </div>
                      <div class="relay-diag-steps">
                        ${rm.diagResult.steps
                          .map(
                            (step) => `
                            <div class="relay-diag-step ${step.ok ? "ok" : "err"}">
                              <span class="relay-diag-dot">${step.ok ? "✓" : "✕"}</span>
                              <span class="relay-diag-lbl">${esc(step.label)}</span>
                              <span class="relay-diag-det">${esc(step.detail)}</span>
                            </div>`
                          )
                          .join("")}
                      </div>
                      ${rm.diagResult.hint ? `<div class="relay-diag-hint">💡 ${esc(rm.diagResult.hint)}</div>` : ""}
                    </div>`
                  : ""
              }

              <div class="relay-trouble-box">
                <button class="relay-trouble-toggle" id="btn-toggle-troubleshoot" type="button">
                  <span>🔧 Deploy error / not sure it worked? Paste terminal output for one-click troubleshooting</span>
                  <span>${rm.troubleshootOpen ? "▴" : "▾"}</span>
                </button>
                ${
                  rm.troubleshootOpen
                    ? `<div class="relay-trouble-body">
                        <textarea id="m-relay-troubleshoot" class="input textarea mono" rows="3" placeholder="Paste the full terminal error (e.g. ✘ [ERROR] ...) or the URL printed after deploy here…">${esc(rm.troubleshootInput || "")}</textarea>
                        <div style="display:flex;gap:8px;align-items:center;justify-content:space-between;flex-wrap:wrap">
                          <span class="hint-text">Automatically identifies common deploy errors, or extracts the URL and tests connectivity</span>
                          <button class="btn sm primary" id="btn-run-troubleshoot" ${rm.testing ? "disabled" : ""}>Diagnose now</button>
                        </div>
                        ${
                          rm.troubleshootOutcome
                            ? `<div class="relay-diag-card ${rm.troubleshootOutcome.status}">
                                <div class="relay-diag-head">${
                                  rm.troubleshootOutcome.status === "ok"
                                    ? "✅"
                                    : rm.troubleshootOutcome.status === "warn"
                                      ? "⚠️"
                                      : "❌"
                                } ${esc(rm.troubleshootOutcome.title)}</div>
                                <div class="relay-diag-hint" style="margin-top:4px"><strong>Cause:</strong>${esc(rm.troubleshootOutcome.reason)}</div>
                                <div class="relay-diag-hint" style="margin-top:4px"><strong>Fix:</strong>${esc(rm.troubleshootOutcome.solution)}</div>
                                ${
                                  rm.troubleshootOutcome.fixCommand
                                    ? `<div class="relay-cmd-row">
                                        <code>${esc(rm.troubleshootOutcome.fixCommand)}</code>
                                        <button class="btn sm" id="btn-copy-fix-cmd" data-cmd="${esc(rm.troubleshootOutcome.fixCommand)}">Copy command</button>
                                      </div>`
                                    : ""
                                }
                              </div>`
                            : ""
                        }
                      </div>`
                    : ""
                }
              </div>
              ${
                cfg.enabled && remotePairUrl
                  ? `
                <div class="relay-qr-wrap">
                  <div class="relay-qr-box">${makeQrSvg(remotePairUrl)}</div>
                  <div class="relay-qr-info">
                    <div style="font-weight:650;font-size:13.5px">4G / 5G public end-to-end encrypted pairing code</div>
                    <div class="hint-text">Encryption keys are stored only in the QR code and on local devices; the relay server only forwards ciphertext.</div>
                    <div class="relay-url-box">${esc(remotePairUrl)}</div>
                    <div style="display:flex;gap:8px;flex-wrap:wrap">
                      <button class="btn sm primary" id="btn-copy-remote-pair">Copy public pairing link</button>
                    </div>
                  </div>
                </div>
              `
                  : `<div class="hint-text" style="padding:16px;text-align:center;background:var(--panel-subtle);border-radius:12px">After entering your Cloudflare Worker relay address and enabling the service, a public end-to-end encrypted pairing QR code will appear here.</div>`
              }
            `
            }
          </div>
          <div class="modal-foot" style="justify-content:space-between">
            <button class="btn sm" id="btn-reset-relay-secrets" title="Immediately invalidate the old QR code and paired phones">Reset pairing key</button>
            <button class="btn primary" id="btn-cancel-modal">Done</button>
          </div>
        </div>
      </div>
    `;
  }

  if (modal.kind === "downloads") {
    const items = snapshot.downloads || [];
    const hasFinished = items.some((d) => d.status !== "downloading");
    const rowsHtml =
      items.length === 0
        ? `<div class="hint-text" style="padding:20px 0;text-align:center">No download history</div>`
        : items
            .map((d) => {
              const isDl = d.status === "downloading";
              const isDone = d.status === "done";
              const isErr = d.status === "error";
              const hasTot = (d.totalBytes || 0) > 0;
              const pct = hasTot ? Math.min(100, Math.round((d.receivedBytes / d.totalBytes) * 100)) : 0;
              const meta = isDl
                ? hasTot
                  ? `${formatDownloadSize(d.receivedBytes)} / ${formatDownloadSize(d.totalBytes)} (${pct}%)`
                  : `${formatDownloadSize(d.receivedBytes)} · Downloading…`
                : isDone
                  ? `Saved · ${formatDownloadSize(d.totalBytes || d.receivedBytes)}`
                  : isErr
                    ? `Download failed: ${d.error || "Unknown error"}`
                    : "Cancelled";
              return `
                <div class="dl-modal-item" data-dl-item-id="${esc(d.id)}">
                  <div class="dl-modal-item-top">
                    <div class="dl-modal-item-info">
                      <div class="dl-modal-item-name" title="${esc(d.filename)}">${esc(d.filename)}</div>
                      <div class="dl-modal-item-meta ${isErr ? "danger" : ""}" data-dl-item-meta="${esc(d.id)}">${esc(meta)}</div>
                    </div>
                    <div class="dl-modal-item-ops">
                      ${
                        isDl
                          ? `<button class="btn xs" data-cancel-download="${esc(d.id)}">Cancel</button>`
                          : isDone
                            ? `<button class="btn xs primary" data-reveal-download="${esc(d.path)}">${revealInFolderLabel()}</button>`
                            : ""
                      }
                    </div>
                  </div>
                  ${
                    isDl
                      ? `<div class="quota-bar"><div class="quota-fill ${hasTot ? "" : "syncing"}" data-dl-item-bar="${esc(d.id)}" style="width:${hasTot ? pct : 36}%"></div></div>`
                      : ""
                  }
                </div>
              `;
            })
            .join("");

    return `
      <div class="${modalBackdropCls}" id="modal-backdrop">
        <div class="${modalBoxCls}">
          <div class="modal-head">
            <span>Download manager · Saved to the “Downloads” folder</span>
            <button class="icon-op" id="btn-close-modal">${ICO.close}</button>
          </div>
          <div class="modal-body">
            <div class="dl-modal-list">${rowsHtml}</div>
          </div>
          <div class="modal-foot">
            ${hasFinished ? `<button class="btn" id="btn-clear-downloads">Clear finished</button>` : ""}
            <button class="btn" id="btn-open-downloads-dir">Open downloads folder</button>
            <button class="btn primary" id="btn-cancel-modal">Close</button>
          </div>
        </div>
      </div>
    `;
  }

  if (modal.kind === "update") {
    const upd = snapshot.updateState;
    const isBusy = upd?.status === "downloading" || upd?.status === "installing" || upd?.status === "checking";
    const pct = Math.round((upd?.progress || 0) * 100);
    return `
      <div class="${modalBackdropCls}" id="modal-backdrop">
        <div class="${modalBoxCls}">
          <div class="modal-head">
            <span>Software update · Muse Switcher</span>
            <button class="icon-op" id="btn-close-modal">${ICO.close}</button>
          </div>
          <div class="modal-body">
            <div class="field-row" style="flex-wrap:wrap">
              <span class="badge muted">Current v${esc(snapshot.appVersion)}</span>
              ${
                upd?.latestVersion
                  ? `${ICO.arrowRight}<span class="badge ${upd.hasUpdate ? "" : "ok"}">Latest v${esc(upd.latestVersion)}</span>`
                  : ""
              }
              ${upd?.assetSize ? `<span class="hint-text">Installer is about ${esc(formatBytes(upd.assetSize))}</span>` : ""}
            </div>
            ${upd?.releaseTitle ? `<div style="font-weight:700;font-size:14px">${esc(upd.releaseTitle)}</div>` : ""}
            ${
              upd?.status === "downloading" || upd?.status === "installing"
                ? `<div class="update-banner">
                    <div class="quota-row"><strong data-upd-progress-msg="1">${esc(upd.message || "Updating automatically…")}</strong><span data-upd-progress-pct="1">${pct}%</span></div>
                    <div class="quota-bar"><div class="quota-fill" data-upd-progress-bar="1" style="width:${pct}%"></div></div>
                  </div>`
                : upd?.status === "error"
                  ? `<div class="update-error-banner">
                      <strong>⚠️ Auto-update failed (not restarted)</strong>
                      <div>${esc(upd.message || "Network connection interrupted, download incomplete")}</div>
                      <div class="err-tip">Click "Retry auto-update" below to retry automatically via the compatibility channel; if the network is still limited, click "Go to GitHub" to download the installer manually and install it by overwriting.</div>
                    </div>`
                  : `<div class="hint-text">${esc(upd?.message || "")}</div>`
            }
            ${
              upd?.releaseNotes
                ? `<div class="release-notes-box" data-no-i18n="1">${esc(pickLocalizedReleaseNotes(upd.releaseNotes, resolveLang(languagePref)))}</div>`
                : ""
            }
          </div>
          <div class="modal-foot">
            ${
              upd?.releaseUrl
                ? `<button class="btn" id="btn-open-release-url">Go to GitHub</button>`
                : ""
            }
            ${
              upd?.hasUpdate && upd.downloadUrl
                ? `<button class="btn" id="btn-dismiss-update-later" ${isBusy ? "disabled" : ""}>Later</button>
                   <button class="btn primary" id="btn-install-update-now" ${isBusy ? "disabled" : ""}>${ICO.download} ${isBusy ? "Updating…" : upd.status === "error" ? "Retry auto-update" : "Update automatically & restart now"}</button>`
                : `<button class="btn" id="btn-modal-recheck" ${isBusy ? "disabled" : ""}>${ICO.refresh} Check again</button>
                   <button class="btn primary" id="btn-cancel-modal">Got it</button>`
            }
          </div>
        </div>
      </div>
    `;
  }

  if (modal.kind === "account") {
    return `
      <div class="${modalBackdropCls}" id="modal-backdrop">
        <div class="modal-box">
          <div class="modal-head">
            <span>${modal.editingId ? "Account settings & Cookie import" : "Add Muse account"}</span>
            <button class="icon-op" id="btn-close-modal">${ICO.close}</button>
          </div>
          <div class="modal-body">
            <div class="field">
              <label>Account name / nickname (leave blank to auto-detect the email)</label>
              <input id="m-acc-alias" class="input" placeholder="e.g. Main Muse account / work@gmail.com" value="${esc(modal.alias)}" />
            </div>
            ${modal.editingId ? `
            <div class="field">
              <label>Sign-in email (locks automatically after editing and will not be overwritten by the email bound inside Muse)</label>
              <input id="m-acc-email" class="input" placeholder="Leave blank to auto-detect from Meta Account Center again" value="${esc(modal.email)}" />
            </div>` : ""}
            <div class="field">
              <label>Notes (optional)</label>
              <input id="m-acc-note" class="input" placeholder="e.g. Plus subscription / backup account" value="${esc(modal.note)}" />
            </div>
            <div class="field">
              <label>Group tags (optional, separate multiple tags with commas)</label>
              <input id="m-acc-tags" class="input" placeholder="e.g. primary, research, free backup" value="${esc(modal.tags)}" />
            </div>
            <div class="field">
              <label>Dedicated proxy (optional, supports HTTP / SOCKS5, e.g. http://127.0.0.1:7890)</label>
              <div class="field-row">
                <input id="m-acc-proxy" class="input" placeholder="Leave blank to follow the system proxy" value="${esc(modal.proxyUrl)}" />
                <button class="btn sm" id="btn-test-proxy">Test connection</button>
              </div>
              ${modal.proxyTestMsg ? `<div class="hint-text">${esc(modal.proxyTestMsg)}</div>` : ""}
              <div class="hint-text">Save applies immediately — the account reloads through the new proxy (login kept, popups closed), no app restart, and its badge shows the verified exit IP. A dead proxy shows an error instead of silently using your real IP.${snapshot?.platform === "win32" ? " Windows note: WebView2 cannot send a proxy username/password, so an authenticated proxy will fail in the account view even when Test connection (which does use the credentials) says reachable — use an IP-whitelisted or no-auth proxy on Windows." : ""}</div>
            </div>
            <div class="field">
              <label>Custom time zone (optional, e.g. America/Los_Angeles, Asia/Shanghai)</label>
              <input id="m-acc-tz" class="input" placeholder="Leave blank to follow the system time zone" value="${esc(modal.timezone)}" />
            </div>
            <div class="field">
              <label>Auto-approve tool permissions for this account only</label>
              <div>
                <strong>Automatically click one-time “Allow” on tool-approval cards</strong>
                <small>Off by default. The account is watched in the background even if you never open its chat. “Always allow” (permanent permission) is never clicked in either mode. Local to this device; not in backups or sync. Importing cookies or clearing the session turns it back off.</small>
              </div>
              <label class="toggle-row" style="cursor:pointer">
                <div>
                  <strong>Off</strong>
                  <small>Every approval waits for you. (Default.)</small>
                </div>
                <input type="radio" name="m-acc-auto-approve-mode" value="off" ${modal.autoApproveMode === "off" ? "checked" : ""} />
              </label>
              <label class="toggle-row" style="cursor:pointer">
                <div>
                  <strong>Filtered</strong>
                  <small>Ordinary tool approvals are clicked automatically, including publish/post/upload/schedule-content cards. Payment/purchase, sending email or messages to people, pure deletes, password/credential/security changes and anything ambiguous stay manual. Detection is text-based and cannot be perfect.</small>
                </div>
                <input type="radio" name="m-acc-auto-approve-mode" value="filtered" ${modal.autoApproveMode === "filtered" ? "checked" : ""} />
              </label>
              <label class="toggle-row" style="cursor:pointer">
                <div>
                  <strong>Full — allow everything</strong>
                  <small>Warning: EVERY standard one-time “Allow”/“Approve” card is clicked automatically, whatever the task — including payments, deleting data and password/credential use. Nothing waits for you except “Always allow”, which is still never clicked. Only choose this for an account where you fully accept that.</small>
                </div>
                <input type="radio" name="m-acc-auto-approve-mode" value="full" ${modal.autoApproveMode === "full" ? "checked" : ""} />
              </label>
            </div>
            <div class="field">
              <label>Import cookies (optional, supports JSON array / Netscape cookies.txt / HTTP Cookie header)</label>
              <textarea id="m-acc-cookie" class="textarea mono" rows="4" placeholder="Paste muse.ai (and optionally meta.com) cookies — other domains are filtered out automatically…">${esc(modal.cookieText)}</textarea>
              <div class="hint-text">Tip: if both .muse.ai and .meta.com cookies are present, the real email can be identified automatically.</div>
            </div>
          </div>
          <div class="modal-foot">
            <button class="btn" id="btn-cancel-modal">Cancel</button>
            <button class="btn primary" id="btn-submit-account">${modal.editingId ? "Save changes" : "Create & open"}</button>
          </div>
        </div>
      </div>
    `;
  }

  if (modal.kind === "quick_prompts") {
    const prompts = snapshot.quickPrompts || [];
    return `
      <div class="${modalBackdropCls}" id="modal-backdrop">
        <div class="modal-box">
          <div class="modal-head">
            <span>Manage quick Prompt shortcuts</span>
            <button class="icon-op" id="btn-close-modal">${ICO.close}</button>
          </div>
          <div class="modal-body">
            <div class="prompt-manage-list">
              ${
                prompts.length === 0
                  ? `<div class="hint-text">No quick prompts yet — add one below.</div>`
                  : prompts
                      .map(
                        (qp) => `
                          <div class="prompt-manage-item">
                            <div style="min-width:0;flex:1">
                              <strong style="font-size:12.5px">${esc(qp.label)}</strong>
                              <div class="hint-text" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis">${esc(qp.content)}</div>
                            </div>
                            <button class="icon-op" data-edit-prompt="${esc(qp.id)}" title="Edit">${ICO.edit}</button>
                            <button class="icon-op danger" data-delete-prompt="${esc(qp.id)}" title="Delete">${ICO.trash}</button>
                          </div>
                        `
                      )
                      .join("")
              }
            </div>
            <div class="divider-h"></div>
            <div class="field">
              <label>${modal.editingId ? "Edit prompt name" : "New prompt name"}</label>
              <input id="m-qp-label" class="input" placeholder="e.g. Translate to English / Generate a weekly report" value="${esc(modal.label)}" />
            </div>
            <div class="field">
              <label>Prompt content (click the pill to insert into the Muse input box, Shift+Click to send directly)</label>
              <textarea id="m-qp-content" class="textarea" rows="3" placeholder="Enter the full prompt…">${esc(modal.content)}</textarea>
            </div>
          </div>
          <div class="modal-foot">
            <button class="btn" id="btn-cancel-modal">Close</button>
            <button class="btn primary" id="btn-submit-prompt">${modal.editingId ? "Save changes" : "Add prompt"}</button>
          </div>
        </div>
      </div>
    `;
  }

  if (modal.kind === "group") {
    const allCandidates: Array<{ key: MemberKey; label: string; tag: string }> = [
      ...snapshot.accounts.map((a) => ({
        key: { kind: "muse" as const, id: a.id },
        label: a.alias,
        tag: "Muse",
      })),
      ...snapshot.externalAgents.map((e) => ({
        key: { kind: (e.kind === "openai_api" ? "api" : "cli") as MemberKind, id: e.id },
        label: e.name,
        tag: e.kind === "openai_api" ? "API" : "CLI",
      })),
    ];

    return `
      <div class="${modalBackdropCls}" id="modal-backdrop">
        <div class="modal-box">
          <div class="modal-head">
            <span>${modal.editingId ? "Edit group chat" : "New group chat"}</span>
            <button class="icon-op" id="btn-close-modal">${ICO.close}</button>
          </div>
          <div class="modal-body">
            <div class="field">
              <label>Group chat name</label>
              <input id="m-grp-name" class="input" placeholder="e.g. Architecture review group / Muse discussion group" value="${esc(modal.name)}" />
            </div>
            <div class="field">
              <label>Select group members (multiple Muse accounts and external API/CLI agents)</label>
              <div class="member-check-list">
                ${
                  allCandidates.length === 0
                    ? `<div class="hint-text">No accounts or external agents available yet — add some first.</div>`
                    : allCandidates
                        .map((c) => {
                          const mid = memberId(c.key);
                          const checked = modal!.kind === "group" && modal!.members.some((m) => memberId(m) === mid);
                          return `
                            <label class="member-check-item">
                              <input type="checkbox" data-grp-member="${esc(mid)}" ${checked ? "checked" : ""} />
                              <span>${esc(c.label)}</span>
                              <span class="badge muted">${c.tag}</span>
                            </label>
                          `;
                        })
                        .join("")
                }
              </div>
            </div>
          </div>
          <div class="modal-foot">
            <button class="btn" id="btn-cancel-modal">Cancel</button>
            <button class="btn primary" id="btn-submit-group">Save group chat</button>
          </div>
        </div>
      </div>
    `;
  }

  if (modal.kind === "external_agents") {
    const existingHtml =
      snapshot.externalAgents.length === 0
        ? `<div class="hint-text">No external API or CLI agents added yet.</div>`
        : snapshot.externalAgents
            .map(
              (e) => `
            <div class="field-row" style="padding:7px 10px;border:1px solid var(--border);border-radius:9px;background:var(--panel-subtle)">
              <span class="badge">${e.kind === "openai_api" ? "API" : "CLI"}</span>
              <strong style="flex:1">${esc(e.name)}</strong>
              <span class="hint-text">${esc(e.kind === "openai_api" ? e.model : `${e.command} ${e.args.join(" ")}`)}</span>
              <button class="icon-op danger" data-del-ext="${esc(e.id)}" title="Delete">${ICO.trash}</button>
            </div>
          `
            )
            .join("");

    return `
      <div class="${modalBackdropCls}" id="modal-backdrop">
        <div class="modal-box">
          <div class="modal-head">
            <span>External API / local CLI agent management</span>
            <button class="icon-op" id="btn-close-modal">${ICO.close}</button>
          </div>
          <div class="modal-body">
            <div style="display:flex;flex-direction:column;gap:6px">${existingHtml}</div>
            <div class="divider-h"></div>
            <div class="field-row" style="flex-wrap:wrap">
              <span style="font-size:12px;font-weight:600">Quick fill:</span>
              <button class="btn xs" data-ext-preset="openai">OpenAI</button>
              <button class="btn xs" data-ext-preset="deepseek">DeepSeek</button>
              <button class="btn xs" data-ext-preset="ollama">Ollama (local)</button>
              <button class="btn xs" data-ext-preset="claude">Claude CLI</button>
              <button class="btn xs" data-ext-preset="codex">Codex CLI</button>
            </div>
            <div class="field-row">
              <div class="field" style="flex:1">
                <label>Type</label>
                <select id="m-ext-kind" class="select">
                  <option value="openai_api" ${modal.agentKind === "openai_api" ? "selected" : ""}>OpenAI-compatible API</option>
                  <option value="local_cli" ${modal.agentKind === "local_cli" ? "selected" : ""}>Local CLI tool</option>
                </select>
              </div>
              <div class="field" style="flex:1">
                <label>Member name</label>
                <input id="m-ext-name" class="input" value="${esc(modal.name)}" placeholder="e.g. DeepSeek / Claude-Code" />
              </div>
            </div>
            ${
              modal.agentKind === "openai_api"
                ? `
              <div class="field">
                <label>API Base URL</label>
                <input id="m-ext-url" class="input" value="${esc(modal.baseUrl)}" placeholder="https://api.openai.com/v1" />
              </div>
              <div class="field-row">
                <div class="field" style="flex:1">
                  <label>Model</label>
                  <input id="m-ext-model" class="input" value="${esc(modal.model)}" placeholder="gpt-4o / deepseek-chat" />
                </div>
                <div class="field" style="flex:1">
                  <label>API Key</label>
                  <input id="m-ext-key" class="input" type="password" value="${esc(modal.apiKey)}" placeholder="sk-..." />
                </div>
              </div>
            `
                : `
              <div class="field-row">
                <div class="field" style="flex:1">
                  <label>CLI command</label>
                  <input id="m-ext-cmd" class="input" value="${esc(modal.command)}" placeholder="claude / codex" />
                </div>
                <div class="field" style="flex:1">
                  <label>Arguments (space-separated, supports {prompt})</label>
                  <input id="m-ext-args" class="input" value="${esc(modal.args)}" placeholder="-p or exec {prompt}" />
                </div>
              </div>
              <div class="field">
                <label>Working directory (optional)</label>
                <input id="m-ext-workdir" class="input" value="${esc(modal.workdir)}" placeholder="/path/to/project" />
              </div>
            `
            }
          </div>
          <div class="modal-foot">
            <button class="btn" id="btn-cancel-modal">Close</button>
            <button class="btn primary" id="btn-submit-ext">${ICO.plus} Add member</button>
          </div>
        </div>
      </div>
    `;
  }

  if (modal.kind === "group_knowledge") {
    const gkModal = modal;
    const g = snapshot.groupChats.find((x) => x.id === gkModal.groupId) || getActiveGroup();
    const tabContent =
      gkModal.tab === "context"
        ? `
          <div class="field">
            <label>Shared background context (synced automatically to all group members)</label>
            <textarea id="m-gk-ctx" class="textarea" rows="8" placeholder="Enter project background, goals, constraints, or conclusions from past discussions…">${esc(gkModal.sharedContext)}</textarea>
          </div>
        `
        : gkModal.tab === "skills"
          ? `
            <div class="field-row" style="flex-wrap:wrap">
              <span style="font-size:12px;font-weight:600">Import from the global Skill library in one click:</span>
              ${snapshot.skills
                .map((sk) => {
                  const added = gkModal.sharedSkills.some((s) => s.name === sk.name);
                  return `<button class="btn xs" data-gk-import-skill="${esc(sk.id)}" ${added ? "disabled" : ""}>${added ? "✓" : "+"} ${esc(sk.name)}</button>`;
                })
                .join("")}
            </div>
            <div style="display:flex;flex-direction:column;gap:8px">
              ${
                gkModal.sharedSkills.length === 0
                  ? `<div class="hint-text">This group chat has no skills attached yet — click the button above to import from the Skill library.</div>`
                  : gkModal.sharedSkills
                      .map(
                        (s, idx) => `
                      <div class="panel-card" style="padding:11px">
                        <div class="panel-card-head">
                          <label class="field-row">
                            <input type="checkbox" class="switch" data-gk-toggle-skill="${idx}" ${s.enabled ? "checked" : ""} />
                            <strong>${esc(s.name)}</strong>
                          </label>
                          <button class="icon-op danger" data-gk-del-skill="${idx}" title="Remove">${ICO.trash}</button>
                        </div>
                        <div class="hint-text">${esc(s.content.slice(0, 140))}</div>
                      </div>
                    `
                      )
                      .join("")
              }
            </div>
          `
          : `
            <div style="display:flex;flex-direction:column;gap:8px">
              ${(g?.members || [])
                .map((m) => {
                  const mid = memberId(m);
                  return `
                    <div class="field">
                      <label>${esc(resolveMemberName(m))}</label>
                      <input class="input" data-gk-role="${esc(mid)}" placeholder="e.g. Senior architect / Security auditor / Product manager" value="${esc(gkModal.memberRoles[mid] || "")}" />
                    </div>
                  `;
                })
                .join("")}
            </div>
          `;

    return `
      <div class="${modalBackdropCls}" id="modal-backdrop">
        <div class="modal-box">
          <div class="modal-head">
            <span>Group chat knowledge base, skills & roles</span>
            <button class="icon-op" id="btn-close-modal">${ICO.close}</button>
          </div>
          <div class="modal-body">
            <div class="tabs-row">
              <button class="btn sm ${gkModal.tab === "context" ? "primary" : ""}" data-gk-tab="context">Shared context</button>
              <button class="btn sm ${gkModal.tab === "skills" ? "primary" : ""}" data-gk-tab="skills">Group chat skills (${gkModal.sharedSkills.filter((s) => s.enabled).length})</button>
              <button class="btn sm ${gkModal.tab === "roles" ? "primary" : ""}" data-gk-tab="roles">Member roles</button>
            </div>
            ${tabContent}
          </div>
          <div class="modal-foot">
            <button class="btn" id="btn-cancel-modal">Cancel</button>
            <button class="btn primary" id="btn-submit-gk">Save settings</button>
          </div>
        </div>
      </div>
    `;
  }

  if (modal.kind === "skill_editor") {
    return `
      <div class="${modalBackdropCls}" id="modal-backdrop">
        <div class="modal-box">
          <div class="modal-head">
            <span>${modal.editingId ? "Edit Skill" : "New custom Skill"}</span>
            <button class="icon-op" id="btn-close-modal">${ICO.close}</button>
          </div>
          <div class="modal-body">
            <div class="field-row">
              <div class="field" style="flex:1">
                <label>Skill name</label>
                <input id="m-sk-name" class="input" placeholder="e.g. Code security review" value="${esc(modal.name)}" />
              </div>
              <div class="field" style="flex:1">
                <label>Slash trigger (/slug)</label>
                <input id="m-sk-slug" class="input" placeholder="e.g. sec-review" value="${esc(modal.slug)}" />
              </div>
            </div>
            <div class="field-row">
              <div class="field" style="flex:1">
                <label>Category</label>
                <input id="m-sk-cat" class="input" placeholder="Engineering / Research / Writing" value="${esc(modal.category)}" />
              </div>
              <div class="field" style="flex:1">
                <label>Scope</label>
                <select id="m-sk-scope" class="select">
                  <option value="global" ${modal.scope === "global" ? "selected" : ""}>Global (Muse chats + group chats)</option>
                  <option value="muse_chat" ${modal.scope === "muse_chat" ? "selected" : ""}>Muse chats only</option>
                  <option value="group_chat" ${modal.scope === "group_chat" ? "selected" : ""}>Group chats only</option>
                </select>
              </div>
            </div>
            <div class="field">
              <label>Short description</label>
              <input id="m-sk-desc" class="input" value="${esc(modal.description)}" placeholder="Describe what this skill does in one sentence" />
            </div>
            <div class="field">
              <label>Skill instruction body (supports the {{input}} placeholder)</label>
              <textarea id="m-sk-content" class="textarea" rows="6" placeholder="Enter detailed prompts or workflow instructions…">${esc(modal.content)}</textarea>
            </div>
          </div>
          <div class="modal-foot">
            <button class="btn" id="btn-cancel-modal">Cancel</button>
            <button class="btn primary" id="btn-submit-skill">Save Skill</button>
          </div>
        </div>
      </div>
    `;
  }

  if (modal.kind === "plugin_install") {
    return `
      <div class="${modalBackdropCls}" id="modal-backdrop">
        <div class="modal-box">
          <div class="modal-head">
            <span>Install a custom Muse plugin (JSON manifest)</span>
            <button class="icon-op" id="btn-close-modal">${ICO.close}</button>
          </div>
          <div class="modal-body">
            <div class="field-row">
              <span class="hint-text" style="flex:1">Supports declaring <code>customCss</code>, <code>slashCommands</code>, <code>webhooks</code>, and <code>bundledSkills</code>.</span>
              <button class="btn xs" id="btn-fill-sample-plugin">Insert sample plugin</button>
            </div>
            <textarea id="m-pl-json" class="textarea mono" rows="13" placeholder="Paste the plugin manifest JSON…">${esc(modal.rawJson)}</textarea>
          </div>
          <div class="modal-foot">
            <button class="btn" id="btn-cancel-modal">Cancel</button>
            <button class="btn primary" id="btn-submit-plugin">Validate & install</button>
          </div>
        </div>
      </div>
    `;
  }

  if (modal.kind === "plugin_config") {
    const pcModal = modal;
    const pl = snapshot.plugins.find((p) => p.id === pcModal.pluginId);
    return `
      <div class="${modalBackdropCls}" id="modal-backdrop">
        <div class="modal-box">
          <div class="modal-head">
            <span>Configure plugin:${esc(pl?.name || pcModal.pluginId)}</span>
            <button class="icon-op" id="btn-close-modal">${ICO.close}</button>
          </div>
          <div class="modal-body">
            ${
              pcModal.pluginId === "builtin-auto-approve"
                ? `
              <div class="field">
                <label>Click cooldown (ms)</label>
                <input id="m-pc-cooldown" class="input" type="number" value="${pcModal.cooldownMs}" />
              </div>
              <div class="field">
                <label>Extra high-risk keywords to block (comma-separated; never auto-click on a match)</label>
                <input id="m-pc-danger" class="input" value="${esc(pcModal.extraDanger)}" placeholder="e.g. drop table, production environment, format" />
              </div>
            `
                : pcModal.pluginId === "builtin-quota-keepalive"
                  ? `
              <div class="field">
                <label>Background check interval (minutes, 0 = manual only)</label>
                <input id="m-pc-interval" class="input" type="number" min="0" max="120" value="${pcModal.intervalMins}" />
              </div>
            `
                  : `
              <div class="field">
                <label>Custom CSS injected into Muse pages</label>
                <textarea id="m-pc-css" class="textarea mono" rows="8">${esc(pcModal.customCss)}</textarea>
              </div>
            `
            }
          </div>
          <div class="modal-foot">
            <button class="btn" id="btn-cancel-modal">Cancel</button>
            <button class="btn primary" id="btn-submit-plugin-cfg">Save settings</button>
          </div>
        </div>
      </div>
    `;
  }

  if (modal.kind === "tasks") {
    const rows = modal.items
      .map(
        (it) => `
          <div class="panel-card" style="padding:10px 12px">
            <div class="panel-card-head" style="margin-bottom:0">
              <div style="min-width:0">
                <div class="panel-card-title" style="font-size:13px">
                  <span class="badge">${esc(it.accountAlias)}</span>
                  <span>${esc(it.title)}</span>
                </div>
                <div class="panel-card-desc">${esc(it.schedule)} · ${esc(it.status)}</div>
              </div>
              <button class="btn xs" data-task-open-acc="${esc(it.accountId)}">${t("tasksOpenAccount", languagePref)}</button>
            </div>
          </div>
        `
      )
      .join("");
    return `
      <div class="${modalBackdropCls}" id="modal-backdrop">
        <div class="modal-box" style="max-width:560px">
          <div class="modal-head">
            <span>${ICO.calendar} ${t("tasksTitle", languagePref)}</span>
            <button class="icon-op" id="btn-close-modal">${ICO.close}</button>
          </div>
          <div class="modal-body" style="max-height:420px;overflow-y:auto">
            ${
              modal.loading
                ? `<div class="hint-text" style="padding:20px 0;text-align:center">${bi("正在扫描已预热账号的定时任务…", "Scanning warm accounts for scheduled tasks…")}</div>`
                : rows || `<div class="hint-text" style="padding:20px 0;text-align:center">${t("tasksEmpty", languagePref)}</div>`
            }
          </div>
          <div class="modal-foot">
            <button class="btn" id="btn-tasks-rescan" ${modal.loading ? "disabled" : ""}>${ICO.refresh} ${t("tasksRefresh", languagePref)}</button>
            <button class="btn primary" id="btn-cancel-modal">${bi("关闭", "Close")}</button>
          </div>
        </div>
      </div>
    `;
  }

  if (modal.kind === "command_palette") {
    const q = modal.query.trim().toLowerCase();
    const accHits = snapshot.accounts.filter(
      (a) => !q || a.alias.toLowerCase().includes(q) || (a.email || "").toLowerCase().includes(q)
    );
    const actions: Array<{ id: string; label: string; hint: string }> = [
      { id: "mini", label: t("cmdMiniToggle", languagePref), hint: `${modKeyLabel()}M` },
      { id: "tasks", label: t("cmdTasksOpen", languagePref), hint: "" },
      { id: "best", label: t("cmdBestQuota", languagePref), hint: "" },
      { id: "handoff", label: t("cmdHandoff", languagePref), hint: "" },
      { id: "relay", label: t("cmdRelay", languagePref), hint: "" },
      { id: "zoom_in", label: t("cmdZoomIn", languagePref), hint: `${modKeyLabel()}+` },
      { id: "zoom_out", label: t("cmdZoomOut", languagePref), hint: `${modKeyLabel()}-` },
      { id: "zoom_reset", label: t("cmdZoomReset", languagePref), hint: `${modKeyLabel()}0` },
      { id: "theme", label: t("cmdTheme", languagePref), hint: "" },
      { id: "lang", label: t("cmdLang", languagePref), hint: "" },
      ...(privacyPin ? [{ id: "lock", label: t("cmdLock", languagePref), hint: "" }] : []),
    ].filter((a) => !q || a.label.toLowerCase().includes(q) || a.id.includes(q));
    const promptHits = (snapshot.quickPrompts || []).filter(
      (p) => !q || p.label.toLowerCase().includes(q) || p.content.toLowerCase().includes(q)
    );
    const hasAny = accHits.length > 0 || actions.length > 0 || promptHits.length > 0;
    return `
      <div class="${modalBackdropCls}" id="modal-backdrop">
        <div class="modal-box" style="max-width:520px">
          <div class="modal-head">
            <span>${ICO.search} ${t("cmdTitle", languagePref)}</span>
            <button class="icon-op" id="btn-close-modal">${ICO.close}</button>
          </div>
          <div class="modal-body">
            <input id="cmd-palette-input" class="input" placeholder="${t("cmdPlaceholder", languagePref)}" value="${esc(modal.query)}" autofocus />
            <div class="cmd-list">
              ${
                !hasAny
                  ? `<div class="hint-text" style="padding:18px 8px;text-align:center">${t("cmdEmpty", languagePref)}</div>`
                  : `
                ${
                  accHits.length > 0
                    ? `<div class="cmd-section-label">${t("cmdSectionAccounts", languagePref)}</div>` +
                      accHits
                        .map(
                          (a, i) => `
                        <button class="cmd-item ${i === 0 ? "active" : ""}" data-cmd-acc="${esc(a.id)}">
                          <span>${esc(a.alias)}</span>
                          <span class="cmd-item-sub">${esc(a.email || a.quotaText || "")}</span>
                        </button>
                      `
                        )
                        .join("")
                    : ""
                }
                ${
                  actions.length > 0
                    ? `<div class="cmd-section-label">${t("cmdSectionActions", languagePref)}</div>` +
                      actions
                        .map(
                          (act) => `
                        <button class="cmd-item" data-cmd-action="${esc(act.id)}">
                          <span>${esc(act.label)}</span>
                          <span class="cmd-item-sub">${esc(act.hint)}</span>
                        </button>
                      `
                        )
                        .join("")
                    : ""
                }
                ${
                  promptHits.length > 0
                    ? `<div class="cmd-section-label">${t("cmdSectionPrompts", languagePref)}</div>` +
                      promptHits
                        .map(
                          (p) => `
                        <button class="cmd-item" data-cmd-prompt="${esc(p.id)}">
                          <span>${esc(p.label)}</span>
                          <span class="cmd-item-sub">${esc(p.content.slice(0, 36))}</span>
                        </button>
                      `
                        )
                        .join("")
                    : ""
                }
              `
              }
            </div>
          </div>
        </div>
      </div>
    `;
  }

  if (modal.kind === "pin_setup") {
    return `
      <div class="${modalBackdropCls}" id="modal-backdrop">
        <div class="modal-box" style="max-width:380px">
          <div class="modal-head">
            <span>${ICO.lock} ${t("settingsPinTitle", languagePref)}</span>
            <button class="icon-op" id="btn-close-modal">${ICO.close}</button>
          </div>
          <div class="modal-body">
            <div class="field">
              <label>${bi("输入 4–8 位数字 PIN 码", "Enter 4–8 digit PIN")}</label>
              <input id="m-pin-1" class="input" type="password" inputmode="numeric" maxlength="8" value="${esc(modal.pin1)}" placeholder="••••" />
            </div>
            <div class="field">
              <label>${bi("再次确认 PIN 码", "Confirm PIN")}</label>
              <input id="m-pin-2" class="input" type="password" inputmode="numeric" maxlength="8" value="${esc(modal.pin2)}" placeholder="••••" />
            </div>
            ${modal.error ? `<div class="notice-bar error" style="margin:0">${esc(modal.error)}</div>` : ""}
          </div>
          <div class="modal-foot">
            <button class="btn" id="btn-cancel-modal">${bi("取消", "Cancel")}</button>
            <button class="btn primary" id="btn-submit-pin">${bi("保存 PIN", "Save PIN")}</button>
          </div>
        </div>
      </div>
    `;
  }

  return "";
}

function renderLockScreen(): string {
  if (!appLocked || !privacyPin) return "";
  return `
    <div class="lock-overlay">
      <div class="lock-card">
        <div class="lock-icon">${ICO.lock}</div>
        <h2 style="font-size:17px;font-weight:750;margin:0">${t("lockHeading", languagePref)}</h2>
        <p class="hint-text" style="margin:0">${t("lockSub", languagePref)}</p>
        <input id="lock-pin-input" class="input" type="password" inputmode="numeric" maxlength="8" placeholder="${t("lockPlaceholder", languagePref)}" style="text-align:center;letter-spacing:0.25em;font-size:16px" autofocus />
        ${lockError ? `<div class="notice-bar error" style="width:100%;margin:0">${esc(lockError)}</div>` : ""}
        <button class="btn primary" id="btn-unlock-pin" style="width:100%;justify-content:center">${t("lockUnlock", languagePref)}</button>
      </div>
    </div>
  `;
}

function render(): void {
  applyTheme();
  applyDynamicAvatarAccent();
  const root = document.getElementById("app");
  if (!root || !snapshot) return;

  if (appLocked && privacyPin) {
    lastRenderedShellHtml = "";
    void api.setModalOpen(true);
    root.innerHTML = renderLockScreen();
    const inp = document.getElementById("lock-pin-input") as HTMLInputElement | null;
    const tryUnlock = () => {
      if ((inp?.value || "").trim() === privacyPin) {
        appLocked = false;
        lockError = "";
        void api.setModalOpen(Boolean(modal));
        render();
      } else {
        lockError = t("lockWrong", languagePref);
        render();
      }
    };
    document.getElementById("btn-unlock-pin")?.addEventListener("click", tryUnlock);
    inp?.addEventListener("keydown", (e) => {
      if (e.key === "Enter") tryUnlock();
    });
    inp?.focus();
    return;
  }

  const prevSidebarScroll = document.querySelector(".sidebar-body")?.scrollTop ?? 0;
  const prevStageScroll = document.querySelector(".stage-body")?.scrollTop ?? 0;
  const prevModalScroll = document.querySelector(".modal-body")?.scrollTop ?? 0;

  let stageHtml = "";
  if (miniMode) stageHtml = `<main class="stage"></main>`;
  else if (snapshot.activeSection === "dashboard") stageHtml = renderDashboardStage();
  else if (snapshot.activeSection === "accounts") stageHtml = renderAccountsStage();
  else if (snapshot.activeSection === "groups") stageHtml = renderGroupStage();
  else if (snapshot.activeSection === "skills_plugins") stageHtml = renderSkillsPluginsStage();
  else if (snapshot.activeSection === "discord") stageHtml = renderDiscordStage();
  else if (snapshot.activeSection === "telegram") stageHtml = renderTelegramStage();
  else if (snapshot.activeSection === "sync") stageHtml = renderSyncStage();
  else stageHtml = renderSettingsStage();

  const nextHtml = `
    <div class="app-frame">
      ${renderTopBar()}
      <div class="workspace">
        ${miniMode ? "" : renderSidebar()}
        ${stageHtml}
      </div>
    </div>
    ${renderModal()}
  `;
  const resolvedLang = resolveLang(languagePref);
  document.documentElement.lang = resolvedLang;
  if (nextHtml === lastRenderedShellHtml && resolvedLang === lastRenderedShellLang) {
    return;
  }
  lastRenderedShellHtml = nextHtml;
  lastRenderedShellLang = resolvedLang;
  root.innerHTML = nextHtml;
  modalNeedsAnim = false;
  if (resolvedLang === "en-US" || resolvedLang === "id-ID") {
    applyDomI18nPass(root, resolvedLang);
  }

  bindEvents();

  const nextSidebar = document.querySelector(".sidebar-body");
  if (nextSidebar && prevSidebarScroll > 0) nextSidebar.scrollTop = prevSidebarScroll;
  const nextStage = document.querySelector(".stage-body");
  if (nextStage && prevStageScroll > 0) nextStage.scrollTop = prevStageScroll;
  const nextModal = document.querySelector(".modal-body");
  if (nextModal && prevModalScroll > 0) nextModal.scrollTop = prevModalScroll;
  const feed = document.getElementById("chat-feed");
  if (feed) feed.scrollTop = feed.scrollHeight;
}

// ------------------------------------------------------------------ Event Binding

function openAddAccountModal(): Promise<void> {
  return openModal({
    kind: "account",
    editingId: null,
    alias: "",
    email: "",
    note: "",
    tags: "",
    proxyUrl: "",
    timezone: "",
    cookieText: "",
    proxyTestMsg: "",
    autoApproveMode: "off",
  });
}

function openCreateGroupModal(): Promise<void> {
  return openModal({
    kind: "group",
    editingId: null,
    name: "",
    members: snapshot?.accounts.map((a) => ({ kind: "muse", id: a.id })) || [],
  });
}

function openNewSkillModal(): Promise<void> {
  return openModal({
    kind: "skill_editor",
    editingId: null,
    name: "",
    slug: "",
    description: "",
    category: "Custom",
    scope: "global",
    content: "",
  });
}

function bindEvents(): void {
  document.querySelectorAll<HTMLElement>("[data-nav]").forEach((el) => {
    el.onclick = () => {
      const sec = el.dataset.nav as AppSection;
      void runAction(() => api.setSection(sec));
    };
  });

  document.querySelectorAll<HTMLElement>("[data-open-url]").forEach((el) => {
    el.onclick = (e) => {
      e.preventDefault();
      const url = el.dataset.openUrl;
      if (url) void runAction(() => api.openExternalUrl(url));
    };
  });

  document.getElementById("btn-back-workspace")?.addEventListener("click", () => {
    void runAction(() => api.setSection("accounts"));
  });

  document.querySelectorAll<HTMLElement>("[data-dash-open]").forEach((el) => {
    el.addEventListener("click", () => {
      void runAction(() => api.selectAccount(el.dataset.dashOpen!));
    });
  });

  document.querySelectorAll<HTMLElement>("[data-dash-usage]").forEach((el) => {
    el.addEventListener("click", () => {
      void runAction(async () => {
        const id = el.dataset.dashUsage!;
        await api.selectAccount(id);
        await api.refreshAccountQuota(id);
      });
    });
  });

  document.getElementById("btn-toggle-sidebar")?.addEventListener("click", () => {
    void toggleSidebar();
  });

  document.getElementById("btn-toggle-lang")?.addEventListener("click", () => {
    const next: LanguageMode = nextLanguageMode();
    languagePref = next;
    saveLanguagePref(next);
    render();
  });

  document.getElementById("btn-toggle-theme")?.addEventListener("click", () => {
    const isDark = document.documentElement.dataset.theme === "dark";
    void runAction(() => api.updateSettings({ theme: isDark ? "light" : "dark" }));
  });

  const openTasksModal = async () => {
    await openModal({ kind: "tasks", loading: true, items: [] });
    try {
      const items = await api.scanScheduledTasks();
      if (modal?.kind === "tasks") {
        modal = { kind: "tasks", loading: false, items };
        render();
      }
    } catch {
      if (modal?.kind === "tasks") {
        modal = { kind: "tasks", loading: false, items: [] };
        render();
      }
    }
  };
  const toggleMiniCompanion = async () => {
    const next = !miniMode;
    try {
      if (next && snapshot && snapshot.activeSection !== "accounts") {
        await api.setSection("accounts");
      }
      if (modal) await openModal(null);
      const res = await api.setMiniMode(next);
      miniMode = Boolean(res?.mini);
      render();
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), true);
    }
  };
  const lockAppNow = () => {
    if (!privacyPin) return;
    appLocked = true;
    lockError = "";
    void api.setModalOpen(true);
    render();
  };

  document.getElementById("btn-toggle-split-view")?.addEventListener("click", () => {
    if (isSplitViewActive()) void closeSplitView();
    else void openSplitView();
  });
  document.getElementById("btn-split-swap")?.addEventListener("click", () => {
    void swapSplitAccounts();
  });
  document.getElementById("btn-split-close")?.addEventListener("click", () => {
    void closeSplitView();
  });
  document.getElementById("btn-toggle-split-dual")?.addEventListener("click", () => {
    splitDualSend = !splitDualSend;
    render();
  });
  document.getElementById("split-secondary-select")?.addEventListener("change", (e) => {
    const nextId = (e.target as HTMLSelectElement).value;
    if (nextId) void openSplitView(nextId);
  });
  document.querySelectorAll<HTMLElement>("[data-split-open]").forEach((el) => {
    el.onclick = (e) => {
      e.stopPropagation();
      const targetId = el.dataset.splitOpen;
      if (!targetId) return;
      if (splitSecondaryAccountId === targetId && isSplitViewActive()) {
        void closeSplitView();
      } else {
        void openSplitView(targetId);
      }
    };
  });
  document.querySelectorAll<HTMLElement>("[data-split-drag]").forEach((handle) => {
    handle.ondblclick = () => {
      if (!splitSecondaryAccountId) return;
      splitRatio = 0.5;
      void api.setSplitView(splitSecondaryAccountId, 0.5).then(() => render());
    };
    handle.onpointerdown = (ev: PointerEvent) => {
      const shell = document.getElementById("split-stage-shell");
      if (!shell || !splitSecondaryAccountId) return;
      ev.preventDefault();
      handle.setPointerCapture?.(ev.pointerId);
      const dividerEl = document.getElementById("split-divider");
      const headerEl = shell.querySelector<HTMLElement>(".split-header-bar");
      dividerEl?.classList.add("dragging");
      const rect = shell.getBoundingClientRect();
      let rafId = 0;
      let latestRatio = splitRatio;

      const applyRatio = (clientX: number) => {
        if (rect.width <= 120) return;
        latestRatio = Math.max(0.28, Math.min(0.72, (clientX - rect.left) / rect.width));
        splitRatio = latestRatio;
        const pct = (latestRatio * 100).toFixed(2);
        if (dividerEl) dividerEl.style.left = `calc(${pct}% - 3px)`;
        if (headerEl) headerEl.style.gridTemplateColumns = `calc(${pct}% - 3px) 6px 1fr`;
        if (!rafId && splitSecondaryAccountId) {
          const secId = splitSecondaryAccountId;
          rafId = requestAnimationFrame(() => {
            rafId = 0;
            void api.setSplitView(secId, latestRatio);
          });
        }
      };

      const onMove = (me: PointerEvent) => applyRatio(me.clientX);
      const onUp = () => {
        dividerEl?.classList.remove("dragging");
        window.removeEventListener("pointermove", onMove);
        window.removeEventListener("pointerup", onUp);
        window.removeEventListener("pointercancel", onUp);
        if (rafId) {
          cancelAnimationFrame(rafId);
          rafId = 0;
        }
        if (splitSecondaryAccountId) {
          void api.setSplitView(splitSecondaryAccountId, latestRatio);
        }
      };
      window.addEventListener("pointermove", onMove);
      window.addEventListener("pointerup", onUp);
      window.addEventListener("pointercancel", onUp);
    };
  });

  document.getElementById("btn-open-tasks-modal")?.addEventListener("click", () => {
    void openTasksModal();
  });
  document.getElementById("btn-toggle-mini-mode")?.addEventListener("click", () => {
    void toggleMiniCompanion();
  });
  document.getElementById("btn-lock-now")?.addEventListener("click", lockAppNow);
  document.getElementById("btn-settings-lock-now")?.addEventListener("click", lockAppNow);

  document.querySelectorAll<HTMLElement>("[data-mini-select-acc]").forEach((el) => {
    el.onclick = () => {
      void runAction(() => api.selectAccount(el.dataset.miniSelectAcc!));
    };
  });

  document.getElementById("btn-tasks-rescan")?.addEventListener("click", () => {
    void openTasksModal();
  });
  document.querySelectorAll<HTMLElement>("[data-task-open-acc]").forEach((el) => {
    el.onclick = () => {
      const accId = el.dataset.taskOpenAcc!;
      void (async () => {
        await openModal(null);
        await runAction(() => api.selectAccount(accId));
      })();
    };
  });

  const cmdInp = document.getElementById("cmd-palette-input") as HTMLInputElement | null;
  if (cmdInp && modal?.kind === "command_palette") {
    cmdInp.focus();
    cmdInp.setSelectionRange(cmdInp.value.length, cmdInp.value.length);
    cmdInp.addEventListener("input", () => {
      if (modal?.kind === "command_palette") {
        modal.query = cmdInp.value;
        render();
      }
    });
    cmdInp.addEventListener("keydown", (e) => {
      if (e.key === "Enter") {
        e.preventDefault();
        document.querySelector<HTMLElement>(".cmd-list .cmd-item")?.click();
      }
    });
  }
  document.querySelectorAll<HTMLElement>("[data-cmd-acc]").forEach((el) => {
    el.onclick = () => {
      const id = el.dataset.cmdAcc!;
      void (async () => {
        await openModal(null);
        await runAction(() => api.selectAccount(id));
      })();
    };
  });
  document.querySelectorAll<HTMLElement>("[data-cmd-prompt]").forEach((el) => {
    el.onclick = () => {
      const qp = snapshot?.quickPrompts?.find((p) => p.id === el.dataset.cmdPrompt);
      if (!qp) return;
      void (async () => {
        await openModal(null);
        await api.setSection("accounts");
        await api.injectTextToActiveMuse(qp.content, false);
        showToast(bi(`已填入「${qp.label}」`, `Inserted '${qp.label}'`));
      })();
    };
  });
  document.querySelectorAll<HTMLElement>("[data-cmd-action]").forEach((el) => {
    el.onclick = () => {
      const act = el.dataset.cmdAction!;
      void (async () => {
        await openModal(null);
        if (act === "mini") await toggleMiniCompanion();
        else if (act === "tasks") await openTasksModal();
        else if (act === "best") await runAction(() => api.switchToBestQuotaAccount());
        else if (act === "handoff") await runAction(() => api.continueConversationOnBestAccount());
        else if (act === "relay") document.getElementById("btn-open-relay-modal")?.click();
        else if (act === "zoom_in") {
          const r = await api.setActiveMuseZoom(0.1);
          showToast(`${bi("页面缩放", "Zoom")}: ${r.zoomPercent}%`);
        } else if (act === "zoom_out") {
          const r = await api.setActiveMuseZoom(-0.1);
          showToast(`${bi("页面缩放", "Zoom")}: ${r.zoomPercent}%`);
        } else if (act === "zoom_reset") {
          const r = await api.setActiveMuseZoom(0);
          showToast(`${bi("页面缩放", "Zoom")}: ${r.zoomPercent}%`);
        } else if (act === "theme") {
          const isDark = document.documentElement.dataset.theme === "dark";
          await runAction(() => api.updateSettings({ theme: isDark ? "light" : "dark" }));
        } else if (act === "lang") {
          languagePref = nextLanguageMode();
          saveLanguagePref(languagePref);
          render();
        } else if (act === "lock") {
          lockAppNow();
        }
      })();
    };
  });

  document.getElementById("btn-open-pin-setup")?.addEventListener("click", () => {
    void openModal({ kind: "pin_setup", pin1: "", pin2: "", error: "" });
  });
  document.getElementById("btn-clear-pin")?.addEventListener("click", () => {
    privacyPin = "";
    try { localStorage.removeItem("muse_privacy_pin_v1"); } catch {}
    showToast(bi("已关闭应用隐私锁", "Privacy PIN lock disabled"));
    render();
  });
  document.getElementById("btn-submit-pin")?.addEventListener("click", () => {
    if (modal?.kind !== "pin_setup") return;
    const p1 = ((document.getElementById("m-pin-1") as HTMLInputElement | null)?.value || "").trim();
    const p2 = ((document.getElementById("m-pin-2") as HTMLInputElement | null)?.value || "").trim();
    if (!/^\d{4,8}$/.test(p1)) {
      modal.pin1 = p1; modal.pin2 = p2;
      modal.error = bi("请输入 4–8 位纯数字 PIN 码", "Enter a 4–8 digit numeric PIN");
      render();
      return;
    }
    if (p1 !== p2) {
      modal.pin1 = p1; modal.pin2 = p2;
      modal.error = bi("两次输入的 PIN 码不一致", "PIN codes do not match");
      render();
      return;
    }
    privacyPin = p1;
    try { localStorage.setItem("muse_privacy_pin_v1", p1); } catch {}
    void openModal(null);
    showToast(bi("隐私 PIN 码已保存", "Privacy PIN saved"));
  });

  document.getElementById("set-dynamic-accent")?.addEventListener("change", (e) => {
    dynamicAvatarAccent = (e.target as HTMLInputElement).checked;
    try { localStorage.setItem("muse_dynamic_accent_v1", dynamicAvatarAccent ? "1" : "0"); } catch {}
    applyDynamicAvatarAccent();
    render();
  });

  document.getElementById("btn-toggle-group-isolate")?.addEventListener("click", () => {
    groupIsolateMemory = !groupIsolateMemory;
    try { localStorage.setItem("muse_group_isolate_mem_v1", groupIsolateMemory ? "1" : "0"); } catch {}
    render();
  });

  document.getElementById("btn-top-primary-cta")?.addEventListener("click", () => {
    const sec = snapshot?.activeSection ?? "accounts";
    if (sec === "accounts") void openAddAccountModal();
    else if (sec === "groups") void openCreateGroupModal();
    else if (sec === "skills_plugins") {
      if (skillsTab === "skills") void openNewSkillModal();
      else if (skillsTab === "sync_hub") document.getElementById("btn-cap-send-audit")?.click();
      else void openModal({ kind: "plugin_install", rawJson: "" });
    }
  });

  document.getElementById("btn-open-relay-modal")?.addEventListener("click", () => {
    const cfg = snapshot?.settings.relay;
    void openModal({
      kind: "relay",
      tab: cfg?.relayUrl ? "remote" : "lan",
      selectedLanIdx: 0,
      portInput: String(cfg?.port || 17420),
      relayUrlInput: cfg?.relayUrl || "",
      testing: false,
      diagResult: null,
      troubleshootOpen: false,
      troubleshootInput: "",
      troubleshootOutcome: null,
    });
  });

  document.getElementById("btn-open-update-modal")?.addEventListener("click", () => {
    void openModal({ kind: "update" });
  });
  document.getElementById("btn-open-update-modal-settings")?.addEventListener("click", () => {
    void openModal({ kind: "update" });
  });
  document.getElementById("btn-empty-check-update")?.addEventListener("click", () => {
    void runAction(async () => {
      await api.checkForUpdates(false);
      await openModal({ kind: "update" });
    });
  });
  document.getElementById("btn-check-updates")?.addEventListener("click", () => {
    void runAction(() => api.checkForUpdates(false));
  });

  document.getElementById("account-search-input")?.addEventListener("input", (e) => {
    accountSearch = (e.target as HTMLInputElement).value;
    render();
    const inp = document.getElementById("account-search-input") as HTMLInputElement | null;
    if (inp) {
      inp.focus();
      inp.setSelectionRange(accountSearch.length, accountSearch.length);
    }
  });

  document.getElementById("btn-empty-add")?.addEventListener("click", () => void openAddAccountModal());
  document.getElementById("btn-empty-legacy")?.addEventListener("click", () => {
    void runAction(() => api.importLegacyChromeExport());
  });
  document.getElementById("btn-open-downloads-modal")?.addEventListener("click", () => {
    void openModal({ kind: "downloads" });
  });

  document.getElementById("btn-dismiss-notice")?.addEventListener("click", () => {
    if (localToast) {
      localToast = null;
    } else if (snapshot?.notice) {
      dismissedSnapshotNotice = snapshot.notice;
    }
    render();
  });

  document.getElementById("btn-refresh-all")?.addEventListener("click", () => {
    void runAction(() => api.refreshAccountQuota());
  });

  document.querySelectorAll<HTMLElement>("[data-stop-prop]").forEach((el) => {
    el.addEventListener("click", (e) => e.stopPropagation());
  });

  document.querySelectorAll<HTMLElement>("[data-select-account]").forEach((el) => {
    const accId = el.dataset.selectAccount!;
    el.onclick = () => {
      void runAction(() => api.selectAccount(accId));
    };
    el.addEventListener("contextmenu", (e) => {
      if (!snapshot || accId === snapshot.activeAccountId || snapshot.accounts.length < 2) return;
      e.preventDefault();
      void openSplitView(accId);
    });
    el.addEventListener("dragstart", (e) => {
      draggedAccountId = accId;
      el.classList.add("dragging");
      e.dataTransfer?.setData("text/plain", accId);
    });
    el.addEventListener("dragend", () => {
      draggedAccountId = null;
      el.classList.remove("dragging");
      document.querySelectorAll(".acc-card.drag-over").forEach((c) => c.classList.remove("drag-over"));
    });
    el.addEventListener("dragover", (e) => {
      if (!draggedAccountId || draggedAccountId === accId) return;
      e.preventDefault();
      el.classList.add("drag-over");
    });
    el.addEventListener("dragleave", () => {
      el.classList.remove("drag-over");
    });
    el.addEventListener("drop", (e) => {
      e.preventDefault();
      el.classList.remove("drag-over");
      if (!draggedAccountId || draggedAccountId === accId || !snapshot) return;
      const ids = snapshot.accounts.map((a) => a.id);
      const fromIdx = ids.indexOf(draggedAccountId);
      const toIdx = ids.indexOf(accId);
      if (fromIdx < 0 || toIdx < 0) return;
      ids.splice(fromIdx, 1);
      ids.splice(toIdx, 0, draggedAccountId);
      draggedAccountId = null;
      void runAction(() => api.reorderAccounts(ids));
    });
  });

  document.querySelectorAll<HTMLElement>("[data-filter-tag]").forEach((el) => {
    el.onclick = () => {
      selectedAccountTag = el.dataset.filterTag || "";
      render();
    };
  });

  document.querySelectorAll<HTMLElement>("[data-pin-account]").forEach((el) => {
    el.onclick = () => {
      void runAction(() => api.togglePinAccount(el.dataset.pinAccount!));
    };
  });

  document.querySelectorAll<HTMLElement>("[data-edit-account]").forEach((el) => {
    el.onclick = () => {
      const acc = snapshot?.accounts.find((a) => a.id === el.dataset.editAccount);
      if (!acc) return;
      void openModal({
        kind: "account",
        editingId: acc.id,
        alias: acc.alias,
        email: acc.email || "",
        note: acc.note,
        tags: (acc.tags || []).join(", "),
        proxyUrl: acc.proxyUrl || "",
        timezone: acc.timezone || "",
        cookieText: "",
        proxyTestMsg: "",
        autoApproveMode: autoApproveModeOf(acc),
      });
    };
  });

  document.querySelectorAll<HTMLElement>("[data-check-proxy]").forEach((el) => {
    el.onclick = () => {
      void checkProxyExitFor(el.dataset.checkProxy!);
    };
  });
  document.getElementById("btn-check-proxy")?.addEventListener("click", () => {
    const id = snapshot?.activeAccountId;
    if (id) void checkProxyExitFor(id);
  });

  document.querySelectorAll<HTMLElement>("[data-copy-cookie]").forEach((el) => {
    el.onclick = () => {
      void runAction(() => api.copyAccountCookies(el.dataset.copyCookie!, "netscape"));
    };
  });

  document.querySelectorAll<HTMLElement>("[data-meta-center]").forEach((el) => {
    el.onclick = () => {
      void runAction(() => api.openMetaAccountCenter(el.dataset.metaCenter!));
    };
  });

  document.querySelectorAll<HTMLElement>("[data-clear-account]").forEach((el) => {
    el.onclick = () => {
      if (!confirm("Clear all sign-in state in this account's isolated container and sign in again?")) return;
      void runAction(() => api.clearAccountSession(el.dataset.clearAccount!));
    };
  });

  document.querySelectorAll<HTMLElement>("[data-delete-account]").forEach((el) => {
    el.onclick = () => {
      if (!confirm("Delete this account and its isolated container data?")) return;
      void runAction(() => api.deleteAccount(el.dataset.deleteAccount!));
    };
  });

  document.getElementById("btn-reload-muse")?.addEventListener("click", () => {
    void runAction(() => api.reloadActiveMuse());
  });
  document.getElementById("btn-muse-back")?.addEventListener("click", () => {
    void runAction(() => api.navigateActiveMuse("back"));
  });
  document.getElementById("btn-muse-forward")?.addEventListener("click", () => {
    void runAction(() => api.navigateActiveMuse("forward"));
  });
  document.getElementById("btn-muse-home")?.addEventListener("click", () => {
    void runAction(() => api.navigateActiveMuse("home"));
  });
  document.getElementById("btn-muse-copy-url")?.addEventListener("click", () => {
    void runAction(() => api.copyActiveMuseUrl());
  });
  document.getElementById("btn-switch-best-quota")?.addEventListener("click", () => {
    void runAction(() => api.switchToBestQuotaAccount());
  });
  document.getElementById("btn-continue-best")?.addEventListener("click", () => {
    void runAction(() => api.continueConversationOnBestAccount());
  });
  document.querySelectorAll<HTMLElement>("[data-run-prompt]").forEach((el) => {
    el.onclick = (e) => {
      const qp = (snapshot?.quickPrompts || []).find((p) => p.id === el.dataset.runPrompt);
      if (!qp) return;
      const autoSend = (e as MouseEvent).shiftKey;
      if (isSplitViewActive() && splitDualSend && snapshot?.activeAccountId && splitSecondaryAccountId) {
        const leftId = snapshot.activeAccountId;
        const rightId = splitSecondaryAccountId;
        void runAction(async () => {
          const [r1, r2] = await Promise.all([
            api.injectTextToAccount(leftId, qp.content, autoSend),
            api.injectTextToAccount(rightId, qp.content, autoSend),
          ]);
          if (!r1.ok && !r2.ok) throw new Error(r1.error || r2.error || bi("注入失败", "Injection failed"));
        }, autoSend ? bi(`已向左右双号发送「${qp.label}」`, `Sent "${qp.label}" to both split panes`) : bi(`已将「${qp.label}」同步填入左右双号`, `Inserted "${qp.label}" into both split panes`));
        return;
      }
      void runAction(async () => {
        const res = await api.injectTextToActiveMuse(qp.content, autoSend);
        if (!res.ok) throw new Error(res.error || "Injection failed");
      }, autoSend ? `Sent “${qp.label}”` : `Inserted “${qp.label}” into the Muse input box`);
    };
  });
  document.getElementById("btn-manage-prompts")?.addEventListener("click", () => {
    void openModal({ kind: "quick_prompts", editingId: null, label: "", content: "" });
  });
  document.getElementById("btn-refresh-cur-quota")?.addEventListener("click", () => {
    if (snapshot?.activeAccountId) void runAction(() => api.refreshAccountQuota(snapshot!.activeAccountId!));
  });
  document.getElementById("btn-open-spaces")?.addEventListener("click", () => {
    if (snapshot?.activeAccountId) void runAction(() => api.openMuseSpaces(snapshot!.activeAccountId!));
  });
  document.getElementById("btn-export-md")?.addEventListener("click", () => {
    void runAction(() => api.exportActiveConversation());
  });
  document.getElementById("quick-inject-skill")?.addEventListener("change", (e) => {
    const sel = e.target as HTMLSelectElement;
    const sk = snapshot?.skills.find((s) => s.id === sel.value);
    sel.value = "";
    if (!sk) return;
    if (isSplitViewActive() && splitDualSend && snapshot?.activeAccountId && splitSecondaryAccountId) {
      const leftId = snapshot.activeAccountId;
      const rightId = splitSecondaryAccountId;
      void runAction(async () => {
        const [r1, r2] = await Promise.all([
          api.injectTextToAccount(leftId, sk.content, false),
          api.injectTextToAccount(rightId, sk.content, false),
        ]);
        if (!r1.ok && !r2.ok) throw new Error(r1.error || r2.error || bi("注入失败", "Injection failed"));
      }, bi(`已将技能「${sk.name}」同步填入左右双号`, `Inserted skill "${sk.name}" into both split panes`));
      return;
    }
    void runAction(async () => {
      const res = await api.injectTextToActiveMuse(sk.content, false);
      if (!res.ok) throw new Error(res.error || "Injection failed");
    }, `Inserted skill “${sk.name}” into the Muse input box`);
  });

  document.getElementById("btn-empty-group")?.addEventListener("click", () => void openCreateGroupModal());

  document.getElementById("btn-manage-ext")?.addEventListener("click", () => {
    void openModal({
      kind: "external_agents",
      editingId: null,
      agentKind: "openai_api",
      name: "",
      baseUrl: "https://api.openai.com/v1",
      apiKey: "",
      model: "gpt-4o",
      command: "claude",
      args: "-p",
      workdir: "",
    });
  });

  document.querySelectorAll<HTMLElement>("[data-select-group]").forEach((el) => {
    el.onclick = () => {
      selectedGroupTargets = [];
      selectedAutoChannels = [];
      void runAction(() => api.selectGroupChat(el.dataset.selectGroup!));
    };
  });

  document.querySelectorAll<HTMLElement>("[data-edit-group]").forEach((el) => {
    el.onclick = () => {
      const g = snapshot?.groupChats.find((x) => x.id === el.dataset.editGroup);
      if (!g) return;
      void openModal({
        kind: "group",
        editingId: g.id,
        name: g.name,
        members: [...g.members],
      });
    };
  });

  document.querySelectorAll<HTMLElement>("[data-delete-group]").forEach((el) => {
    el.onclick = () => {
      if (!confirm("Delete this group chat?")) return;
      void runAction(() => api.deleteGroupChat(el.dataset.deleteGroup!));
    };
  });

  document.getElementById("btn-group-knowledge")?.addEventListener("click", () => {
    const g = getActiveGroup();
    if (!g) return;
    const roles: Record<string, string> = {};
    for (const r of g.memberRoles) roles[memberId(r.member)] = r.role;
    void openModal({
      kind: "group_knowledge",
      groupId: g.id,
      tab: "context",
      sharedContext: g.sharedContext,
      sharedSkills: g.sharedSkills.map((s) => ({ ...s })),
      memberRoles: roles,
    });
  });

  document.getElementById("btn-group-pin-round")?.addEventListener("click", () => {
    const g = getActiveGroup();
    if (g) void runAction(() => api.pinLatestRoundConclusion(g.id));
  });

  document.getElementById("btn-group-new-topic")?.addEventListener("click", () => {
    const g = getActiveGroup();
    if (!g) return;
    const keep = confirm("Start a new topic: click “OK” to keep the shared context, or “Cancel” to clear it as well.");
    void runAction(() => api.startGroupNewTopic(g.id, keep));
  });

  document.querySelectorAll<HTMLElement>("[data-wf-mode]").forEach((el) => {
    el.onclick = () => {
      const g = getActiveGroup();
      if (!g) return;
      void runAction(() =>
        api.updateGroupWorkflow(g.id, el.dataset.wfMode as GroupWorkflowMode, g.maxRelayHops)
      );
    };
  });

  document.querySelectorAll<HTMLElement>("[data-wf-hops]").forEach((el) => {
    el.onclick = () => {
      const g = getActiveGroup();
      if (!g) return;
      void runAction(() =>
        api.updateGroupWorkflow(g.id, g.workflowMode, Number(el.dataset.wfHops))
      );
    };
  });

  document.getElementById("chip-target-all")?.addEventListener("click", () => {
    selectedGroupTargets = [];
    selectedAutoChannels = [];
    render();
  });

  document.querySelectorAll<HTMLElement>("[data-auto-channel]").forEach((el) => {
    el.onclick = () => {
      const ch = el.dataset.autoChannel as MemberKind;
      selectedAutoChannels = selectedAutoChannels.includes(ch)
        ? selectedAutoChannels.filter((x) => x !== ch)
        : [...selectedAutoChannels, ch];
      render();
    };
  });

  document.querySelectorAll<HTMLElement>("[data-toggle-target]").forEach((el) => {
    el.onclick = () => {
      const [kind, id] = el.dataset.toggleTarget!.split(":") as [MemberKind, string];
      const key: MemberKey = { kind, id };
      const exists = selectedGroupTargets.some((t) => memberId(t) === memberId(key));
      selectedGroupTargets = exists
        ? selectedGroupTargets.filter((t) => memberId(t) !== memberId(key))
        : [...selectedGroupTargets, key];
      render();
    };
  });

  document.getElementById("chip-split-mention")?.addEventListener("click", () => {
    groupSplitByMention = !groupSplitByMention;
    try { localStorage.setItem("muse_group_split_mention_v1", groupSplitByMention ? "1" : "0"); } catch {}
    render();
  });

  const groupInput = document.getElementById("group-input") as HTMLTextAreaElement | null;
  if (groupInput) {
    // @mention autocomplete: typing @ opens a member dropdown; filter as you
    // type, click or Enter/Tab selects, arrow keys navigate, Esc closes.
    const mentionMenu = document.getElementById("mention-menu") as HTMLDivElement | null;
    let mentionItems: string[] = [];
    let mentionIndex = 0;
    let mentionStart = -1;
    const closeMentionMenu = () => {
      mentionItems = [];
      mentionStart = -1;
      if (mentionMenu) { mentionMenu.hidden = true; mentionMenu.innerHTML = ""; }
    };
    const paintMentionMenu = () => {
      if (!mentionMenu) return;
      if (mentionItems.length === 0) { closeMentionMenu(); return; }
      mentionMenu.hidden = false;
      mentionMenu.innerHTML = mentionItems
        .map(
          (name, i) =>
            `<button type="button" class="mention-item ${i === mentionIndex ? "active" : ""}" data-mention-name="${esc(name)}">@${esc(name)}</button>`
        )
        .join("");
      mentionMenu.querySelectorAll<HTMLElement>("[data-mention-name]").forEach((el) => {
        el.addEventListener("mousedown", (ev) => {
          ev.preventDefault();
          pickMention(el.dataset.mentionName || "");
        });
      });
    };
    const updateMentionMenu = () => {
      const caret = groupInput.selectionStart ?? groupInput.value.length;
      const before = groupInput.value.slice(0, caret);
      const m = before.match(/(^|\s)@([^\s@]*)$/);
      if (!m) { closeMentionMenu(); return; }
      const query = m[2].toLowerCase();
      mentionStart = caret - m[2].length - 1;
      const g = getActiveGroup();
      const names = g ? g.members.map((mm) => resolveMemberName(mm)) : [];
      const all = [...names, "all", ...(names.length > 0 ? ["Muse"] : [])];
      mentionItems = all.filter((n) => n.toLowerCase().includes(query));
      mentionIndex = 0;
      paintMentionMenu();
    };
    const pickMention = (name: string) => {
      if (!name || mentionStart < 0) { closeMentionMenu(); return; }
      const caret = groupInput.selectionStart ?? groupInput.value.length;
      const insert = `@${name} `;
      groupInput.value = groupInput.value.slice(0, mentionStart) + insert + groupInput.value.slice(caret);
      const pos = mentionStart + insert.length;
      groupInput.setSelectionRange(pos, pos);
      groupDraftInput = groupInput.value;
      closeMentionMenu();
      groupInput.focus();
    };
    groupInput.addEventListener("input", () => {
      groupDraftInput = groupInput.value;
      updateMentionMenu();
    });
    groupInput.addEventListener("blur", () => {
      window.setTimeout(closeMentionMenu, 120);
    });
    groupInput.addEventListener("keydown", (e) => {
      if (mentionItems.length > 0 && mentionMenu && !mentionMenu.hidden) {
        if (e.key === "ArrowDown" || e.key === "ArrowUp") {
          e.preventDefault();
          mentionIndex = (mentionIndex + (e.key === "ArrowDown" ? 1 : -1) + mentionItems.length) % mentionItems.length;
          paintMentionMenu();
          return;
        }
        if ((e.key === "Enter" && !e.metaKey && !e.ctrlKey) || e.key === "Tab") {
          e.preventDefault();
          pickMention(mentionItems[mentionIndex]);
          return;
        }
        if (e.key === "Escape") {
          e.preventDefault();
          closeMentionMenu();
          return;
        }
      }
      if ((e.metaKey || e.ctrlKey) && e.key === "Enter") {
        e.preventDefault();
        document.getElementById("btn-group-send")?.click();
      }
    });
  }

  document.getElementById("btn-group-send")?.addEventListener("click", () => {
    const g = getActiveGroup();
    if (!g) return;
    const rawText = groupDraftInput.trim();
    if (!rawText) return;
    const text = groupIsolateMemory
      ? wrapGroupMemoryIsolationPrompt(rawText, resolveLang(languagePref))
      : rawText;
    groupDraftInput = "";
    void runAction(() =>
      api.sendGroupMessage({
        groupId: g.id,
        content: text,
        targetMembers: selectedGroupTargets.length > 0 ? selectedGroupTargets : undefined,
        autoChannels: selectedAutoChannels.length > 0 ? selectedAutoChannels : undefined,
        splitByMention: groupSplitByMention && g.workflowMode === "parallel",
      })
    );
  });

  document.querySelectorAll<HTMLElement>("[data-pin-msg]").forEach((el) => {
    el.onclick = () => {
      const g = getActiveGroup();
      const msg = g?.messages.find((m) => m.id === el.dataset.pinMsg);
      if (!g || !msg) return;
      void runAction(() =>
        api.appendGroupSharedContext(g.id, `[${msg.senderName}] ${msg.content.slice(0, 600)}`)
      );
    };
  });

  document.querySelectorAll<HTMLElement>("[data-retry-msg]").forEach((el) => {
    el.onclick = () => {
      const g = getActiveGroup();
      if (g) void runAction(() => api.retryGroupMessage(g.id, el.dataset.retryMsg!));
    };
  });

  document.querySelectorAll<HTMLElement>("[data-sp-tab]").forEach((el) => {
    el.onclick = () => {
      skillsTab = el.dataset.spTab as "skills" | "plugins" | "sync_hub";
      render();
    };
  });

  document.getElementById("cap-source-select")?.addEventListener("change", (e) => {
    capSourceAccountId = (e.target as HTMLSelectElement).value;
    render();
  });
  document.getElementById("cap-target-select")?.addEventListener("change", (e) => {
    capTargetAccountId = (e.target as HTMLSelectElement).value;
    render();
  });
  document.getElementById("btn-cap-toggle-paste")?.addEventListener("click", () => {
    capPasteOpen = !capPasteOpen;
    render();
  });
  document.getElementById("cap-paste-textarea")?.addEventListener("input", (e) => {
    capPasteText = (e.target as HTMLTextAreaElement).value;
  });
  document.getElementById("btn-cap-send-audit")?.addEventListener("click", () => {
    const srcId =
      (document.getElementById("cap-source-select") as HTMLSelectElement | null)?.value ||
      snapshot?.activeAccountId ||
      snapshot?.accounts[0]?.id;
    if (!srcId) return;
    capSourceAccountId = srcId;
    const prompt = buildAuditCapabilitiesPrompt(resolveLang(languagePref));
    void runAction(async () => {
      await api.selectAccount(srcId);
      const res = await api.injectTextToActiveMuse(prompt, true);
      if (!res.ok) throw new Error(res.error || bi("发送盘点指令失败，请先打开该账号", "Failed to send audit prompt"));
    }, bi("已发送能力盘点指令，等 Muse 回复后回到「跨号能力同步」点击「读取回复并入库」", "Audit prompt sent. Click 'Import Latest Reply' once Muse finishes."));
  });
  document.getElementById("btn-cap-read-reply")?.addEventListener("click", () => {
    const srcId =
      (document.getElementById("cap-source-select") as HTMLSelectElement | null)?.value ||
      snapshot?.activeAccountId ||
      snapshot?.accounts[0]?.id;
    if (!srcId) return;
    const srcAcc = snapshot?.accounts.find((a) => a.id === srcId);
    void runAction(async () => {
      if (snapshot?.activeAccountId !== srcId) {
        await api.selectAccount(srcId);
      }
      const res = await api.readActiveMuseLatestReply();
      if (!res.ok || !res.text) {
        throw new Error(bi("未读取到回复内容，可展开「手动粘贴 JSON」导入", "Could not read latest reply. You can paste JSON manually."));
      }
      const items = parseCapabilitiesReply(res.text, srcId, srcAcc?.alias || "Muse");
      if (items.length === 0) {
        throw new Error(bi("回复中未解析到有效 JSON 能力列表，请确认 Muse 已回复完毕", "No valid Skill/MCP JSON array found in latest reply."));
      }
      const n = mergeSharedCapabilities(items);
      showToast(bi(`已从「${srcAcc?.alias || "Muse"}」收录 ${n} 项能力`, `Imported ${n} capabilities from ${srcAcc?.alias || "Muse"}`));
      render();
    });
  });
  document.getElementById("btn-cap-import-pasted")?.addEventListener("click", () => {
    const srcId =
      (document.getElementById("cap-source-select") as HTMLSelectElement | null)?.value ||
      snapshot?.activeAccountId ||
      snapshot?.accounts[0]?.id ||
      "manual";
    const srcAcc = snapshot?.accounts.find((a) => a.id === srcId);
    const items = parseCapabilitiesReply(capPasteText, srcId, srcAcc?.alias || "Muse");
    if (items.length === 0) {
      showToast(bi("未解析到有效 JSON 数组，请检查格式", "No valid JSON array found"), true);
      return;
    }
    const n = mergeSharedCapabilities(items);
    capPasteText = "";
    capPasteOpen = false;
    showToast(bi(`已收录 ${n} 项共享能力`, `Imported ${n} shared capabilities`));
    render();
  });
  document.getElementById("btn-cap-batch-sync")?.addEventListener("click", () => {
    const targetId =
      (document.getElementById("cap-target-select") as HTMLSelectElement | null)?.value ||
      capTargetAccountId;
    if (!targetId) return;
    const unsynced = sharedCapabilities.filter((c) => !c.syncedAccountIds.includes(targetId));
    if (unsynced.length === 0) return;
    const prompt = buildBatchImportCapabilitiesPrompt(unsynced, resolveLang(languagePref));
    void runAction(async () => {
      await api.selectAccount(targetId);
      const res = await api.injectTextToActiveMuse(prompt, false);
      if (!res.ok) throw new Error(res.error || bi("填入同步指令失败", "Failed to fill sync prompt"));
      for (const item of unsynced) {
        if (!item.syncedAccountIds.includes(targetId)) item.syncedAccountIds.push(targetId);
      }
      saveSharedCapabilities();
    }, bi(`已将 ${unsynced.length} 项能力同步指令填入目标账号输入框，确认后发送即可`, `Filled ${unsynced.length} capabilities into target account composer`));
  });
  document.querySelectorAll<HTMLElement>("[data-sync-one-cap]").forEach((el) => {
    el.onclick = () => {
      const cap = sharedCapabilities.find((c) => c.id === el.dataset.syncOneCap);
      const targetId =
        (document.getElementById("cap-target-select") as HTMLSelectElement | null)?.value ||
        capTargetAccountId ||
        snapshot?.accounts.find((a) => a.id !== cap?.sourceAccountId)?.id;
      if (!cap || !targetId) return;
      const prompt = buildBatchImportCapabilitiesPrompt([cap], resolveLang(languagePref));
      void runAction(async () => {
        await api.selectAccount(targetId);
        const res = await api.injectTextToActiveMuse(prompt, false);
        if (!res.ok) throw new Error(res.error || bi("填入同步指令失败", "Failed to fill sync prompt"));
        if (!cap.syncedAccountIds.includes(targetId)) cap.syncedAccountIds.push(targetId);
        saveSharedCapabilities();
      }, bi(`已将「${cap.name}」同步指令填入目标账号输入框`, `Filled '${cap.name}' sync prompt into target account`));
    };
  });
  document.querySelectorAll<HTMLElement>("[data-delete-cap]").forEach((el) => {
    el.onclick = () => {
      sharedCapabilities = sharedCapabilities.filter((c) => c.id !== el.dataset.deleteCap);
      saveSharedCapabilities();
      render();
    };
  });

  document.getElementById("skill-search-input")?.addEventListener("input", (e) => {
    skillSearch = (e.target as HTMLInputElement).value;
    render();
    const inp = document.getElementById("skill-search-input") as HTMLInputElement | null;
    if (inp) {
      inp.focus();
      inp.setSelectionRange(skillSearch.length, skillSearch.length);
    }
  });

  document.getElementById("btn-new-skill")?.addEventListener("click", () => void openNewSkillModal());
  document.getElementById("btn-import-skill-md")?.addEventListener("click", () => {
    void runAction(() => api.importSkillMarkdownFiles());
  });
  document.getElementById("btn-scan-skill-dir")?.addEventListener("click", () => {
    void runAction(() => api.scanLocalSkillsFolder());
  });

  const openInstallPlugin = () => openModal({ kind: "plugin_install", rawJson: "" });
  document.getElementById("btn-install-plugin")?.addEventListener("click", openInstallPlugin);
  document.getElementById("btn-top-install-plugin")?.addEventListener("click", openInstallPlugin);
  document.getElementById("btn-import-plugin-file")?.addEventListener("click", () => {
    void runAction(() => api.importPluginJsonFile());
  });

  document.querySelectorAll<HTMLElement>("[data-add-preset-skill]").forEach((el) => {
    el.onclick = () => {
      const preset = BUILTIN_SKILL_PRESETS[Number(el.dataset.addPresetSkill)];
      if (!preset) return;
      void runAction(() => api.upsertSkill(preset), `Added preset skill “${preset.name}”`);
    };
  });

  document.querySelectorAll<HTMLInputElement>("[data-toggle-skill]").forEach((el) => {
    el.onchange = () => {
      void runAction(() => api.toggleSkill(el.dataset.toggleSkill!, el.checked));
    };
  });

  document.querySelectorAll<HTMLElement>("[data-inject-skill]").forEach((el) => {
    el.onclick = () => {
      const sk = snapshot?.skills.find((s) => s.id === el.dataset.injectSkill);
      if (!sk) return;
      void runAction(async () => {
        await api.setSection("accounts");
        const res = await api.injectTextToActiveMuse(sk.content, false);
        if (!res.ok) throw new Error(res.error || "Select and open a Muse account first");
      }, `Inserted “${sk.name}” into the Muse input box`);
    };
  });

  document.querySelectorAll<HTMLElement>("[data-attach-skill-group]").forEach((el) => {
    el.onclick = () => {
      const sel = document.getElementById("attach-target-group") as HTMLSelectElement | null;
      const gid = sel?.value || snapshot?.groupChats[0]?.id;
      if (!gid) return;
      void runAction(() => api.attachSkillToGroup(el.dataset.attachSkillGroup!, gid));
    };
  });

  document.querySelectorAll<HTMLElement>("[data-export-skill]").forEach((el) => {
    el.onclick = () => {
      void runAction(() => api.exportSkillMarkdown(el.dataset.exportSkill!));
    };
  });

  document.querySelectorAll<HTMLElement>("[data-edit-skill]").forEach((el) => {
    el.onclick = () => {
      const sk = snapshot?.skills.find((s) => s.id === el.dataset.editSkill);
      if (!sk) return;
      void openModal({
        kind: "skill_editor",
        editingId: sk.id,
        name: sk.name,
        slug: sk.slug,
        description: sk.description,
        category: sk.category,
        scope: sk.scope,
        content: sk.content,
      });
    };
  });

  document.querySelectorAll<HTMLElement>("[data-delete-skill]").forEach((el) => {
    el.onclick = () => {
      if (!confirm("Delete this Skill?")) return;
      void runAction(() => api.deleteSkill(el.dataset.deleteSkill!));
    };
  });

  document.querySelectorAll<HTMLInputElement>("[data-toggle-plugin]").forEach((el) => {
    el.onchange = () => {
      void runAction(() => api.togglePlugin(el.dataset.togglePlugin!, el.checked));
    };
  });

  document.querySelectorAll<HTMLElement>("[data-config-plugin]").forEach((el) => {
    el.onclick = () => {
      const pl = snapshot?.plugins.find((p) => p.id === el.dataset.configPlugin);
      if (!pl) return;
      if (pl.id === "builtin-discord-bridge") {
        void runAction(() => api.setSection("discord"));
        return;
      }
      if (pl.id === "builtin-telegram-bridge") {
        void runAction(() => api.setSection("telegram"));
        return;
      }
      void openModal({
        kind: "plugin_config",
        pluginId: pl.id,
        customCss: pl.customCss || "",
        extraDanger: String(pl.config?.extraDangerKeywords ?? ""),
        cooldownMs: Number(pl.config?.cooldownMs ?? 4000),
        intervalMins: Number(pl.config?.intervalMins ?? snapshot?.settings.silentSyncIntervalMins ?? 15),
      });
    };
  });

  document.querySelectorAll<HTMLElement>("[data-export-plugin]").forEach((el) => {
    el.onclick = () => {
      void runAction(() => api.exportPluginJson(el.dataset.exportPlugin!));
    };
  });

  document.querySelectorAll<HTMLElement>("[data-delete-plugin]").forEach((el) => {
    el.onclick = () => {
      if (!confirm("Uninstall this custom plugin and its bundled skills?")) return;
      void runAction(() => api.deletePlugin(el.dataset.deletePlugin!));
    };
  });

  document.querySelectorAll<HTMLElement>("[data-run-wh]").forEach((el) => {
    el.onclick = () => {
      const [pid, wid] = el.dataset.runWh!.split(":");
      const inp = document.querySelector<HTMLInputElement>(`[data-wh-input="${pid}:${wid}"]`);
      void runAction(() => api.runPluginWebhook(pid, wid, inp?.value || ""));
    };
  });

  document.getElementById("btn-discord-save")?.addEventListener("click", () => {
    void runAction(async () => {
      await saveDiscordForm();
    }, "Discord Bridge settings saved");
  });
  document.getElementById("btn-discord-connect")?.addEventListener("click", () => {
    void runAction(async () => {
      await saveDiscordForm();
      await api.discordConnect();
    }, "Connecting to Discord…");
  });
  document.getElementById("btn-discord-disconnect")?.addEventListener("click", () => {
    void runAction(() => api.discordDisconnect(), "Discord disconnected");
  });
  document.getElementById("btn-discord-sync-roles")?.addEventListener("click", () => {
    void runAction(async () => {
      await saveDiscordForm();
      await api.discordSyncRoles();
    });
  });
  document
    .querySelectorAll<HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement>(
      "#discord-bot-token,#discord-channel-id,#discord-group-id,#discord-streaming,#discord-notify,#discord-notify-threshold,#discord-mappings,#discord-reactions,#discord-sensitive-approval,#discord-approver-id,[data-discord-member-token]"
    )
    .forEach((el) => {
      el.addEventListener("input", () => readDiscordFormFromDom());
      el.addEventListener("change", () => readDiscordFormFromDom());
    });

  document.getElementById("btn-telegram-save")?.addEventListener("click", () => {
    void runAction(async () => {
      await saveTelegramForm();
    }, "Telegram Bridge settings saved");
  });
  document.getElementById("btn-telegram-connect")?.addEventListener("click", () => {
    void runAction(async () => {
      await saveTelegramForm();
      await api.telegramConnect();
    }, "Connecting to Telegram…");
  });
  document.getElementById("btn-telegram-disconnect")?.addEventListener("click", () => {
    void runAction(() => api.telegramDisconnect(), "Telegram disconnected");
  });
  document
    .querySelectorAll<HTMLInputElement | HTMLSelectElement>(
      "#telegram-bot-token,#telegram-chat-id,#telegram-group-id,#telegram-streaming,#telegram-notify,#telegram-notify-threshold,[data-telegram-member-token]"
    )
    .forEach((el) => {
      el.addEventListener("input", () => readTelegramFormFromDom());
      el.addEventListener("change", () => readTelegramFormFromDom());
    });

  const syncPassInp = document.getElementById("sync-passphrase") as HTMLInputElement | null;
  if (syncPassInp) {
    syncPassInp.addEventListener("input", () => {
      syncPassphrase = syncPassInp.value;
    });
  }
  const readWebDavForm = () => ({
    url: (document.getElementById("wd-url") as HTMLInputElement)?.value || "",
    username: (document.getElementById("wd-user") as HTMLInputElement)?.value || "",
    password: (document.getElementById("wd-pass") as HTMLInputElement)?.value || "",
    filename: (document.getElementById("wd-file") as HTMLInputElement)?.value || "muse-switcher-sync.musebackup",
  });

  document.getElementById("btn-export-backup")?.addEventListener("click", () => {
    void runAction(() => api.exportEncryptedBackup(syncPassphrase));
  });
  document.getElementById("btn-import-backup")?.addEventListener("click", () => {
    void runAction(() => api.importEncryptedBackup(syncPassphrase));
  });
  document.getElementById("btn-export-all-cookies")?.addEventListener("click", () => {
    void runAction(() => api.exportAllCookies());
  });
  document.getElementById("btn-import-plain-backup")?.addEventListener("click", () => {
    void runAction(() => api.importPlainBackup());
  });
  document.getElementById("btn-wd-test")?.addEventListener("click", () => {
    void runAction(async () => {
      const res = await api.testWebDav(readWebDavForm());
      showToast(res.message, !res.ok);
    });
  });
  document.getElementById("btn-wd-push")?.addEventListener("click", () => {
    void runAction(() => api.pushWebDav(readWebDavForm(), syncPassphrase));
  });
  document.getElementById("btn-wd-pull")?.addEventListener("click", () => {
    void runAction(() => api.pullWebDav(readWebDavForm(), syncPassphrase));
  });
  document.getElementById("btn-import-legacy-chrome")?.addEventListener("click", () => {
    void runAction(() => api.importLegacyChromeExport());
  });

  document.getElementById("set-auto-updates")?.addEventListener("change", (e) => {
    void runAction(() => api.updateSettings({ autoCheckUpdates: (e.target as HTMLInputElement).checked }));
  });
  // Auto-approve has no global switch (per-account opt-in only).
  document.getElementById("set-same-proxy-limit")?.addEventListener("change", (e) => {
    const val = Number((e.target as HTMLSelectElement).value);
    void runAction(() =>
      api.updateSettings({
        sameProxyWarmLimit: val,
        isolateSameProxyKeepAlive: val <= 1,
      })
    );
  });
  document.getElementById("set-pause-bg-conns")?.addEventListener("change", (e) => {
    void runAction(() =>
      api.updateSettings({ pauseBackgroundConnections: (e.target as HTMLInputElement).checked })
    );
  });
  document.getElementById("btn-free-bg-memory")?.addEventListener("click", () => {
    void runAction(async () => {
      const res = await api.freeBackgroundMemory();
      showToast(
        res.freed > 0
          ? bi(`已释放 ${res.freed} 个后台容器内存`, `Freed ${res.freed} background WebView(s)`)
          : bi("暂无可释放的后台容器", "No idle background WebViews to free")
      );
    });
  });
  document.getElementById("set-desktop-notify")?.addEventListener("change", (e) => {
    void runAction(() =>
      api.updateSettings({ desktopNotifications: (e.target as HTMLInputElement).checked })
    );
  });
  document.getElementById("set-tray")?.addEventListener("change", (e) => {
    void runAction(() => api.updateSettings({ minimizeToTray: (e.target as HTMLInputElement).checked }));
  });
  document.getElementById("set-sync-interval")?.addEventListener("change", (e) => {
    void runAction(() =>
      api.updateSettings({ silentSyncIntervalMins: Number((e.target as HTMLSelectElement).value) })
    );
  });
  document.getElementById("set-language")?.addEventListener("change", (e) => {
    const next = (e.target as HTMLSelectElement).value as LanguageMode;
    languagePref = next;
    saveLanguagePref(next);
    render();
  });
  document.getElementById("set-theme")?.addEventListener("change", (e) => {
    void runAction(() =>
      api.updateSettings({ theme: (e.target as HTMLSelectElement).value as "system" | "light" | "dark" })
    );
  });
  document.getElementById("btn-save-adapters")?.addEventListener("click", () => {
    const raw = (document.getElementById("site-adapters-json") as HTMLTextAreaElement)?.value || "";
    void runAction(() => api.saveSiteAdapterOverrides(raw));
  });
  document.getElementById("btn-reset-adapters")?.addEventListener("click", () => {
    void runAction(() => api.resetSiteAdapterOverrides());
  });

  const closeCurrentModal = () => {
    if (modal?.kind === "update" && snapshot?.updateState?.hasUpdate && snapshot.updateState.latestVersion) {
      rememberDismissedUpdateVersion(snapshot.updateState.latestVersion);
    }
    void openModal(null);
  };
  document.getElementById("btn-close-modal")?.addEventListener("click", closeCurrentModal);
  document.getElementById("btn-cancel-modal")?.addEventListener("click", closeCurrentModal);
  document.getElementById("modal-backdrop")?.addEventListener("click", (e) => {
    if (e.target === e.currentTarget) closeCurrentModal();
  });

  if (modal?.kind === "relay") {
    const rm = modal;
    const cfg = snapshot?.settings.relay;
    document.getElementById("btn-relay-toggle")?.addEventListener("click", () => {
      const nextEnabled = !(cfg?.enabled);
      void runAction(() => api.updateRelayConfig({ enabled: nextEnabled }));
    });
    document.getElementById("btn-relay-tab-lan")?.addEventListener("click", () => {
      rm.tab = "lan";
      render();
    });
    document.getElementById("btn-relay-tab-remote")?.addEventListener("click", () => {
      rm.tab = "remote";
      render();
    });
    document.getElementById("m-relay-lan-select")?.addEventListener("change", (e) => {
      rm.selectedLanIdx = Number((e.target as HTMLSelectElement).value) || 0;
      render();
    });
    document.getElementById("m-relay-port")?.addEventListener("input", (e) => {
      rm.portInput = (e.target as HTMLInputElement).value;
    });
    document.getElementById("btn-save-relay-port")?.addEventListener("click", () => {
      const p = Number(rm.portInput);
      if (!Number.isFinite(p) || p < 1024 || p > 65535) {
        showToast("Port must be between 1024 and 65535", true);
        return;
      }
      void runAction(() => api.updateRelayConfig({ port: Math.round(p) }));
    });
    const runRelayTest = async (targetUrl: string): Promise<void> => {
      const clean = targetUrl.trim();
      if (!clean) {
        rm.diagResult = {
          ok: false,
          normalizedUrl: "",
          summary: "Enter the relay address first",
          hint: "Enter the Cloudflare Worker address, then test — or paste the deploy log into the troubleshooting assistant below.",
          steps: [],
        };
        render();
        return;
      }
      rm.testing = true;
      render();
      try {
        const res = await api.testRelayEndpoint(clean);
        rm.diagResult = res;
        if (res.normalizedUrl) {
          rm.relayUrlInput = res.normalizedUrl;
        }
        showToast(res.ok ? res.summary : `Check failed: ${res.summary}`, !res.ok);
      } catch (err) {
        rm.diagResult = {
          ok: false,
          normalizedUrl: clean,
          summary: "Check failed to run",
          hint: String((err as Error)?.message || err),
          steps: [],
        };
      } finally {
        rm.testing = false;
        render();
      }
    };
    document.getElementById("m-relay-url")?.addEventListener("input", (e) => {
      rm.relayUrlInput = (e.target as HTMLInputElement).value;
    });
    document.getElementById("btn-test-relay-url")?.addEventListener("click", () => {
      void runRelayTest(rm.relayUrlInput);
    });
    document.getElementById("btn-save-relay-url")?.addEventListener("click", () => {
      const url = rm.relayUrlInput.trim();
      void (async () => {
        await runAction(() => api.updateRelayConfig({ relayUrl: url, enabled: true }));
        if (url) {
          await runRelayTest(url);
        } else {
          rm.diagResult = null;
          render();
        }
      })();
    });
    document.getElementById("btn-toggle-troubleshoot")?.addEventListener("click", () => {
      rm.troubleshootOpen = !rm.troubleshootOpen;
      render();
    });
    document.getElementById("m-relay-troubleshoot")?.addEventListener("input", (e) => {
      rm.troubleshootInput = (e.target as HTMLTextAreaElement).value;
    });
    document.getElementById("btn-run-troubleshoot")?.addEventListener("click", () => {
      const outcome = diagnoseRelayLogText(rm.troubleshootInput || "");
      rm.troubleshootOutcome = outcome;
      if (outcome.extractedUrl) {
        rm.relayUrlInput = outcome.extractedUrl;
        render();
        void runRelayTest(outcome.extractedUrl);
      } else {
        render();
      }
    });
    document.getElementById("btn-copy-fix-cmd")?.addEventListener("click", (e) => {
      const cmd = (e.currentTarget as HTMLElement).dataset.cmd || "";
      if (cmd) {
        void navigator.clipboard?.writeText(cmd).catch(() => {});
        showToast("Fix command copied to clipboard");
      }
    });
    document.getElementById("btn-copy-lan-pair")?.addEventListener("click", () => {
      const lanUrls = snapshot?.relayState?.lanUrls || [];
      const base = lanUrls[Math.min(rm.selectedLanIdx, Math.max(0, lanUrls.length - 1))] || "";
      const link = base && cfg?.token ? `${base}/#pair=${cfg.token}` : snapshot?.relayState?.pairUrl || "";
      if (link) {
        void navigator.clipboard?.writeText(link).catch(() => {});
        showToast("LAN pairing link copied");
      }
    });
    document.getElementById("btn-open-lan-preview")?.addEventListener("click", () => {
      const lanUrls = snapshot?.relayState?.lanUrls || [];
      const base = lanUrls[Math.min(rm.selectedLanIdx, Math.max(0, lanUrls.length - 1))] || "";
      const link = base && cfg?.token ? `${base}/#pair=${cfg.token}` : snapshot?.relayState?.pairUrl || "";
      if (link) void runAction(() => api.openExternalUrl(link));
    });
    document.getElementById("btn-copy-remote-pair")?.addEventListener("click", () => {
      const link = snapshot?.relayState?.remotePairUrl || "";
      if (link) {
        void navigator.clipboard?.writeText(link).catch(() => {});
        showToast("Public encrypted pairing link copied");
      }
    });
    document.getElementById("btn-reset-relay-secrets")?.addEventListener("click", () => {
      if (!confirm("Reset the pairing key? The old QR code and paired phones will be disconnected immediately and will need to scan again.")) return;
      void runAction(() => api.resetRelaySecrets());
    });
  }

  if (modal?.kind === "downloads") {
    document.querySelectorAll<HTMLElement>("[data-cancel-download]").forEach((el) => {
      el.onclick = () => void runAction(() => api.cancelDownload(el.dataset.cancelDownload!));
    });
    document.querySelectorAll<HTMLElement>("[data-reveal-download]").forEach((el) => {
      el.onclick = () => void runAction(() => api.revealDownload(el.dataset.revealDownload!));
    });
    document.getElementById("btn-open-downloads-dir")?.addEventListener("click", () => {
      void runAction(() => api.revealDownload(""));
    });
    document.getElementById("btn-clear-downloads")?.addEventListener("click", () => {
      void runAction(async () => {
        await api.clearFinishedDownloads();
        if ((snapshot?.downloads || []).length === 0) await openModal(null);
      });
    });
  }

  if (modal?.kind === "update") {
    document.getElementById("btn-dismiss-update-later")?.addEventListener("click", closeCurrentModal);
    document.getElementById("btn-modal-recheck")?.addEventListener("click", () => {
      void runAction(() => api.checkForUpdates(false));
    });
    document.getElementById("btn-install-update-now")?.addEventListener("click", () => {
      void runAction(() => api.installUpdate());
    });
    document.getElementById("btn-open-release-url")?.addEventListener("click", () => {
      const url = snapshot?.updateState?.releaseUrl;
      if (url) void runAction(() => api.openExternalUrl(url));
    });
  }

  if (modal?.kind === "account") {
    const m = modal;
    document.getElementById("btn-test-proxy")?.addEventListener("click", () => {
      const proxy = (document.getElementById("m-acc-proxy") as HTMLInputElement)?.value || "";
      m.alias = (document.getElementById("m-acc-alias") as HTMLInputElement)?.value || "";
      m.email = (document.getElementById("m-acc-email") as HTMLInputElement)?.value || m.email || "";
      m.note = (document.getElementById("m-acc-note") as HTMLInputElement)?.value || "";
      m.tags = (document.getElementById("m-acc-tags") as HTMLInputElement)?.value || "";
      m.proxyUrl = proxy;
      m.timezone = (document.getElementById("m-acc-tz") as HTMLInputElement)?.value || "";
      m.cookieText = (document.getElementById("m-acc-cookie") as HTMLTextAreaElement)?.value || "";
      m.autoApproveMode = (document.querySelector('input[name="m-acc-auto-approve-mode"]:checked') as HTMLInputElement | null)?.value as AutoApproveMode || "off";
      m.proxyTestMsg = "Testing speed…";
      render();
      void runAction(async () => {
        const res = await api.testProxy(proxy);
        m.proxyTestMsg = res.message;
        render();
      });
    });

    document.getElementById("btn-submit-account")?.addEventListener("click", () => {
      const alias = (document.getElementById("m-acc-alias") as HTMLInputElement)?.value || "";
      const emailEl = document.getElementById("m-acc-email") as HTMLInputElement | null;
      const email = emailEl ? emailEl.value.trim() : undefined;
      const note = (document.getElementById("m-acc-note") as HTMLInputElement)?.value || "";
      const tagsRaw = (document.getElementById("m-acc-tags") as HTMLInputElement)?.value || "";
      const tags = tagsRaw
        .split(/[,，、;；]+/)
        .map((t) => t.trim())
        .filter(Boolean);
      const proxyUrl = (document.getElementById("m-acc-proxy") as HTMLInputElement)?.value || "";
      const timezone = (document.getElementById("m-acc-tz") as HTMLInputElement)?.value || "";
      const cookieText = (document.getElementById("m-acc-cookie") as HTMLTextAreaElement)?.value || "";
      const autoApproveMode = ((document.querySelector('input[name="m-acc-auto-approve-mode"]:checked') as HTMLInputElement | null)?.value || "off") as AutoApproveMode;
      const autoApprove = autoApproveMode !== "off";
      if (autoApproveMode === "full" && m.autoApproveMode !== "full") {
        const ok = confirm("Turn on FULL auto-approve for this account?\n\nEVERY standard one-time “Allow”/“Approve” card will be clicked automatically, whatever the task — including payments, deleting data and password/credential use. Only “Always allow” is still never clicked.\n\nContinue only if you fully accept that for this account.");
        if (!ok) return;
      } else if (autoApproveMode === "filtered" && m.autoApproveMode === "off") {
        const ok = confirm("Turn on Filtered auto-approve for this account?\n\nOne-time tool “Allow” buttons will be clicked automatically without waiting for you, including publish/post/upload cards. Payment, sending messages/email to people, pure deletes, passwords/security and anything ambiguous still stay manual, but detection is text-based and cannot be perfect. Only continue if that trade-off is acceptable for this account.");
        if (!ok) return;
      }
      void runAction(async () => {
        if (m.editingId) {
          await api.updateAccount({
            accountId: m.editingId,
            alias,
            email: emailEl ? (email || null) : undefined,
            note,
            tags,
            proxyUrl: proxyUrl || null,
            timezone: timezone || null,
            cookieText: cookieText || undefined,
            autoApprove,
            autoApproveMode,
          });
        } else {
          await api.createAccount({ alias, note, tags, proxyUrl, timezone, cookieText, autoApprove, autoApproveMode });
        }
        await openModal(null);
      });
    });
  }

  if (modal?.kind === "quick_prompts") {
    const m = modal;
    document.querySelectorAll<HTMLElement>("[data-edit-prompt]").forEach((el) => {
      el.onclick = () => {
        const qp = (snapshot?.quickPrompts || []).find((p) => p.id === el.dataset.editPrompt);
        if (!qp) return;
        m.editingId = qp.id;
        m.label = qp.label;
        m.content = qp.content;
        render();
      };
    });
    document.querySelectorAll<HTMLElement>("[data-delete-prompt]").forEach((el) => {
      el.onclick = () => {
        void runAction(() => api.deleteQuickPrompt(el.dataset.deletePrompt!));
      };
    });
    document.getElementById("btn-submit-prompt")?.addEventListener("click", () => {
      const label = (document.getElementById("m-qp-label") as HTMLInputElement)?.value || "";
      const content = (document.getElementById("m-qp-content") as HTMLTextAreaElement)?.value || "";
      void runAction(async () => {
        await api.upsertQuickPrompt({ id: m.editingId || undefined, label, content });
        m.editingId = null;
        m.label = "";
        m.content = "";
        render();
      });
    });
  }

  if (modal?.kind === "group") {
    const m = modal;
    document.getElementById("btn-submit-group")?.addEventListener("click", () => {
      const name = (document.getElementById("m-grp-name") as HTMLInputElement)?.value || "";
      const members: MemberKey[] = [];
      document.querySelectorAll<HTMLInputElement>("[data-grp-member]:checked").forEach((cb) => {
        const [kind, id] = cb.dataset.grpMember!.split(":") as [MemberKind, string];
        members.push({ kind, id });
      });
      if (!name.trim()) {
        showToast("Group name cannot be empty — type a name for the group first", true);
        return;
      }
      if (members.length === 0) {
        showToast("Select at least one group member", true);
        return;
      }
      void runAction(async () => {
        if (m.editingId) await api.updateGroupChat(m.editingId, name, members);
        else await api.createGroupChat(name, members);
        await openModal(null);
      });
    });
  }

  if (modal?.kind === "external_agents") {
    const m = modal;
    document.getElementById("m-ext-kind")?.addEventListener("change", (e) => {
      m.agentKind = (e.target as HTMLSelectElement).value as ExternalAgentKind;
      render();
    });
    document.querySelectorAll<HTMLElement>("[data-ext-preset]").forEach((el) => {
      el.onclick = () => {
        const p = el.dataset.extPreset;
        if (p === "openai") Object.assign(m, { agentKind: "openai_api", name: "GPT-4o", baseUrl: "https://api.openai.com/v1", model: "gpt-4o" });
        if (p === "deepseek") Object.assign(m, { agentKind: "openai_api", name: "DeepSeek", baseUrl: "https://api.deepseek.com/v1", model: "deepseek-chat" });
        if (p === "ollama") Object.assign(m, { agentKind: "openai_api", name: "Ollama-Qwen", baseUrl: "http://127.0.0.1:11434/v1", model: "qwen2.5:14b" });
        if (p === "claude") Object.assign(m, { agentKind: "local_cli", name: "Claude-Code", command: "claude", args: "-p" });
        if (p === "codex") Object.assign(m, { agentKind: "local_cli", name: "Codex-CLI", command: "codex", args: "exec {prompt}" });
        render();
      };
    });
    document.querySelectorAll<HTMLElement>("[data-del-ext]").forEach((el) => {
      el.onclick = () => {
        void runAction(() => api.deleteExternalAgent(el.dataset.delExt!));
      };
    });
    document.getElementById("btn-submit-ext")?.addEventListener("click", () => {
      const name = (document.getElementById("m-ext-name") as HTMLInputElement)?.value || "";
      const baseUrl = (document.getElementById("m-ext-url") as HTMLInputElement)?.value || "";
      const model = (document.getElementById("m-ext-model") as HTMLInputElement)?.value || "";
      const apiKey = (document.getElementById("m-ext-key") as HTMLInputElement)?.value || "";
      const command = (document.getElementById("m-ext-cmd") as HTMLInputElement)?.value || "";
      const argsRaw = (document.getElementById("m-ext-args") as HTMLInputElement)?.value || "";
      const workdir = (document.getElementById("m-ext-workdir") as HTMLInputElement)?.value || "";
      void runAction(async () => {
        await api.upsertExternalAgent({
          kind: m.agentKind,
          name,
          baseUrl,
          apiKey,
          model,
          command,
          args: argsRaw.split(/\s+/).filter(Boolean),
          workdir: workdir || null,
        });
        m.name = "";
        render();
      }, "External agent added");
    });
  }

  if (modal?.kind === "group_knowledge") {
    const m = modal;
    const syncDrafts = () => {
      const ctxEl = document.getElementById("m-gk-ctx") as HTMLTextAreaElement | null;
      if (ctxEl) m.sharedContext = ctxEl.value;
      document.querySelectorAll<HTMLInputElement>("[data-gk-role]").forEach((inp) => {
        m.memberRoles[inp.dataset.gkRole!] = inp.value;
      });
    };
    document.querySelectorAll<HTMLElement>("[data-gk-tab]").forEach((el) => {
      el.onclick = () => {
        syncDrafts();
        m.tab = el.dataset.gkTab as "context" | "skills" | "roles";
        render();
      };
    });
    document.querySelectorAll<HTMLElement>("[data-gk-import-skill]").forEach((el) => {
      el.onclick = () => {
        const sk = snapshot?.skills.find((s) => s.id === el.dataset.gkImportSkill);
        if (!sk) return;
        m.sharedSkills.push({
          id: crypto.randomUUID(),
          name: sk.name,
          description: sk.description,
          content: sk.content,
          enabled: true,
          globalSkillId: sk.id,
        });
        render();
      };
    });
    document.querySelectorAll<HTMLInputElement>("[data-gk-toggle-skill]").forEach((el) => {
      el.onchange = () => {
        const idx = Number(el.dataset.gkToggleSkill);
        if (m.sharedSkills[idx]) m.sharedSkills[idx].enabled = el.checked;
      };
    });
    document.querySelectorAll<HTMLElement>("[data-gk-del-skill]").forEach((el) => {
      el.onclick = () => {
        m.sharedSkills.splice(Number(el.dataset.gkDelSkill), 1);
        render();
      };
    });
    document.getElementById("btn-submit-gk")?.addEventListener("click", () => {
      syncDrafts();
      const memberRoles = Object.entries(m.memberRoles)
        .filter(([, role]) => role.trim())
        .map(([keyStr, role]) => {
          const [kind, id] = keyStr.split(":") as [MemberKind, string];
          return { member: { kind, id }, role };
        });
      void runAction(async () => {
        await api.updateGroupKnowledge({
          groupId: m.groupId,
          sharedContext: m.sharedContext,
          sharedSkills: m.sharedSkills,
          memberRoles,
        });
        await openModal(null);
      }, "Group chat knowledge & skills saved");
    });
  }

  if (modal?.kind === "skill_editor") {
    const m = modal;
    document.getElementById("btn-submit-skill")?.addEventListener("click", () => {
      void runAction(async () => {
        await api.upsertSkill({
          id: m.editingId || undefined,
          name: (document.getElementById("m-sk-name") as HTMLInputElement).value,
          slug: (document.getElementById("m-sk-slug") as HTMLInputElement).value,
          category: (document.getElementById("m-sk-cat") as HTMLInputElement).value,
          scope: (document.getElementById("m-sk-scope") as HTMLSelectElement).value as SkillScope,
          description: (document.getElementById("m-sk-desc") as HTMLInputElement).value,
          content: (document.getElementById("m-sk-content") as HTMLTextAreaElement).value,
        });
        await openModal(null);
      }, "Skill saved");
    });
  }

  if (modal?.kind === "plugin_install") {
    const m = modal;
    document.getElementById("btn-fill-sample-plugin")?.addEventListener("click", () => {
      m.rawJson = SAMPLE_CUSTOM_PLUGIN_MANIFEST;
      render();
    });
    document.getElementById("btn-submit-plugin")?.addEventListener("click", () => {
      const raw = (document.getElementById("m-pl-json") as HTMLTextAreaElement).value;
      void runAction(async () => {
        await api.installCustomPlugin(raw);
        await openModal(null);
      });
    });
  }

  if (modal?.kind === "plugin_config") {
    const m = modal;
    document.getElementById("btn-submit-plugin-cfg")?.addEventListener("click", () => {
      void runAction(async () => {
        if (m.pluginId === "builtin-auto-approve") {
          const cooldownMs = Number((document.getElementById("m-pc-cooldown") as HTMLInputElement).value || 4000);
          const extraDangerKeywords = (document.getElementById("m-pc-danger") as HTMLInputElement).value || "";
          await api.updatePluginConfig(m.pluginId, { cooldownMs, extraDangerKeywords });
        } else if (m.pluginId === "builtin-quota-keepalive") {
          const intervalMins = Number((document.getElementById("m-pc-interval") as HTMLInputElement).value || 15);
          await api.updatePluginConfig(m.pluginId, { intervalMins });
        } else {
          const css = (document.getElementById("m-pc-css") as HTMLTextAreaElement).value || "";
          await api.updatePluginConfig(m.pluginId, {}, css);
        }
        await openModal(null);
      });
    });
  }
}

// Global Native macOS Titlebar Drag, Double-Click Zoom & ⌘\ Sidebar Toggle
function setupNativeWindowInteractions(): void {
  const isInteractiveTarget = (target: EventTarget | null): boolean => {
    const el = target instanceof HTMLElement ? target : null;
    if (!el) return true;
    return Boolean(el.closest("button, a, input, select, textarea, [data-no-drag]"));
  };

  document.addEventListener("mousedown", (e) => {
    if (e.button !== 0 || e.detail > 1) return;
    const el = e.target instanceof HTMLElement ? e.target : null;
    if (!el?.closest("[data-window-drag]")) return;
    if (isInteractiveTarget(el)) return;
    e.preventDefault();
    void api.startWindowDrag();
  });

  document.addEventListener("dblclick", (e) => {
    const el = e.target instanceof HTMLElement ? e.target : null;
    if (!el?.closest("[data-window-drag]")) return;
    if (isInteractiveTarget(el)) return;
    void api.toggleWindowZoom();
  });

  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && modal && !appLocked) {
      e.preventDefault();
      void openModal(null);
      return;
    }
    const mod = e.metaKey || e.ctrlKey;
    if (!mod || e.altKey || appLocked) return;
    const k = e.key.toLowerCase();
    if (k === "k") {
      e.preventDefault();
      if (modal?.kind === "command_palette") void openModal(null);
      else void openModal({ kind: "command_palette", query: "" });
      return;
    }
    if (k === "m") {
      e.preventDefault();
      document.getElementById("btn-toggle-mini-mode")?.click();
      return;
    }
    if (e.key === "=" || e.key === "+") {
      e.preventDefault();
      void api.setActiveMuseZoom(0.1).then((r) => showToast(`${bi("页面缩放", "Zoom")}: ${r.zoomPercent}%`));
      return;
    }
    if (e.key === "-") {
      e.preventDefault();
      void api.setActiveMuseZoom(-0.1).then((r) => showToast(`${bi("页面缩放", "Zoom")}: ${r.zoomPercent}%`));
      return;
    }
    if (e.key === "0") {
      e.preventDefault();
      void api.setActiveMuseZoom(0).then((r) => showToast(`${bi("页面缩放", "Zoom")}: ${r.zoomPercent}%`));
      return;
    }
    if (e.key === "\\" || e.key === "|") {
      e.preventDefault();
      if (e.shiftKey) {
        if (isSplitViewActive()) void closeSplitView();
        else void openSplitView();
      } else {
        void toggleSidebar();
      }
      return;
    }
    if (isWinPlatform() && snapshot && snapshot.accounts.length > 0 && !modal) {
      if (e.key >= "1" && e.key <= "9") {
        const idx = Number(e.key) - 1;
        if (idx < snapshot.accounts.length) {
          e.preventDefault();
          void runAction(() => api.selectAccount(snapshot!.accounts[idx].id));
        }
      } else if (e.key === "[" || e.key === "]") {
        const cur = snapshot.accounts.findIndex((a) => a.id === snapshot!.activeAccountId);
        const len = snapshot.accounts.length;
        const nextIdx = e.key === "[" ? (cur <= 0 ? len - 1 : cur - 1) : (cur < 0 ? 0 : (cur + 1) % len);
        e.preventDefault();
        void runAction(() => api.selectAccount(snapshot!.accounts[nextIdx].id));
      }
    }
  });
}

function patchUpdateProgressInPlace(next: ManagerSnapshot): boolean {
  const prevUpd = snapshot?.updateState;
  const nextUpd = next.updateState;
  if (!prevUpd || !nextUpd) return false;
  const bothUpdating =
    (prevUpd.status === "downloading" || prevUpd.status === "installing") &&
    (nextUpd.status === "downloading" || nextUpd.status === "installing");
  if (!bothUpdating) return false;
  if (snapshot?.activeSection !== next.activeSection) return false;
  if (snapshot?.notice !== next.notice) return false;

  const pct = Math.round((nextUpd.progress || 0) * 100);
  const bars = document.querySelectorAll<HTMLElement>("[data-upd-progress-bar]");
  if (bars.length === 0) return false;

  bars.forEach((bar) => {
    bar.style.width = `${pct}%`;
  });
  document.querySelectorAll<HTMLElement>("[data-upd-progress-pct]").forEach((el) => {
    el.textContent = `${pct}%`;
  });
  document.querySelectorAll<HTMLElement>("[data-upd-progress-msg]").forEach((el) => {
    el.textContent = nextUpd.message || "Updating automatically…";
  });
  const topPill = document.getElementById("btn-open-update-modal");
  if (topPill) topPill.innerHTML = `${ICO.download} Updating ${pct}%`;
  const setBtn = document.getElementById("btn-open-update-modal-settings");
  if (setBtn) setBtn.innerHTML = `${ICO.download} Updating ${pct}%`;
  return true;
}

function patchDownloadProgressInPlace(next: ManagerSnapshot): boolean {
  const prevDls = snapshot?.downloads || [];
  const nextDls = next.downloads || [];
  if (prevDls.length === 0 || prevDls.length !== nextDls.length) return false;
  if (snapshot?.activeSection !== next.activeSection) return false;
  if (snapshot?.notice !== next.notice) return false;
  if (snapshot?.activeAccountId !== next.activeAccountId) return false;
  const sameShape = prevDls.every((d, i) => d.id === nextDls[i].id && d.status === nextDls[i].status);
  if (!sameShape) return false;
  const hasActive = nextDls.some((d) => d.status === "downloading");
  if (!hasActive) return false;

  const summary = summarizeDownloads(nextDls);
  const metaEl = document.querySelector<HTMLElement>("[data-dl-pill-meta]");
  const barEl = document.querySelector<HTMLElement>("[data-dl-pill-bar]");
  if (metaEl) metaEl.textContent = summary.metaText;
  if (barEl) {
    barEl.classList.toggle("indeterminate", !summary.hasKnownTotal);
    barEl.style.width = `${summary.hasKnownTotal ? summary.pct.toFixed(1) : "38"}%`;
  }

  for (const d of nextDls) {
    if (d.status !== "downloading") continue;
    const hasTot = (d.totalBytes || 0) > 0;
    const pct = hasTot ? Math.min(100, Math.round((d.receivedBytes / d.totalBytes) * 100)) : 0;
    const itemMeta = document.querySelector<HTMLElement>(`[data-dl-item-meta="${d.id}"]`);
    if (itemMeta) {
      itemMeta.textContent = hasTot
        ? `${formatDownloadSize(d.receivedBytes)} / ${formatDownloadSize(d.totalBytes)} (${pct}%)`
        : `${formatDownloadSize(d.receivedBytes)} · Downloading…`;
    }
    const itemBar = document.querySelector<HTMLElement>(`[data-dl-item-bar="${d.id}"]`);
    if (itemBar) {
      itemBar.classList.toggle("syncing", !hasTot);
      itemBar.style.width = `${hasTot ? pct : 36}%`;
    }
  }
  return Boolean(metaEl || modal?.kind === "downloads");
}

let lastPendingAuthIds = new Set<string>();
let lastPendingChimeAt = 0;

function playPendingAuthChime(): void {
  const now = Date.now();
  if (now - lastPendingChimeAt < 8000) return;
  lastPendingChimeAt = now;
  try {
    const AudioCtx = window.AudioContext || (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!AudioCtx) return;
    const ctx = new AudioCtx();
    const playTone = (freq: number, startOffset: number, dur: number) => {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = "sine";
      osc.frequency.setValueAtTime(freq, ctx.currentTime + startOffset);
      gain.gain.setValueAtTime(0.001, ctx.currentTime + startOffset);
      gain.gain.exponentialRampToValueAtTime(0.11, ctx.currentTime + startOffset + 0.02);
      gain.gain.exponentialRampToValueAtTime(0.0001, ctx.currentTime + startOffset + dur);
      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start(ctx.currentTime + startOffset);
      osc.stop(ctx.currentTime + startOffset + dur + 0.02);
    };
    playTone(659.25, 0, 0.14);
    playTone(880, 0.13, 0.18);
    setTimeout(() => {
      ctx.close().catch(() => {});
    }, 500);
  } catch {
    // Ignore audio autoplay restrictions
  }
}

async function init(): Promise<void> {
  setupNativeWindowInteractions();
  api.onSnapshot((next) => {
    const nextPendingIds = new Set(
      (next.accountBotStates || []).filter((b) => b.status === "needs_auth").map((b) => b.accountId)
    );
    let hasNewlyPending = false;
    for (const id of nextPendingIds) {
      if (!lastPendingAuthIds.has(id)) {
        hasNewlyPending = true;
        break;
      }
    }
    lastPendingAuthIds = nextPendingIds;
    if (hasNewlyPending) {
      playPendingAuthChime();
    }

    const prevActiveId = snapshot?.activeAccountId ?? null;
    if (splitSecondaryAccountId) {
      if (!next.accounts.some((a) => a.id === splitSecondaryAccountId)) {
        splitSecondaryAccountId = null;
        splitDualSend = false;
      } else if (splitSecondaryAccountId === next.activeAccountId) {
        splitSecondaryAccountId = prevActiveId && prevActiveId !== next.activeAccountId ? prevActiveId : null;
      }
    }
    document.documentElement.dataset.platform = next.platform || "darwin";
    if (patchUpdateProgressInPlace(next) || patchDownloadProgressInPlace(next)) {
      snapshot = next;
      return;
    }
    const prevSnap = snapshot;
    snapshot = next;
    // Never interrupt an active modal with unrelated background account/quota snapshots
    if (modal && modal.kind !== "update" && modal.kind !== "downloads") {
      if (modal.kind === "relay") {
        const relaySame =
          JSON.stringify(prevSnap?.relayState ?? null) === JSON.stringify(next.relayState ?? null) &&
          JSON.stringify(prevSnap?.settings?.relay ?? null) === JSON.stringify(next.settings?.relay ?? null);
        if (relaySame) return;
      } else {
        return;
      }
    }
    render();
    maybeAutoPromptUpdate(next);
  });
  snapshot = await api.getSnapshot();
  document.documentElement.dataset.platform = snapshot.platform || "darwin";
  render();
  maybeAutoPromptUpdate(snapshot);
}

void init();
