import { AUTO_ROUTE_COOLDOWN_MS, evaluateAccountQuota } from "./quota";
import type {
  ExternalAgentRecord,
  GroupChatRecord,
  GroupSharedSkill,
  MemberKey,
  MemberKind,
  MuseAccountRecord,
} from "./types";

export function memberKeyId(key: MemberKey): string {
  return `${key.kind}:${key.id}`;
}

export function memberKeysEqual(a: MemberKey, b: MemberKey): boolean {
  return a.kind === b.kind && a.id === b.id;
}

export interface EligibleMember {
  key: MemberKey;
  alias: string;
}

function startsWithIgnoreCase(haystack: string, needle: string): number | null {
  if (!needle) return null;
  if (haystack.slice(0, needle.length).toLowerCase() === needle.toLowerCase()) {
    return needle.length;
  }
  return null;
}

function isAsciiAlnum(ch: string | undefined): boolean {
  return Boolean(ch && /^[a-z0-9]$/i.test(ch));
}

/**
 * Parses @all / @全体 / @member mentions from message text.
 */
export function parseAtMentions(
  content: string,
  eligibleMembers: EligibleMember[]
): { mentionAll: boolean; mentionedKeys: MemberKey[]; mentionedChannels: MemberKind[] } {
  const sorted = [...eligibleMembers].sort((a, b) => b.alias.length - a.alias.length);
  const mentionedKeys: MemberKey[] = [];
  const mentionedChannels: MemberKind[] = [];
  let mentionAll = false;

  const channelAliases: Array<[string, MemberKind]> = [
    ["muse", "muse"],
    ["api", "api"],
    ["cli", "cli"],
  ];

  let idx = 0;
  while (idx < content.length) {
    const ch = content[idx];
    if (ch !== "@" && ch !== "＠") {
      idx += 1;
      continue;
    }
    const prev = idx > 0 ? content[idx - 1] : undefined;
    if (isAsciiAlnum(prev)) {
      idx += 1;
      continue;
    }
    const after = content.slice(idx + 1);
    if (
      after.startsWith("全体成员") ||
      after.startsWith("全体") ||
      after.startsWith("所有人") ||
      (startsWithIgnoreCase(after, "all") !== null && !isAsciiAlnum(after[3]))
    ) {
      mentionAll = true;
      idx += 1;
      continue;
    }

    let matchedMember = false;
    for (const item of sorted) {
      const mLen = startsWithIgnoreCase(after, item.alias);
      if (mLen !== null) {
        const lastChar = item.alias[item.alias.length - 1];
        const nextChar = after[mLen];
        // "@mio@dropmail.us" is an email token, not a mention of the
        // short alias "mio" (full-email alias, sorted first, wins).
        if (nextChar === "@") continue;
        if (isAsciiAlnum(lastChar) && isAsciiAlnum(nextChar)) continue;
        if (!mentionedKeys.some((k) => memberKeysEqual(k, item.key))) {
          mentionedKeys.push(item.key);
        }
        idx += 1 + mLen;
        matchedMember = true;
        break;
      }
    }
    if (matchedMember) continue;

    let matchedChannel = false;
    for (const [label, kind] of channelAliases) {
      const mLen = startsWithIgnoreCase(after, label);
      if (mLen !== null && !isAsciiAlnum(after[mLen])) {
        if (!mentionedChannels.includes(kind)) {
          mentionedChannels.push(kind);
        }
        idx += 1 + mLen;
        matchedChannel = true;
        break;
      }
    }
    if (!matchedChannel) idx += 1;
  }

  return { mentionAll, mentionedKeys, mentionedChannels };
}

export function stripRoutingMentions(
  content: string,
  eligibleMembers: EligibleMember[]
): string {
  const aliases = [...eligibleMembers.map((m) => m.alias), "全体成员", "全体", "所有人", "all", "muse", "api", "cli"].sort(
    (a, b) => b.length - a.length
  );

  let out = "";
  let i = 0;
  while (i < content.length) {
    const ch = content[i];
    if ((ch === "@" || ch === "＠") && !(i > 0 && isAsciiAlnum(content[i - 1]))) {
      const after = content.slice(i + 1);
      let matchLen: number | null = null;
      for (const alias of aliases) {
        const len = startsWithIgnoreCase(after, alias);
        if (len !== null) {
          const lastChar = alias[alias.length - 1];
          const nextChar = after[len];
          if (isAsciiAlnum(lastChar) && isAsciiAlnum(nextChar)) continue;
          matchLen = len;
          break;
        }
      }
      if (matchLen !== null) {
        i += 1 + matchLen;
        while (i < content.length && /[ \t、]/.test(content[i])) i += 1;
        continue;
      }
    }
    out += ch;
    i += 1;
  }

  const cleaned = out.replace(/^[\s，,、：:]+/, "").trim();
  return cleaned || content.trim();
}

export interface MentionTaskAssignment {
  key: MemberKey;
  alias: string;
  task: string;
}

export interface SplitMentionTasks {
  sharedContext: string;
  assignments: MentionTaskAssignment[];
}

function cleanTaskSegment(raw: string): string {
  return raw
    .replace(/^[\s:：,，、;；\-–—]+/, "")
    .replace(/[\s,，;；:：]+$/, "")
    .trim();
}

/**
 * Splits a normal group-chat message like
 * "@mio do task A, @yer do task B" into one task per mentioned member.
 * Text before the first mention becomes shared context for everyone.
 * Returns null (caller falls back to whole-message delivery) when the
 * message is ambiguous: fewer than two distinct mentioned members, an
 * empty task segment, or an @all/@muse routing mention is present.
 */
export function splitMentionTasks(
  content: string,
  eligibleMembers: EligibleMember[]
): SplitMentionTasks | null {
  const lower = content.toLowerCase();
  if (/(^|\s)@(all|muse|api|cli)(?![a-z0-9])/i.test(content)) return null;
  if (content.includes("@全体") || content.includes("@所有人")) return null;

  interface Hit { start: number; end: number; member: EligibleMember }
  const hits: Hit[] = [];
  for (const member of eligibleMembers) {
    const alias = member.alias.trim();
    if (!alias) continue;
    const needle = `@${alias.toLowerCase()}`;
    let from = 0;
    for (;;) {
      const idx = lower.indexOf(needle, from);
      if (idx < 0) break;
      const prev = idx > 0 ? content[idx - 1] : undefined;
      const next = content[idx + needle.length];
      const lastChar = alias[alias.length - 1];
      if (!isAsciiAlnum(prev) && next !== "@" && !(isAsciiAlnum(lastChar) && isAsciiAlnum(next))) {
        hits.push({ start: idx, end: idx + needle.length, member });
      }
      from = idx + needle.length;
    }
  }
  hits.sort((a, b) => a.start - b.start);
  // Drop overlapping hits (e.g. a shorter alias inside a longer one).
  const clean: Hit[] = [];
  for (const hit of hits) {
    if (clean.length > 0 && hit.start < clean[clean.length - 1].end) continue;
    clean.push(hit);
  }
  const distinct = new Set(clean.map((h) => memberKeyId(h.member.key)));
  if (distinct.size < 2) return null;

  const sharedContext = cleanTaskSegment(content.slice(0, clean[0].start));
  const byKey = new Map<string, MentionTaskAssignment>();
  for (let i = 0; i < clean.length; i += 1) {
    const segEnd = i + 1 < clean.length ? clean[i + 1].start : content.length;
    const task = cleanTaskSegment(content.slice(clean[i].end, segEnd));
    if (!task) return null;
    const id = memberKeyId(clean[i].member.key);
    const existing = byKey.get(id);
    if (existing) existing.task = `${existing.task}\n${task}`;
    else byKey.set(id, { key: clean[i].member.key, alias: clean[i].member.alias, task });
  }
  return { sharedContext, assignments: [...byKey.values()] };
}

/** Builds the per-member message text for a split-task assignment. */
export function buildSplitTaskContent(sharedContext: string, task: string): string {
  const ctx = sharedContext.trim();
  if (!ctx) return task;
  return `[Shared context]\n${ctx}\n\n[Your task]\n${task}`;
}

export interface AutoRouteContext {
  accounts: MuseAccountRecord[];
  externalAgents: ExternalAgentRecord[];
  group: GroupChatRecord;
  busyMemberIds: Set<string>;
  cooldownUntilMs: Map<string, number>;
  lastAssignedMs: Map<string, number>;
  stickyChannelAccount: Map<string, MemberKey>;
  nowMs?: number;
}

/**
 * Selects the best available account for a channel (e.g. "muse") by remaining quota,
 * skipping depleted/needs_auth/cooling-down/busy accounts when healthier options exist.
 */
export function selectAutoChannelAccount(
  ctx: AutoRouteContext,
  channel: MemberKind,
  eligibleMembers: EligibleMember[],
  excluded: MemberKey[]
): EligibleMember {
  const now = ctx.nowMs ?? Date.now();
  const channelLabel = channel === "muse" ? "Muse" : channel === "api" ? "OpenAI API" : "Local CLI";
  const candidatesRaw = eligibleMembers.filter(
    (m) => m.key.kind === channel && !excluded.some((ex) => memberKeysEqual(ex, m.key))
  );

  if (candidatesRaw.length === 0) {
    throw new Error(`No members available in the "${channelLabel}" channel`);
  }

  const usable: Array<{
    member: EligibleMember;
    inCooldown: boolean;
    isBusy: boolean;
    tier: number;
    effectiveUsedPercent: number;
    stickyOk: boolean;
    lastAssigned: number;
  }> = [];

  for (const m of candidatesRaw) {
    const latestMsg = [...ctx.group.messages]
      .reverse()
      .find((msg) => msg.role === "assistant" && msg.sender && memberKeysEqual(msg.sender, m.key));
    if (latestMsg?.status === "needs_auth") continue;

    let evalQuota = { depleted: false, stickyOk: true, tier: 3, effectiveUsedPercent: 50 };
    if (m.key.kind === "muse") {
      const acc = ctx.accounts.find((a) => a.id === m.key.id);
      if (!acc || acc.authState === "logged_out") continue;
      evalQuota = evaluateAccountQuota(acc);
    }
    if (evalQuota.depleted) continue;

    const keyStr = memberKeyId(m.key);
    const isBusy =
      ctx.busyMemberIds.has(keyStr) ||
      ctx.group.messages.some(
        (msg) =>
          msg.sender &&
          memberKeysEqual(msg.sender, m.key) &&
          (msg.status === "queued" || msg.status === "sending" || msg.status === "streaming")
      );
    const inCooldown = (ctx.cooldownUntilMs.get(keyStr) ?? 0) > now;
    const lastAssigned = ctx.lastAssignedMs.get(keyStr) ?? 0;

    usable.push({
      member: m,
      inCooldown,
      isBusy,
      tier: evalQuota.tier,
      effectiveUsedPercent: evalQuota.effectiveUsedPercent,
      stickyOk: evalQuota.stickyOk,
      lastAssigned,
    });
  }

  if (usable.length === 0) {
    throw new Error(`All accounts in the "${channelLabel}" channel are out of quota or awaiting authorization`);
  }

  const stickyKey = ctx.stickyChannelAccount.get(`${ctx.group.id}:${channel}`);
  if (stickyKey) {
    const sticky = usable.find((c) => memberKeysEqual(c.member.key, stickyKey));
    if (sticky && !sticky.isBusy && !sticky.inCooldown && sticky.stickyOk) {
      return sticky.member;
    }
  }

  usable.sort((a, b) => {
    if (a.inCooldown !== b.inCooldown) return a.inCooldown ? 1 : -1;
    if (a.isBusy !== b.isBusy) return a.isBusy ? 1 : -1;
    if (a.tier !== b.tier) return a.tier - b.tier;
    if (a.effectiveUsedPercent !== b.effectiveUsedPercent) {
      return a.effectiveUsedPercent - b.effectiveUsedPercent;
    }
    return a.lastAssigned - b.lastAssigned;
  });

  return usable[0].member;
}

export function buildGroupMemberPrompt(params: {
  group: GroupChatRecord;
  memberKey: MemberKey;
  memberAlias: string;
  eligibleMembers: EligibleMember[];
  rawUserContent: string;
  stageInstruction?: string | null;
  includeKnowledge: boolean;
  hopDepth?: number;
  extraSkills?: GroupSharedSkill[];
}): { systemPrompt: string; userPrompt: string; combinedWebPrompt: string } {
  const {
    group,
    memberKey,
    memberAlias,
    eligibleMembers,
    rawUserContent,
    stageInstruction,
    includeKnowledge,
    hopDepth = 0,
    extraSkills = [],
  } = params;

  const cleanQuestion = stripRoutingMentions(rawUserContent, eligibleMembers);
  const myRole = group.memberRoles.find((r) => memberKeysEqual(r.member, memberKey))?.role.trim() || "";
  const allSkills = [...group.sharedSkills, ...extraSkills].filter((s) => s.enabled && s.content.trim());

  const sysSections: string[] = [];
  if (includeKnowledge) {
    if (myRole) {
      sysSections.push(`Your group chat role: ${myRole} (please answer mainly from this perspective).`);
    }
    if (group.sharedContext.trim()) {
      sysSections.push(`[Shared context]\n${group.sharedContext.trim().slice(0, 3200)}`);
    }
    if (allSkills.length > 0) {
      const lines = allSkills.map((sk) => `- "${sk.name.trim()}": ${sk.content.trim()}`);
      sysSections.push(`[Enabled skills]\n${lines.join("\n").slice(0, 4200)}`);
    }
  }

  if (group.workflowMode === "a2a_relay") {
    const peers = eligibleMembers
      .filter((m) => !memberKeysEqual(m.key, memberKey))
      .map((m) => `@${m.alias}`);
    if (peers.length > 0 && hopDepth < group.maxRelayHops) {
      sysSections.push(
        `[A2A relay rules] You are "${memberAlias}". If you need another member to continue, add to, or verify your answer, mention them at the end of your reply with ${peers.join(" / ")} (${group.maxRelayHops - hopDepth} relay hop(s) remaining); if your conclusion is complete, no mention is needed.`
      );
    }
  }

  const stageClean = (stageInstruction || "").trim();
  if (stageClean) {
    sysSections.push(`[Stage requirements]\n${stageClean}`);
  }

  const systemPrompt = sysSections.join("\n\n");
  const userPrompt = cleanQuestion;

  if (!systemPrompt) {
    return { systemPrompt: "", userPrompt, combinedWebPrompt: userPrompt };
  }

  const combinedWebPrompt = [
    systemPrompt,
    `[Current question]\n${userPrompt}`,
    "(Answer the 'Current question' directly; do not repeat the bracketed headings above)",
  ].join("\n\n");

  return { systemPrompt, userPrompt, combinedWebPrompt };
}

export function buildReviewStageInstruction(
  stage: "draft" | "critique" | "synthesis",
  draftText: string,
  draftAuthor: string,
  critiques: Array<{ author: string; content: string }> = []
): string {
  if (stage === "draft") {
    return "You are responsible for the 'Draft proposal' stage: first provide a clear, actionable first draft or core answer for other members to cross-review.";
  }
  if (stage === "critique") {
    return [
      `You are responsible for the "Cross-review" stage. Here is the draft proposal submitted by "${draftAuthor}":`,
      "---",
      draftText.slice(0, 3500),
      "---",
      "Focus on gaps, edge-case risks, flawed assumptions, or areas for improvement in this draft, and suggest specific improvements.",
    ].join("\n");
  }
  const critiqueSummary = critiques
    .map((c) => `[Review feedback from ${c.author}]\n${c.content.slice(0, 1800)}`)
    .join("\n\n");
  return [
    `You are responsible for the "Final synthesis" stage. Here is the draft proposal by "${draftAuthor}" along with the review feedback:`,
    "--- Draft ---",
    draftText.slice(0, 2500),
    "--- Review feedback ---",
    critiqueSummary.slice(0, 4000),
    "---",
    "Incorporate the reasonable suggestions, fix the issues found, and produce the final conclusion.",
  ].join("\n");
}

export function summarizeLatestRoundForContext(group: GroupChatRecord): string | null {
  let lastUserIdx = -1;
  for (let i = group.messages.length - 1; i >= 0; i -= 1) {
    if (group.messages[i].role === "user") {
      lastUserIdx = i;
      break;
    }
  }
  if (lastUserIdx < 0) return null;
  const userMsg = group.messages[lastUserIdx];
  const replies = group.messages
    .slice(lastUserIdx + 1)
    .filter((m) => m.role === "assistant" && m.status === "done" && m.content.trim());
  if (replies.length === 0) return null;

  const topic = userMsg.content.replace(/\s+/g, " ").trim().slice(0, 42);
  const lines = [`[Summary of this round's conclusions · ${topic}]`];
  for (const rep of replies) {
    const snippet = rep.content.replace(/\s+/g, " ").trim().slice(0, 320);
    const stageTag = rep.stageLabel ? `(${rep.stageLabel})` : "";
    lines.push(`- ${rep.senderName}${stageTag}: ${snippet}`);
  }
  return lines.join("\n");
}

export { AUTO_ROUTE_COOLDOWN_MS };

const UI_CHROME_LINES = new Set([
  "muse", "connected", "approvals history", "approvals", "idle",
  "copy", "copy code", "regenerate", "retry", "share", "edit",
  "like", "dislike", "消息", "已连接", "已阅读", "检查下载",
  "复制", "重新生成", "重试", "分享", "编辑",
]);

/**
 * Strips scraped muse.ai UI chrome (exact standalone lines in the
 * trailing block, e.g. "Muse\nConnected\nApprovals history") from a
 * reply. Mirrors strip_ui_chrome in windows group_engine.rs.
 */
function normalizeChromeLine(line: string): string {
  return line.trim().replace(/[.\u2026\s]+$/, "").toLowerCase();
}

function isUiChromeLine(line: string): boolean {
  const t = normalizeChromeLine(line);
  if (t === "" || UI_CHROME_LINES.has(t)) return true;
  return (
    t === "use your browser on another device" ||
    t ===
      "let muse use the chrome extension on windows? muse will be able to open and read pages, click, and type there" ||
    /^(?:allowed|denied|approved|rejected|always allowed|site always allowed) \u00b7 (?:just now|\d+[smhdw](?: ago)?|\d+ (?:seconds?|minutes?|hours?|days?|weeks?) ago|an? (?:minute|hour|day|week) ago)$/.test(t) ||
    /^share info with \S+$/.test(t) ||
    /^muse wants to check whether .+$/.test(t)
  );
}

function isUiChromeAnchor(lines: string[], i: number): boolean {
  const t = normalizeChromeLine(lines[i]);
  if (
    t === "approvals history" ||
    t === "approvals" ||
    t === "use your browser on another device" ||
    /^share info with \S+$/.test(t)
  ) {
    return true;
  }
  return (
    t === "muse" &&
    i + 1 < lines.length &&
    normalizeChromeLine(lines[i + 1]) === "connected"
  );
}

export function stripUiChrome(text: string): string {
  let lines = text.trimEnd().split(/\r?\n/);
  const anchor = lines.findIndex((_, i) => isUiChromeAnchor(lines, i));
  if (anchor >= 0) {
    lines = [
      ...lines.slice(0, anchor),
      ...lines.slice(anchor).filter((line) => !isUiChromeLine(line)),
    ];
  }
  while (lines.length > 0) {
    const t = normalizeChromeLine(lines[lines.length - 1]);
    if (t === "" || isUiChromeLine(lines[lines.length - 1])) lines.pop();
    else break;
  }
  return lines.join("\n").trimEnd();
}

/** Image references embedded in a reply (markdown, sandbox://, bare image/media URLs). */
export function extractImageRefs(text: string): string[] {
  const out: string[] = [];
  const push = (raw: string) => {
    const u = (raw || "").trim().replace(/^[<"']+|[>"']+$/g, "").replace(/[)\],;]+$/, "");
    if (!u || out.includes(u) || out.length >= 5) return;
    out.push(u);
  };
  const md = /!\[[^\]]*\]\(\s*(?:<([^>]+)>|(\S+?)(?:\s+"[^"]*")?)\s*\)/g;
  let m: RegExpExecArray | null;
  while ((m = md.exec(text)) !== null) push(m[1] || m[2] || "");
  for (const token of text.split(/\s+/)) {
    const t = token.replace(/^[([<"']+|[)\]>"']+$/g, "");
    if (t.startsWith("sandbox://")) push(t);
    else if (/^https?:\/\//i.test(t)) {
      const lower = t.toLowerCase();
      const path = lower.split(/[?#]/)[0];
      const isImage = /\.(png|jpe?g|gif|webp|bmp)$/.test(path);
      const isMedia = lower.includes("muse.ai") && /(\/media|\/image|\/file|attachment)/.test(lower);
      if (isImage || isMedia) push(t);
    }
  }
  return out;
}

/** Remove image markdown / bare image refs when sent as an attachment. */
export function stripImageMarkdown(text: string): string {
  let s = text.replace(/!\[[^\]]*\]\([^)]*\)/g, "");
  for (const r of extractImageRefs(text)) s = s.split(r).join("");
  return s
    .split(/\r?\n/)
    .map((l) => l.trimEnd())
    .filter((l, i, arr) => l.trim() !== "" || (i > 0 && arr[i - 1].trim() !== ""))
    .join("\n")
    .trim();
}

/** Short display name: user alias, else profile name, else email local part. */
export function accountShortName(acc: {
  alias: string;
  displayName?: string | null;
  autoAlias?: boolean;
}): string {
  const alias = (acc.alias || "").trim();
  if (!acc.autoAlias && alias && !alias.includes("@")) return alias;
  const dn = (acc.displayName || "").trim();
  if (dn && !dn.includes("@")) return dn;
  const local = alias.split("@")[0];
  return local || alias || "Muse";
}

/**
 * Remote group-management commands for the Discord/Telegram bridges:
 * /grup (list), /grup <name> (switch), /grup-baru <name> (create),
 * /grup-rename <name>. Telegram's command menu cannot contain "-",
 * so grup_baru / grup_rename are accepted as aliases everywhere.
 * Mirrored by parse_group_command / resolve_group_by_name in
 * windows/src-tauri/src/manager.rs.
 */
export type GroupCommandAction = "list" | "switch" | "create" | "rename";

export function parseGroupCommand(
  text: string
): { action: GroupCommandAction; arg: string } | null {
  const trimmed = text.trim();
  if (!trimmed.startsWith("!") && !trimmed.startsWith("/")) return null;
  const body = trimmed.slice(1);
  const match = body.match(/^(\S+)(?:\s+([\s\S]*))?$/);
  if (!match) return null;
  // Strip a Telegram @botname suffix: /grup@musehra_bot
  const name = match[1].split("@")[0].toLowerCase().replace(/_/g, "-");
  const arg = (match[2] || "").trim();
  if (name === "grup" || name === "group") {
    return { action: arg ? "switch" : "list", arg };
  }
  if (name === "grup-baru" || name === "group-baru" || name === "grupbaru") {
    return { action: "create", arg };
  }
  if (name === "grup-rename" || name === "group-rename") {
    return { action: "rename", arg };
  }
  return null;
}

/**
 * Resolve a group by name: exact case-insensitive match first, then a
 * unique partial (substring) match. Multiple candidates are ambiguous
 * so the caller can list them instead of guessing.
 */
export function resolveGroupByName<T extends { name: string }>(
  groups: T[],
  query: string
): { status: "found"; group: T } | { status: "ambiguous"; candidates: T[] } | { status: "none" } {
  const q = query.trim().toLowerCase();
  if (!q) return { status: "none" };
  const exact = groups.filter((g) => g.name.trim().toLowerCase() === q);
  if (exact.length === 1) return { status: "found", group: exact[0] };
  if (exact.length > 1) return { status: "ambiguous", candidates: exact };
  const partial = groups.filter((g) => g.name.toLowerCase().includes(q));
  if (partial.length === 1) return { status: "found", group: partial[0] };
  if (partial.length > 1) return { status: "ambiguous", candidates: partial };
  return { status: "none" };
}
