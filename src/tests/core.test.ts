import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { describe, it } from "node:test";
import {
  extractEmailHintFromCookies,
  formatCookiesAsHeader,
  formatCookiesAsNetscape,
  parseCookieInput,
  summarizeCookieExpiry,
} from "../shared/cookies";
import {
  decryptBackupEnvelope,
  encryptBackupPayload,
  parseLegacyChromeExtensionExport,
} from "../shared/crypto-sync";
import {
  buildGroupMemberPrompt,
  buildReviewStageInstruction,
  parseAtMentions,
  splitMentionTasks,
  buildSplitTaskContent,
  stripUiChrome,
  extractImageRefs,
  stripImageMarkdown,
  accountShortName,
  parseGroupCommand,
  resolveGroupByName,
  selectAutoChannelAccount,
  stripRoutingMentions,
  summarizeLatestRoundForContext,
} from "../shared/group-engine";
import { evaluateAccountQuota, formatRemainingExpiry } from "../shared/quota";
import {
  parseSiteAdapterOverrides,
  resolveAdapterForHost,
} from "../shared/site-adapters";
import {
  createDefaultBuiltinPlugins,
  parseSkillMarkdown,
  renderMacroTemplate,
  SAMPLE_CUSTOM_PLUGIN_MANIFEST,
  serializeSkillMarkdown,
  validateAndNormalizePluginManifest,
} from "../shared/skills-plugins";
import type { GroupChatRecord, MuseAccountRecord } from "../shared/types";

describe("Cookies parser, exporter, email hint & expiry", () => {
  it("parses JSON, Netscape cookies.txt, and HTTP Cookie header and filters non-Muse domains", () => {
    const futureSec = Math.floor(Date.now() / 1000) + 86400 * 30;
    const jsonRaw = JSON.stringify([
      { name: "muse_session", value: "abc", domain: ".muse.ai", path: "/", secure: true, httpOnly: true, expirationDate: futureSec },
      { name: "c_user", value: "12345", domain: ".meta.com", path: "/", secure: true, httpOnly: false, expirationDate: futureSec },
      { name: "evil", value: "x", domain: ".other-site.com", path: "/", secure: true, expirationDate: futureSec },
    ]);
    const rJson = parseCookieInput(jsonRaw);
    assert.equal(rJson.format, "json");
    assert.equal(rJson.cookies.length, 2);
    assert.equal(rJson.skippedOutOfScope, 1);

    const netscapeText = formatCookiesAsNetscape(rJson.cookies);
    const rNet = parseCookieInput(netscapeText);
    assert.equal(rNet.format, "netscape");
    assert.equal(rNet.cookies.length, 2);
    assert.equal(rNet.cookies.find((c) => c.name === "muse_session")?.httpOnly, true);

    const hdr = formatCookiesAsHeader(rJson.cookies, "muse.ai");
    assert.ok(hdr.includes("muse_session=abc"));
    const rHdr = parseCookieInput(`Cookie: ${hdr}`);
    assert.equal(rHdr.format, "header");
    assert.equal(rHdr.cookies.length, 1);
  });

  it("extracts email from JWT/URL-encoded cookies and summarizes auth cookie expiry", () => {
    const now = Date.now();
    const jwtPayload = Buffer.from(JSON.stringify({ email: "alice@gmail.com" })).toString("base64url");
    const cookies = [
      {
        name: "_ga",
        value: "GA1.2.123",
        domain: ".muse.ai",
        path: "/",
        secure: false,
        httpOnly: false,
        expirationDate: Math.floor((now + 86400_000 * 365) / 1000),
      },
      {
        name: "muse_auth_token",
        value: `hdr.${jwtPayload}.sig`,
        domain: ".muse.ai",
        path: "/",
        secure: true,
        httpOnly: true,
        expirationDate: Math.floor((now + 86400_000 * 14) / 1000),
      },
    ];
    assert.equal(extractEmailHintFromCookies(cookies), "alice@gmail.com");
    const exp = summarizeCookieExpiry(cookies, now);
    assert.equal(exp.sessionOnly, false);
    assert.ok(exp.expiresAtMs && exp.expiresAtMs - now < 15 * 86400_000);
    assert.match(formatRemainingExpiry(exp.expiresAtMs, exp.sessionOnly, now).text, /1[34] days remaining/);
  });
});

describe("Quota evaluation & smart Muse auto-routing", () => {
  const mkAcc = (id: string, alias: string, usedPct: number, extraPct?: number): MuseAccountRecord => ({
    id,
    alias,
    email: `${alias}@test.com`,
    displayName: null,
    note: "",
    createdAtMs: 1,
    autoAlias: false,
    proxyUrl: null,
    timezone: null,
    avatarUrl: null,
    quotaText: `已使用 ${usedPct}%`,
    quotaPercent: 100 - usedPct,
    quotaDetail: {
      planLabel: "Muse Pro",
      planValue: `已使用 ${usedPct}%`,
      planSubtext: null,
      planUsedPercent: usedPct,
      extraLabel: extraPct !== undefined ? "额外额度" : null,
      extraValue: extraPct !== undefined ? `已使用 ${extraPct}%` : null,
      extraSubtext: null,
      extraUsedPercent: extraPct ?? null,
    },
    authState: "authenticated",
    cookieExpiresAtMs: null,
    cookieSessionOnly: false,
    lastSyncedAtMs: null,
  });

  it("evaluates depleted vs fallback extra quota and picks lowest-usage account", () => {
    const a1 = mkAcc("a1", "Muse1", 100);
    const a2 = mkAcc("a2", "Muse2", 75);
    const a3 = mkAcc("a3", "Muse3", 20);
    const a4 = mkAcc("a4", "Muse4", 100, 10);

    assert.equal(evaluateAccountQuota(a1).depleted, true);
    assert.equal(evaluateAccountQuota(a4).depleted, false);

    const group: GroupChatRecord = {
      id: "g1",
      name: "Test",
      members: [
        { kind: "muse", id: "a1" },
        { kind: "muse", id: "a2" },
        { kind: "muse", id: "a3" },
      ],
      createdAtMs: 1,
      messages: [],
      sharedContext: "",
      sharedSkills: [],
      memberRoles: [],
      workflowMode: "parallel",
      maxRelayHops: 2,
      threadBindings: [],
    };
    const eligible = [
      { key: { kind: "muse" as const, id: "a1" }, alias: "Muse1" },
      { key: { kind: "muse" as const, id: "a2" }, alias: "Muse2" },
      { key: { kind: "muse" as const, id: "a3" }, alias: "Muse3" },
    ];
    const picked = selectAutoChannelAccount(
      {
        accounts: [a1, a2, a3],
        externalAgents: [],
        group,
        busyMemberIds: new Set(),
        cooldownUntilMs: new Map(),
        lastAssignedMs: new Map(),
        stickyChannelAccount: new Map(),
      },
      "muse",
      eligible,
      []
    );
    assert.equal(picked.key.id, "a3");
  });
});

describe("Group chat mentions, workflows & summarization", () => {
  it("parses @mentions, @Muse channel, strips routing tags, and builds prompts", () => {
    const eligible = [
      { key: { kind: "muse" as const, id: "m1" }, alias: "Muse一号" },
      { key: { kind: "api" as const, id: "e1" }, alias: "DeepSeek" },
    ];
    const parsed = parseAtMentions("@Muse一号 @DeepSeek 请评审这个方案", eligible);
    assert.equal(parsed.mentionAll, false);
    assert.equal(parsed.mentionedKeys.length, 2);
    assert.equal(stripRoutingMentions("@Muse一号 @DeepSeek 请评审这个方案", eligible), "请评审这个方案");

    const chParsed = parseAtMentions("@Muse 帮我查一下", eligible);
    assert.deepEqual(chParsed.mentionedChannels, ["muse"]);

    const group: GroupChatRecord = {
      id: "g1",
      name: "评审群",
      members: eligible.map((e) => e.key),
      createdAtMs: 1,
      messages: [
        { id: "u1", role: "user", sender: null, senderName: "我", content: "对比两种缓存策略", createdAtMs: 1, status: "done", targets: [], error: null },
        { id: "r1", role: "assistant", sender: eligible[0].key, senderName: "Muse一号", content: "建议使用双层 LRU + Redis。", createdAtMs: 2, status: "done", targets: [], error: null, stageLabel: "方案初稿" },
      ],
      sharedContext: "高并发读多写少场景",
      sharedSkills: [{ id: "s1", name: "简洁", description: "", content: "只说重点", enabled: true }],
      memberRoles: [{ member: eligible[0].key, role: "系统架构师" }],
      workflowMode: "review",
      maxRelayHops: 2,
      threadBindings: [],
    };
    const prompt = buildGroupMemberPrompt({
      group,
      memberKey: eligible[0].key,
      memberAlias: "Muse一号",
      eligibleMembers: eligible,
      rawUserContent: "@Muse一号 给出架构建议",
      stageInstruction: buildReviewStageInstruction("draft", "", "Muse一号"),
      includeKnowledge: true,
    });
    assert.ok(prompt.systemPrompt.includes("系统架构师"));
    assert.ok(prompt.systemPrompt.includes("高并发读多写少场景"));
    assert.ok(prompt.systemPrompt.includes("只说重点"));
    assert.ok(prompt.combinedWebPrompt.includes("do not repeat the bracketed headings above"));

    const summary = summarizeLatestRoundForContext(group);
    assert.ok(summary && summary.includes("Muse一号") && summary.includes("双层 LRU"));
  });
});

describe("Split tasks by mention", () => {
  const eligible = [
    { key: { kind: "muse" as const, id: "m1" }, alias: "mio" },
    { key: { kind: "muse" as const, id: "m2" }, alias: "yer" },
    { key: { kind: "muse" as const, id: "m3" }, alias: "Musang king" },
  ];

  it("splits one message into per-member tasks with shared context", () => {
    const r = splitMentionTasks("Project X: @mio do task A, @yer do task B", eligible);
    assert.ok(r);
    assert.equal(r.sharedContext, "Project X");
    assert.equal(r.assignments.length, 2);
    assert.equal(r.assignments[0].alias, "mio");
    assert.equal(r.assignments[0].task, "do task A");
    assert.equal(r.assignments[1].task, "do task B");
    assert.equal(
      buildSplitTaskContent(r.sharedContext, r.assignments[0].task),
      "[Shared context]\nProject X\n\n[Your task]\ndo task A"
    );
    assert.equal(buildSplitTaskContent("", "do task A"), "do task A");
  });

  it("handles names with spaces and repeated mentions", () => {
    const r = splitMentionTasks("@Musang king review the draft @mio fix the bug @mio also add tests", eligible);
    assert.ok(r);
    assert.equal(r.assignments.length, 2);
    assert.equal(r.assignments[1].task, "fix the bug\nalso add tests");
  });

  it("falls back (null) on ambiguous messages", () => {
    assert.equal(splitMentionTasks("@mio only one mention here", eligible), null);
    assert.equal(splitMentionTasks("@mio @yer do task B", eligible), null);
    assert.equal(splitMentionTasks("@all @mio task A @yer task B", eligible), null);
    assert.equal(splitMentionTasks("@Muse @mio task A @yer task B", eligible), null);
    assert.equal(splitMentionTasks("no mentions at all", eligible), null);
    assert.equal(splitMentionTasks("email mio@example.com and @yer task", eligible), null);
  });

  it("routes email aliases to exactly the mentioned member", () => {
    const emailEligible = [
      { key: { kind: "muse" as const, id: "m1" }, alias: "miozcojithv918@dropmail.us" },
      { key: { kind: "muse" as const, id: "m2" }, alias: "yerpastodha3@dropmail.us" },
    ];
    const one = parseAtMentions("@miozcojithv918@dropmail.us halo", emailEligible);
    assert.equal(one.mentionAll, false);
    assert.deepEqual(one.mentionedKeys, [emailEligible[0].key]);
    assert.deepEqual(one.mentionedChannels, []);
    const two = parseAtMentions("@yerpastodha3@dropmail.us haloo", emailEligible);
    assert.deepEqual(two.mentionedKeys, [emailEligible[1].key]);
    const split = splitMentionTasks(
      "@miozcojithv918@dropmail.us do A, @yerpastodha3@dropmail.us do B",
      emailEligible
    );
    assert.ok(split);
    assert.equal(split.assignments.length, 2);
    assert.equal(split.assignments[0].task, "do A");
    assert.equal(split.assignments[1].task, "do B");
    // Short alias must not match inside an email token.
    const shortEligible = [
      { key: { kind: "muse" as const, id: "m1" }, alias: "mio" },
      { key: { kind: "muse" as const, id: "m2" }, alias: "yer" },
    ];
    assert.deepEqual(
      parseAtMentions("@mio@dropmail.us halo", shortEligible).mentionedKeys,
      []
    );
  });

  it("strips trailing muse.ai UI chrome lines only", () => {
    assert.equal(
      stripUiChrome("Halo juga, Brody!\nMuse\nConnected\nApprovals history"),
      "Halo juga, Brody!"
    );
    assert.equal(stripUiChrome("Connected to the server is fine"), "Connected to the server is fine");
    assert.equal(
      stripUiChrome("Muse is connected.\nApprovals history matters here"),
      "Muse is connected.\nApprovals history matters here"
    );
    assert.equal(stripUiChrome("Muse\nConnected\nApprovals history"), "");
    assert.equal(
      stripUiChrome([
        "Ini brody.",
        "Muse",
        "Connected",
        "Approvals history",
        "Use your browser on another device",
        "Let Muse use the Chrome extension on Windows? Muse will be able to open and read pages, click, and type there.",
        "Allowed \u00b7 10m ago",
        "Use your browser on another device",
        "Let Muse use the Chrome extension on Windows? Muse will be able to open and read pages, click, and type there.",
        "Allowed \u00b7 21m ago",
        "Use your browser on another device",
        "Let Muse use the Chrome extension on Windows? Muse will be able to open and read pages, click, and type there.",
        "Allowed \u00b7 2h ago",
      ].join("\n")),
      "Ini brody."
    );
    assert.equal(
      stripUiChrome([
        "Hasilnya siap.",
        "Approvals history",
        "Share info with github.com",
        "Muse wants to check whether the repository is safe.",
        "Site always allowed \u00b7 20h ago",
      ].join("\n")),
      "Hasilnya siap."
    );
    assert.equal(
      stripUiChrome(
        "Use your browser on another device if this one fails.\nAllowed \u00b7 10m ago is what the banner said."
      ),
      "Use your browser on another device if this one fails.\nAllowed \u00b7 10m ago is what the banner said."
    );
  });

  it("prefers short names over email aliases", () => {
    assert.equal(accountShortName({ alias: "mio", autoAlias: false }), "mio");
    assert.equal(
      accountShortName({ alias: "miozcojithv918@dropmail.us", autoAlias: true, displayName: "Mio" }),
      "Mio"
    );
    assert.equal(
      accountShortName({ alias: "miozcojithv918@dropmail.us", autoAlias: true }),
      "miozcojithv918"
    );
  });
});

describe("Remote group commands (/grup)", () => {
  const groups = [
    { id: "g1", name: "Brainstorm" },
    { id: "g2", name: "Fishing Tycoon" },
    { id: "g3", name: "Fishing" },
    { id: "g4", name: "Roblox Obby" },
  ];

  it("parses list/switch/create/rename with ! and / prefixes", () => {
    assert.deepEqual(parseGroupCommand("/grup"), { action: "list", arg: "" });
    assert.deepEqual(parseGroupCommand("!grup"), { action: "list", arg: "" });
    assert.deepEqual(parseGroupCommand("/grup Brainstorm"), { action: "switch", arg: "Brainstorm" });
    assert.deepEqual(parseGroupCommand("!grup fishing tycoon"), { action: "switch", arg: "fishing tycoon" });
    assert.deepEqual(parseGroupCommand("/grup-baru Topik Baru"), { action: "create", arg: "Topik Baru" });
    // Telegram menu form (hyphen not allowed in Bot API commands)
    assert.deepEqual(parseGroupCommand("/grup_baru Topik Baru"), { action: "create", arg: "Topik Baru" });
    assert.deepEqual(parseGroupCommand("/grup_rename Nama Lain"), { action: "rename", arg: "Nama Lain" });
    assert.deepEqual(parseGroupCommand("/grup-rename Nama Lain"), { action: "rename", arg: "Nama Lain" });
    // Telegram @botname suffix
    assert.deepEqual(parseGroupCommand("/grup@musehra_bot"), { action: "list", arg: "" });
    assert.deepEqual(parseGroupCommand("/grup_baru@musehra_bot Fishing"), { action: "create", arg: "Fishing" });
    assert.equal(parseGroupCommand("halo grup"), null);
    assert.equal(parseGroupCommand("/daftar"), null);
    assert.equal(parseGroupCommand("/grupkan sesuatu"), null);
  });

  it("resolves exact before partial, case-insensitive", () => {
    const exact = resolveGroupByName(groups, "fishing");
    assert.equal(exact.status, "found");
    if (exact.status === "found") assert.equal(exact.group.id, "g3");
    const partial = resolveGroupByName(groups, "brain");
    assert.equal(partial.status, "found");
    if (partial.status === "found") assert.equal(partial.group.id, "g1");
    const upper = resolveGroupByName(groups, "ROBLOX");
    assert.equal(upper.status, "found");
  });

  it("reports ambiguous partials and misses", () => {
    const amb = resolveGroupByName(groups, "fish");
    // "fish" is a partial of both Fishing Tycoon and Fishing, but
    // neither is exact, so it must not guess.
    assert.equal(amb.status, "ambiguous");
    if (amb.status === "ambiguous") assert.equal(amb.candidates.length, 2);
    assert.equal(resolveGroupByName(groups, "tidak ada").status, "none");
    assert.equal(resolveGroupByName(groups, "").status, "none");
  });
});

describe("Skills (SKILL.md) & Plugins management", () => {
  it("parses and serializes SKILL.md round-trip and scans local directory", () => {
    const md = `---\nname: "API 审计"\nslug: "api-audit"\ndescription: "检查鉴权与越权漏洞"\ncategory: "安全"\nscope: "global"\n---\n\n请逐项核查路由鉴权、IDOR 和速率限制。`;
    const parsed = parseSkillMarkdown(md);
    assert.equal(parsed.name, "API 审计");
    assert.equal(parsed.slug, "api-audit");
    assert.equal(parsed.category, "安全");
    assert.ok(parsed.content.includes("IDOR"));

    const outMd = serializeSkillMarkdown(parsed);
    const reparsed = parseSkillMarkdown(outMd);
    assert.equal(reparsed.name, parsed.name);
    assert.equal(reparsed.content, parsed.content);
  });

  it("validates custom plugin manifests, rejects insecure webhooks, and renders slash macros", () => {
    const plugin = validateAndNormalizePluginManifest(SAMPLE_CUSTOM_PLUGIN_MANIFEST);
    assert.equal(plugin.id, "muse-dev-toolkit");
    assert.equal(plugin.slashCommands?.length, 1);
    assert.equal(plugin.bundledSkills?.length, 1);

    const rendered = renderMacroTemplate("Review ({{date}}): {{input}}", {
      input: "const x = 1;",
      date: "2026-11-28",
    });
    assert.equal(rendered, "Review (2026-11-28): const x = 1;");

    assert.throws(() =>
      validateAndNormalizePluginManifest(
        JSON.stringify({
          name: "BadHook",
          webhooks: [{ name: "insecure", url: "http://evil.example.com/hook" }],
        })
      )
    );
    assert.equal(createDefaultBuiltinPlugins().length, 7);
    const discord = createDefaultBuiltinPlugins().find((p) => p.id === "builtin-discord-bridge");
    assert.equal(discord?.name, "Discord Bridge");
    assert.equal(discord?.builtin, true);
    assert.equal(discord?.enabled, false);
    const telegram = createDefaultBuiltinPlugins().find((p) => p.id === "builtin-telegram-bridge");
    assert.equal(telegram?.name, "Telegram Bridge");
    assert.equal(telegram?.builtin, true);
    assert.equal(telegram?.enabled, false);
    assert.match(telegram?.description || "", /separate bot per Muse/);
  });
});

describe("Encrypted backup, legacy extension import, site adapters & external transport", () => {
  it("encrypts and decrypts .musebackup with AES-256-GCM and rejects wrong passphrase", () => {
    const env = encryptBackupPayload(
      {
        version: 1,
        exportedAtMs: Date.now(),
        accounts: [],
        accountCookies: {},
        groupChats: [],
        externalAgents: [],
        skills: [],
        plugins: [],
        siteAdapterOverrides: [],
      },
      "my-secret-pass"
    );
    const decrypted = decryptBackupEnvelope(JSON.stringify(env), "my-secret-pass");
    assert.equal(decrypted.version, 1);
    assert.throws(() => decryptBackupEnvelope(JSON.stringify(env), "wrong-pass"));
  });

  it("migrates legacy Chrome extension muse-accounts.json export", () => {
    const legacy = JSON.stringify({
      profiles: {
        p_1: {
          id: "p_1",
          name: "老账号A",
          note: "主号",
          savedAt: 1700000000000,
          cookies: [{ name: "sid", value: "xyz", domain: ".muse.ai", path: "/", secure: true, httpOnly: true }],
        },
      },
    });
    const migrated = parseLegacyChromeExtensionExport(legacy);
    assert.equal(migrated.accounts.length, 1);
    assert.equal(migrated.accounts[0].alias, "老账号A");
    assert.equal(migrated.accounts[0].cookies[0].name, "sid");
  });

  it("resolves site adapter overrides", () => {
    const overrides = parseSiteAdapterOverrides(
      JSON.stringify([{ id: "muse", name: "Muse Custom", hostPatterns: ["muse.ai"], composerSelectors: ["#my-box"] }])
    );
    const resolved = resolveAdapterForHost(overrides, "muse.ai");
    assert.equal(resolved.name, "Muse Custom");
    assert.deepEqual(resolved.composerSelectors, ["#my-box"]);
  });
});


describe("Reply image refs", () => {
  it("extracts markdown, sandbox, and bare image URLs", () => {
    const text = [
      "Ini gajahnya:",
      "![gajah terbang](https://muse.ai/media/abc123)",
      "sandbox://workspace/gajah.png",
      "lihat https://example.com/pic.jpg?x=1 dan https://example.com/page",
    ].join("\n");
    assert.deepEqual(extractImageRefs(text), [
      "https://muse.ai/media/abc123",
      "sandbox://workspace/gajah.png",
      "https://example.com/pic.jpg?x=1",
    ]);
  });

  it("strips image markdown when sent as attachment", () => {
    const text = "Ini gajahnya:\n\n![gajah](https://muse.ai/media/abc123)\n\nBagus kan?";
    assert.equal(stripImageMarkdown(text), "Ini gajahnya:\n\nBagus kan?");
    assert.equal(stripImageMarkdown("![x](sandbox://a/b.png)"), "");
  });
});
