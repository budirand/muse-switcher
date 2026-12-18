import type {
  PluginRecord,
  PluginSlashCommand,
  PluginWebhookAction,
  SkillRecord,
  SkillScope,
} from "./types";

function shortRandHex(len = 6): string {
  return Math.random().toString(16).slice(2, 2 + len).padEnd(len, "0");
}

export function slugifySkillName(name: string): string {
  const cleaned = name
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9\u4e00-\u9fa5_-]+/g, "-")
    .replace(/^-+|-+$/g, "");
  return cleaned.slice(0, 32) || "skill";
}

export const BUILTIN_SKILL_PRESETS: Array<{
  id: string;
  name: string;
  slug: string;
  description: string;
  category: string;
  scope: SkillScope;
  content: string;
}> = [
  {
    id: "preset-concise-zh",
    name: "Ultra-Concise Chinese",
    slug: "concise",
    description: "Keep replies to conclusions and key points only — no greetings or preamble.",
    category: "General",
    scope: "global",
    content: "Always reply in Simplified Chinese; give conclusions, key reasons, and actionable plans directly, with no pleasantries or redundant preamble.",
  },
  {
    id: "preset-arch-review",
    name: "Architecture & Risk Review",
    slug: "arch-review",
    description: "Review from four angles: stability, edge cases, security, and performance.",
    category: "Engineering",
    scope: "global",
    content:
      "When analysing a technical proposal, prioritise edge cases, concurrency races, permission security, and resource usage; state trade-offs, potential risks, and actionable fixes clearly.",
  },
  {
    id: "preset-fact-check",
    name: "Cross-Check Facts",
    slug: "fact-check",
    description: "Point out flaws in earlier messages or premises first, then add new conclusions.",
    category: "Review",
    scope: "group_chat",
    content:
      "If the shared context or earlier members' messages contain factual errors, logical contradictions, flawed assumptions, or omissions, point them out and correct them one by one before giving your additional assessment.",
  },
  {
    id: "preset-deep-research",
    name: "In-Depth Research Report",
    slug: "research",
    description: "Structured output: background, multi-dimension comparison table, key conclusions, and sources.",
    category: "Research",
    scope: "global",
    content:
      "Answer as a structured research report: 1) Key conclusions summary (max 3); 2) Comparison table across key dimensions; 3) Risks and blind spots; 4) Recommended next steps.",
  },
  {
    id: "preset-code-refactor",
    name: "Code Refactoring Expert",
    slug: "refactor",
    description: "Focus on readability, modularity, type safety, and minimal changes.",
    category: "Engineering",
    scope: "muse_chat",
    content:
      "When reviewing or refactoring code, follow the minimal-change principle: prioritise removing hidden bugs, edge-case flaws, and duplicated logic; keep interfaces backward compatible, and include notes on key changes and testing suggestions.",
  },
];

export function createDefaultBuiltinPlugins(nowMs = Date.now()): PluginRecord[] {
  return [
    {
      id: "builtin-auto-approve",
      name: "Auto-Approve Tool Permissions",
      version: "1.0.0",
      description:
        "Per-account opt-in (off by default): choose Filtered or Full in an account's settings and only that account auto-clicks one-time tool “Allow” buttons. Filtered keeps payment, sending mail/messages to people, pure deletes, passwords and anything ambiguous manual; Full allows every standard one-time Allow card. “Always allow” is never clicked in either mode. This plugin toggle does not enable it; it only carries the cooldown / extra danger-word config.",
      author: "Muse Switcher",
      builtin: true,
      enabled: false,
      category: "automation",
      config: {
        preferSingleAllow: true,
        cooldownMs: 4000,
        extraDangerKeywords: "",
      },
      updatedAtMs: nowMs,
    },
    {
      id: "builtin-quick-skill-palette",
      name: "In-Page Skill Shortcuts (/slash)",
      version: "1.0.0",
      description:
        "Type / in the Muse composer to trigger global Skill and plugin shortcut completions, expand a skill template with one click, and inject quickly from the top-right corner.",
      author: "Muse Switcher",
      builtin: true,
      enabled: true,
      category: "prompt",
      config: {
        triggerPrefix: "/",
        showFloatingHint: true,
      },
      slashCommands: [
        {
          command: "summary",
          title: "Summarise Key Points",
          description: "Distil the current content into 3–5 key conclusions",
          template: "Distil the following content into 3–5 key conclusions and list any action items:\n\n{{input}}",
        },
        {
          command: "translate",
          title: "Chinese–English Translation",
          description: "Auto-detect the language and provide a natural, fluent translation",
          template: "Translate the following content naturally and fluently (Chinese to English; other languages to Simplified Chinese), keeping terminology accurate:\n\n{{input}}",
        },
      ],
      updatedAtMs: nowMs,
    },
    {
      id: "builtin-conversation-exporter",
      name: "Export Muse Chats to Markdown",
      version: "1.0.0",
      description: "Extract the full message history of the current Muse conversation in one click and export it as a structured Markdown file or copy it to the clipboard.",
      author: "Muse Switcher",
      builtin: true,
      enabled: true,
      category: "automation",
      config: {
        includeTimestamp: true,
        includeUrlHeader: true,
      },
      updatedAtMs: nowMs,
    },
    {
      id: "builtin-custom-theme-css",
      name: "Muse Page Layout & Style Enhancements",
      version: "1.0.0",
      description: "Safely inject custom CSS into the Muse page (e.g. wide chat, compact layout, hiding redundant banners).",
      author: "Muse Switcher",
      builtin: true,
      enabled: false,
      category: "ui",
      config: {
        wideChat: true,
        maxWidthPx: 1080,
      },
      customCss:
        "/* Muse wide reading enhancer */\nmain [class*='max-w-'] { max-width: 1080px !important; }",
      updatedAtMs: nowMs,
    },
    {
      id: "builtin-quota-keepalive",
      name: "Background Keep-Alive & Quota Auto-Check",
      version: "1.0.0",
      description: "Periodically check the session validity and subscription/extra quota of signed-in Muse accounts, with same-proxy isolation to avoid rate limiting.",
      author: "Muse Switcher",
      builtin: true,
      enabled: true,
      category: "automation",
      config: {
        intervalMins: 15,
        isolateSameProxy: true,
      },
      updatedAtMs: nowMs,
    },
    {
      id: "builtin-discord-bridge",
      name: "Discord Bridge",
      version: "1.0.0",
      description:
        "Connect a Discord channel to your Muse group chat. Mention members with @roles, split tasks per mention, stream replies via webhook, control with !commands, multi-channel and per-member bots.",
      author: "Muse Switcher",
      builtin: true,
      enabled: false,
      category: "connector",
      config: {},
      updatedAtMs: nowMs,
    },
    {
      id: "builtin-telegram-bridge",
      name: "Telegram Bridge",
      version: "1.0.0",
      description:
        "Connect a Telegram bot to your Muse group chat. Mention members with @shortname, split tasks per mention, stream replies, control with !commands, optional separate bot per Muse for real @username mentions. Only your configured chat ID is accepted.",
      author: "Muse Switcher",
      builtin: true,
      enabled: false,
      category: "connector",
      config: {},
      updatedAtMs: nowMs,
    },
  ];
}

export function ensureBuiltinPlugins(existing: PluginRecord[]): PluginRecord[] {
  const defaults = createDefaultBuiltinPlugins();
  const byId = new Map(existing.map((p) => [p.id, p]));
  const result: PluginRecord[] = [];
  for (const def of defaults) {
    const prev = byId.get(def.id);
    if (prev) {
      result.push({
        ...def,
        ...prev,
        // Refresh built-in name/description so legacy localized
        // strings are replaced with the current English text.
        name: def.name,
        description: def.description,
        version: def.version,
        author: def.author,
        category: def.category,
        builtin: true,
        config: { ...def.config, ...(prev.config || {}) },
      });
      byId.delete(def.id);
    } else {
      result.push(def);
    }
  }
  for (const custom of byId.values()) {
    if (!custom.builtin) {
      result.push(custom);
    }
  }
  return result;
}

/**
 * Parses a standard SKILL.md document with optional YAML frontmatter:
 * ---
 * name: Code Review
 * description: Review PRs carefully
 * slug: code-review
 * category: Engineering
 * scope: global
 * ---
 * # Instructions ...
 */
export function parseSkillMarkdown(
  raw: string,
  fallbackName = "Unnamed skill",
  sourcePath: string | null = null
): Omit<SkillRecord, "id" | "updatedAtMs"> {
  const text = raw.replace(/^\uFEFF/, "").trim();
  if (!text) {
    throw new Error("SKILL.md content is empty");
  }

  let frontmatter: Record<string, string> = {};
  let body = text;

  const fmMatch = text.match(/^---\r?\n([\s\S]*?)\r?\n---\r?\n?([\s\S]*)$/);
  if (fmMatch) {
    const yamlBlock = fmMatch[1];
    body = fmMatch[2].trim();
    for (const line of yamlBlock.split(/\r?\n/)) {
      const m = line.match(/^\s*([a-zA-Z0-9_-]+)\s*:\s*(.*)$/);
      if (!m) continue;
      const key = m[1].toLowerCase();
      let val = m[2].trim();
      if (
        (val.startsWith('"') && val.endsWith('"')) ||
        (val.startsWith("'") && val.endsWith("'"))
      ) {
        val = val.slice(1, -1);
      }
      frontmatter[key] = val;
    }
  }

  let name = (frontmatter.name || "").trim();
  if (!name) {
    const h1 = body.match(/^#\s+(.+)$/m);
    name = h1 ? h1[1].trim() : fallbackName;
  }
  name = name.slice(0, 48);

  const description = (frontmatter.description || "").trim().slice(0, 160);
  const category = (frontmatter.category || "Custom").trim().slice(0, 24);
  const rawScope = (frontmatter.scope || "global").trim().toLowerCase();
  const scope: SkillScope =
    rawScope === "muse_chat" || rawScope === "group_chat" ? rawScope : "global";
  const slug = slugifySkillName(frontmatter.slug || name);
  const content = body.slice(0, 6000);
  if (!content) {
    throw new Error(`Skill "${name}" is missing its instruction body`);
  }

  return {
    name,
    slug,
    description,
    category,
    content,
    enabled: frontmatter.enabled !== "false",
    scope,
    sourcePath,
    pluginId: null,
  };
}

export function serializeSkillMarkdown(skill: Pick<SkillRecord, "name" | "slug" | "description" | "category" | "scope" | "enabled" | "content">): string {
  const esc = (s: string) => s.replace(/\r?\n/g, " ").replace(/"/g, '\\"');
  return [
    "---",
    `name: "${esc(skill.name)}"`,
    `slug: "${esc(skill.slug)}"`,
    `description: "${esc(skill.description)}"`,
    `category: "${esc(skill.category)}"`,
    `scope: "${skill.scope}"`,
    `enabled: ${skill.enabled ? "true" : "false"}`,
    "---",
    "",
    skill.content.trim(),
    "",
  ].join("\n");
}

export function renderMacroTemplate(
  template: string,
  vars: {
    input?: string;
    selection?: string;
    url?: string;
    account?: string;
    date?: string;
  }
): string {
  const nowDate = vars.date || new Date().toISOString().slice(0, 10);
  return template
    .replace(/\{\{\s*input\s*\}\}/gi, vars.input ?? "")
    .replace(/\{\{\s*selection\s*\}\}/gi, vars.selection ?? "")
    .replace(/\{\{\s*url\s*\}\}/gi, vars.url ?? "")
    .replace(/\{\{\s*account\s*\}\}/gi, vars.account ?? "")
    .replace(/\{\{\s*date\s*\}\}/gi, nowDate);
}

export function validateAndNormalizePluginManifest(rawJson: string): PluginRecord {
  let parsed: unknown;
  try {
    parsed = JSON.parse(rawJson.trim());
  } catch (err) {
    throw new Error(`Invalid plugin JSON syntax: ${err instanceof Error ? err.message : String(err)}`);
  }
  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
    throw new Error("Plugin manifest must be a JSON object");
  }
  const obj = parsed as Record<string, unknown>;
  const name = typeof obj.name === "string" ? obj.name.trim().slice(0, 48) : "";
  if (!name) throw new Error("Plugin is missing a valid name field");

  const rawId = typeof obj.id === "string" ? obj.id.trim() : "";
  const id =
    rawId && !rawId.startsWith("builtin-")
      ? rawId.replace(/[^a-zA-Z0-9._-]/g, "-").slice(0, 48)
      : `plugin-${slugifySkillName(name)}-${shortRandHex(6)}`;

  const version = typeof obj.version === "string" && obj.version.trim() ? obj.version.trim().slice(0, 24) : "1.0.0";
  const description = typeof obj.description === "string" ? obj.description.trim().slice(0, 240) : "";
  const author = typeof obj.author === "string" && obj.author.trim() ? obj.author.trim().slice(0, 48) : "Custom";

  const rawCat = typeof obj.category === "string" ? obj.category.trim().toLowerCase() : "bundle";
  const category: PluginRecord["category"] =
    rawCat === "automation" || rawCat === "ui" || rawCat === "prompt" || rawCat === "connector"
      ? rawCat
      : "bundle";

  const customCss =
    typeof obj.customCss === "string" && obj.customCss.trim()
      ? obj.customCss.slice(0, 20_000)
      : undefined;

  const slashCommands: PluginSlashCommand[] = [];
  if (Array.isArray(obj.slashCommands)) {
    for (const item of obj.slashCommands) {
      if (!item || typeof item !== "object") continue;
      const sc = item as Record<string, unknown>;
      const command = String(sc.command ?? "")
        .trim()
        .replace(/^\/+/, "")
        .replace(/\s+/g, "-")
        .slice(0, 32);
      const template = String(sc.template ?? "").trim().slice(0, 4000);
      if (!command || !template) continue;
      slashCommands.push({
        command,
        title: String(sc.title ?? command).trim().slice(0, 48),
        description: String(sc.description ?? "").trim().slice(0, 120),
        template,
      });
    }
  }

  const webhooks: PluginWebhookAction[] = [];
  if (Array.isArray(obj.webhooks)) {
    for (const item of obj.webhooks) {
      if (!item || typeof item !== "object") continue;
      const wh = item as Record<string, unknown>;
      const wName = String(wh.name ?? "").trim().slice(0, 48);
      const wUrl = String(wh.url ?? "").trim();
      if (!wName || !wUrl) continue;
      let parsedUrl: URL;
      try {
        parsedUrl = new URL(wUrl);
      } catch {
        throw new Error(`Invalid URL format for webhook "${wName}"`);
      }
      const isLocalHttp =
        parsedUrl.protocol === "http:" &&
        ["localhost", "127.0.0.1", "::1", "[::1]"].includes(parsedUrl.hostname.toLowerCase());
      if (parsedUrl.protocol !== "https:" && !isLocalHttp) {
        throw new Error(`Webhook "${wName}" only allows https:// or local http://localhost`);
      }
      const method = String(wh.method ?? "POST").toUpperCase() === "GET" ? "GET" : "POST";
      const insertRaw = String(wh.insertMode ?? "append_composer");
      const insertMode: PluginWebhookAction["insertMode"] =
        insertRaw === "copy" || insertRaw === "notify" ? insertRaw : "append_composer";
      const headers: Record<string, string> = {};
      if (wh.headers && typeof wh.headers === "object" && !Array.isArray(wh.headers)) {
        for (const [k, v] of Object.entries(wh.headers as Record<string, unknown>)) {
          if (k.trim() && typeof v === "string") headers[k.trim()] = v;
        }
      }
      webhooks.push({
        id:
          typeof wh.id === "string" && wh.id.trim()
            ? wh.id.trim().slice(0, 48)
            : `wh-${shortRandHex(8)}`,
        name: wName,
        description: String(wh.description ?? "").trim().slice(0, 120),
        url: parsedUrl.toString(),
        method,
        headers,
        bodyTemplate:
          typeof wh.bodyTemplate === "string"
            ? wh.bodyTemplate.slice(0, 4000)
            : '{"input": "{{input}}", "account": "{{account}}"}',
        insertMode,
      });
    }
  }

  const bundledSkills: PluginRecord["bundledSkills"] = [];
  if (Array.isArray(obj.bundledSkills)) {
    for (const item of obj.bundledSkills) {
      if (!item || typeof item !== "object") continue;
      const sk = item as Record<string, unknown>;
      const sName = String(sk.name ?? "").trim().slice(0, 48);
      const sContent = String(sk.content ?? "").trim().slice(0, 6000);
      if (!sName || !sContent) continue;
      bundledSkills.push({
        name: sName,
        slug: typeof sk.slug === "string" && sk.slug.trim() ? slugifySkillName(sk.slug) : slugifySkillName(sName),
        description: String(sk.description ?? "").trim().slice(0, 160),
        category: typeof sk.category === "string" && sk.category.trim() ? sk.category.trim().slice(0, 24) : name,
        content: sContent,
      });
    }
  }

  if (!customCss && slashCommands.length === 0 && webhooks.length === 0 && bundledSkills.length === 0) {
    throw new Error("A custom plugin must include at least one of customCss, slashCommands, webhooks, or bundledSkills");
  }

  return {
    id,
    name,
    version,
    description,
    author,
    builtin: false,
    enabled: obj.enabled !== false,
    category,
    config:
      obj.config && typeof obj.config === "object" && !Array.isArray(obj.config)
        ? (obj.config as Record<string, unknown>)
        : {},
    customCss,
    slashCommands: slashCommands.length > 0 ? slashCommands : undefined,
    webhooks: webhooks.length > 0 ? webhooks : undefined,
    bundledSkills: bundledSkills.length > 0 ? bundledSkills : undefined,
    updatedAtMs: Date.now(),
  };
}

export const SAMPLE_CUSTOM_PLUGIN_MANIFEST = JSON.stringify(
  {
    id: "muse-dev-toolkit",
    name: "Muse Developer Productivity Kit",
    version: "1.0.0",
    author: "Community",
    category: "bundle",
    description: "Includes a code-review slash command, compact-reading CSS, and a PR review skill pack.",
    customCss: "/* More compact chat line height */\nmain p { line-height: 1.62; }",
    slashCommands: [
      {
        command: "pr-review",
        title: "Review PR Changes",
        description: "Output code review feedback by severity",
        template:
          "Review the following code changes, categorised as [Blocking issues / Potential risks / Style suggestions], and provide fix code:\n\n{{input}}",
      },
    ],
    bundledSkills: [
      {
        name: "Strict Type-Checking Mindset",
        slug: "strict-types",
        description: "Explicitly validate null values, error paths, and edge-case types when answering programming questions.",
        category: "Engineering",
        content: "When writing or analysing code, explicitly check null/undefined, async exceptions, and concurrency races — never omit error handling.",
      },
    ],
  },
  null,
  2
);
