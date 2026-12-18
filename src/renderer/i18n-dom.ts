/**
 * Comprehensive English / Bahasa Indonesia UI localization passes for
 * Muse Switcher. Ensures switching Language -> English or Bahasa Indonesia
 * translates the entire desktop shell (Settings, Sidebar, Subbar, Group
 * Chat, Skills/Plugins, Sync, Modals, Tooltips) while leaving user-authored
 * names, emails, and chat contents untouched. Chinese -> English below;
 * English -> Indonesian further down (applyDomI18nPass picks by language).
 */

const EXACT_PHRASES: Record<string, string> = {
  // Topbar & navigation tooltips
  "加密备份与 WebDAV 同步": "Encrypted Backup & WebDAV Sync",
  "偏好设置与检查更新": "Settings & Updates",
  "切换深浅色主题": "Toggle Light / Dark Theme",
  "折叠或展开侧边栏": "Toggle Sidebar",
  "后退": "Back",
  "前进": "Forward",
  "新建对话 / 回到 Muse 首页": "New Chat / Muse Home",
  "复制当前页面链接": "Copy Current URL",
  "刷新当前页面": "Reload Current Page",
  "打开 Muse Spaces": "Open Muse Spaces",
  "导出当前 Muse 对话为 Markdown": "Export Conversation as Markdown",
  "同步当前账号额度": "Sync Account Quota",
  "自动切换到剩余额度最充裕的账号": "Switch to Account with Most Quota",
  "提取当前对话上下文，切到额度最充裕账号继续聊": "Continue Conversation on Best-Quota Account",
  "最充裕号": "Best Quota",
  "额度将满 · 切充裕号": "Quota Low · Switch",
  "续聊": "Handoff",
  "导出": "Export",
  "额度": "Quota",
  "常用指令": "Quick Prompts",
  "管理": "Manage",
  "管理自定义常用指令": "Manage Quick Prompts",
  "快捷注入 Skill…": "Inject Skill…",

  // Sidebar & account cards
  "筛选账号 / 邮箱 / 标签…": "Filter accounts / email / tags…",
  "全部": "All",
  "配置": "Config",
  "配置账号": "Configure Account",
  "置顶账号": "Pin Account",
  "取消置顶": "Unpin Account",
  "复制 Cookie (Netscape)": "Copy Cookies (Netscape)",
  "打开 Meta 账户中心识别邮箱": "Open Meta Account Center",
  "清理容器并重新登录": "Clear Session & Re-login",
  "删除账号": "Delete Account",
  "独立代理": "Custom Proxy",
  "工作中": "Working",
  "待授权": "Needs Approval",
  "在线": "Warm",
  "同步中": "Syncing",
  "等待确认 / 批准 · 点击前往处理": "Awaiting approval · Click to open",
  "前往 →": "Open →",
  "提 Issue": "Report Issue",
  "喜欢请在 GitHub 点个 Star": "Star on GitHub",
  "需要更多功能？请提 Issue": "Feature request or bug? Open an Issue",
  "关闭提示": "Dismiss",
  "刷新全部账号额度": "Refresh All Account Quotas",
  "刷新列表": "Refresh",
  "免费版": "Free",
  "专业版": "Pro",
  "额外的使用额度": "Extra Usage",
  "基础已满": "Base Full",
  "未登录": "Signed Out",
  "待登录": "Not Signed In",
  "会话 Cookie": "Session",
  "有效期未知": "Unknown",
  "Cookie 已过期": "Expired",

  // Settings page
  "软件更新与自动升级": "Software Updates",
  "已是最新": "Up to Date",
  "从 GitHub Releases 检查新版本，并支持一键下载、自动替换与重启。":
    "Check GitHub Releases for new versions with one-click download and update.",
  "检查中…": "Checking…",
  "检查更新": "Check for Updates",
  "立即自动更新": "Update Now",
  "正在更新…": "Updating…",
  "启动时自动检查更新": "Check for Updates on Startup",
  "后台静默检测 GitHub Releases 新版本，有更新时在顶部栏轻提示。":
    "Silently check GitHub Releases on launch and show a subtle badge when an update is ready.",
  "常规与保活": "General & Memory",
  "工具权限自动审批（Muse 前台与后台保活账号）": "Auto-Approve Tool Permissions (Active & Warm Accounts)",
  "自动点击单次授权按钮（「允许一次」「允许」等），严格拦截删除、退出、支付、改密等高危操作。":
    "Automatically click one-time allow buttons while blocking destructive, sign-out, payment, and password actions.",
  "同网络最大预热账号数": "Max Warm Accounts on Same Network",
  "未单独配置代理的账号共用同一网络出口；默认最多预热 2 个最近使用的账号，兼顾秒切与账号安全。配置了独立代理的账号不受此上限限制。":
    "Accounts without dedicated proxies share one network exit. Default keeps at most 2 recent accounts warm; accounts with custom proxies are unaffected.",
  "仅当前 1 个（最稳妥）": "Active only (1 · Lowest RAM)",
  "最多 2 个（推荐）": "Up to 2 (Recommended)",
  "设为 0 表示仅手动刷新。": "Set to 0 for manual refresh only.",
  "Muse 站点选择器适配器覆盖（高级）": "Muse Site Selector Adapter Overrides (Advanced)",
  "当 muse.ai 前端 DOM 更新导致群聊无法定位输入框或回复区域时，可在此覆盖选择器配置（JSON 数组）。":
    "Override DOM selectors (JSON arrays) if muse.ai frontend updates break composer or reply detection in group chat.",
  "保存适配覆盖": "Save Overrides",
  "喜欢欢迎点个 Star 支持，有新需求或问题欢迎提交 Issue。":
    "Star on GitHub if you like Muse Switcher, or open an Issue for feedback & feature requests.",
  "开源仓库与反馈": "Open Source & Feedback",
  "数据目录：": "Data Dir:",
  "Skills 目录：": "Skills Dir:",
  "本地加密备份文件（.musebackup）": "Local Encrypted Backup (.musebackup)",
  "导入并增量合并": "Import & Merge",
  "WebDAV 端到端加密云同步": "WebDAV E2EE Cloud Sync",
  "加密上传": "Encrypt & Upload",
  "拉取合并": "Pull & Merge",
  "从旧版 Chrome 扩展迁移": "Migrate from Legacy Chrome Extension",
  "导入旧版扩展 JSON": "Import Legacy JSON",
  "登录或导入 Muse 账号": "Sign In or Import Muse Account",
  "迁移旧版扩展备份": "Migrate Legacy Backup",
  "反馈": "Feedback",
  "已保存": "Saved",
  "沉淀上下文": "Pin Context",
  "沉淀本轮": "Pin Round",
  "@Muse 自动选号": "@Muse Auto-Route",
  "发给 Muse": "Send to Muse",
  "挂到群聊": "Attach to Group",
  "技能": "Skills",
  "安装自定义插件": "Install Custom Plugin",
  "● 公网加密中继已连接": "● Public E2EE Relay Connected",
  "手机互联 · Muse Relay": "Mobile Relay · Muse Relay",
  "重新检查": "Recheck",
  "添加成员": "Add Member",
  "更新中": "Updating",
  "已删除 Muse 账号": "Muse account deleted",
  "已删除常用指令": "Quick prompt deleted",
  "已打开 Meta 账户中心（将自动同步真实登录邮箱）": "Opened Meta Account Center (email will sync automatically)",
  "已重置配对密钥，旧设备需重新扫码配对": "Pairing secret reset — re-scan QR on previously paired devices",
  "已沉淀到共享上下文": "Pinned to shared context",
  "Webhook 结果已复制": "Webhook result copied",
  "Webhook 结果已填入 Muse 输入框": "Webhook result inserted into composer",
  "已更新站点适配规则": "Site adapter overrides updated",
  "已恢复默认 Muse 站点适配规则": "Restored default Muse site adapter rules",
  "已同步当前账号额度、头像与状态": "Synced current account quota, avatar & status",
  "正在逐个同步所有账号的额度、邮箱与状态…": "Syncing quota, email & status across all accounts…",
  "已复制当前 Muse 页面链接": "Copied current Muse page URL",
  "已删除账号及其隔离数据目录": "Deleted account and its isolated data directory",
  "准备中…": "Preparing…",
  "正在同步额度…": "Syncing quota…",
  "已登录 · 正在同步邮箱与额度…": "Signed in · Syncing email & quota…",
  "已登录（点邮箱图标识别）": "Signed in (click mail icon to detect email)",
  "状态异常": "Error",
  "同步额度中…": "Syncing quota…",
  "点击切换": "Click to switch",
  "Muse Bot 工作中": "Muse Bot working",
  "等待授权确认": "Awaiting approval",
  "在资源管理器中显示": "Reveal in Explorer",
  "在访达中显示": "Reveal in Finder",
  "排队中…": "Queued…",
  "发送中…": "Sending…",
  "生成中…": "Generating…",
  "失败": "Failed",
  "正在等待回复…": "Waiting for reply…",
  "无说明": "No description",
  "仅手动 (0)": "Manual only (0)",
  "正在连接公网中继…": "Connecting to public relay…",
  "未填写中继地址": "Relay URL not configured",
  "已开启 · 点击关闭": "Running · Click to stop",
  "立即开启": "Enable Now",
  "检测中…": "Testing…",
  "测试中继": "Test Relay",
  "未知错误": "Unknown error",
  "已取消": "Cancelled",
  "正在自动更新…": "Auto-updating…",
  "网络连接中断，下载未完成": "Network interrupted; download incomplete",
  "重试自动更新": "Retry Auto-Update",
  "立即自动更新并重启": "Update & Restart Now",
  "账号设置与 Cookie 导入": "Account Settings & Cookie Import",
  "新增 Muse 账号": "Add Muse Account",
  "保存修改": "Save Changes",
  "创建并打开": "Create & Open",
  "编辑指令名称": "Edit Prompt Name",
  "新增指令名称": "New Prompt Name",
  "添加指令": "Add Prompt",
  "编辑群聊": "Edit Group Chat",
  "新建群聊": "New Group Chat",
  "-p 或 exec {prompt}": "-p or exec {prompt}",
  "编辑 Skill": "Edit Skill",
  "新建自定义 Skill": "New Custom Skill",
  "注入失败": "Injection failed",
  "请先选中并打开一个 Muse 账号": "Select and open a Muse account first",
  "端口范围需在 1024 ~ 65535 之间": "Port must be between 1024 and 65535",
  "请先输入中继地址": "Enter a relay URL first",
  "填好 Cloudflare Worker 地址后再点测试，或点下方排障助手粘贴部署日志。":
    "Enter your Cloudflare Worker URL first, or paste deploy logs below to diagnose.",
  "检测执行失败": "Connectivity check failed",
  "已复制修复命令到剪贴板": "Copied fix command to clipboard",
  "已复制局域网配对链接": "Copied LAN pairing URL",
  "已复制公网加密配对链接": "Copied public E2EE pairing URL",
  "正在测速…": "Testing latency…",
  "已添加外部 Agent": "External agent added",
  "已保存群聊知识与技能": "Group knowledge & skills saved",
  "已保存 Skill": "Skill saved",
  "标准一键部署命令如下：": "Standard one-line deploy command:",
  "检测到终端报错": "Terminal error detected",
  "未识别到具体错误或中继域名": "No specific error or relay URL detected",
  "部署目录或命令不对（误触发了静态网站检测）": "Wrong directory or command (triggered static Pages detection)",
  "Cloudflare 免费版需使用 SQLite Durable Object 迁移": "Cloudflare Free plan requires SQLite Durable Object migration",
  "Cloudflare 账号尚未开通 workers.dev 子域名": "Cloudflare workers.dev subdomain not enabled yet",
  "尚未登录 Cloudflare 账号或登录已过期": "Not logged in to Cloudflare or session expired",
  "当前目录缺少中继配置文件（wrangler.toml）": "Missing relay config (wrangler.toml) in current directory",
  "终端网络无法连接 Cloudflare 接口": "Terminal cannot reach Cloudflare API",
  "日志显示已部署成功！正在自动为你实测连通性…": "Deploy succeeded! Running live connectivity test…",
  "已识别到中继地址，正在自动实测是否可用…": "Relay URL detected — running live connectivity test…",

  // Empty states, onboarding & shortcuts
  "二维码生成失败": "Failed to generate QR code",
  "正在同步额度与状态…": "Syncing quota & status…",
  "待确认": "Pending",
  "秒切": "Instant",
  "暂无 Muse 账号。": "No Muse accounts yet.",
  "点击右上角「添加账号」开始使用。": 'Click "Add Account" in the top-right to get started.',
  "未找到匹配的账号。": "No matching accounts found.",
  "暂无群聊。": "No group chats yet.",
  "将多个 Muse 账号或外部 Agent 拉入同一群聊协作。":
    "Bring multiple Muse accounts and external agents into one collaborative group chat.",
  "群聊列表": "Group Chats",
  "可直接呼出 Skill 快捷补全。": "to trigger quick Skill autocomplete.",
  "在一个桌面里，": "In one desktop app,",
  "并行驾驭多个 Muse": "Command Multiple Muse Accounts",
  "告别浏览器反复扫码与 Cookie 串号。为每个 Meta Muse 账号分配独立 WebKit 容器、独立代理与额度探测，同时支持多号群聊与 SKILL.md 扩展。":
    "No more repeated logins or cookie mix-ups. Every Meta Muse account runs in its own isolated container with dedicated proxy, live quota tracking, multi-account group chat, and SKILL.md support.",
  "原生容器隔离": "Native Container Isolation",
  "每个账号独占独立 WKWebsiteDataStore、Cookie、代理与时区，无刷新秒切不串号。":
    "Dedicated storage, cookies, proxy, and timezone per account for instant switching.",
  "多号协同群聊": "Multi-Account Group Chat",
  "将多个 Muse 与外部 API/CLI 拉入同一群聊，支持并行讨论、评审流与按额度智能选号。":
    "Collaborate across Muse accounts and external API/CLI agents with parallel, review pipeline, and quota-aware routing.",
  "技能与插件工作流": "Skills & Plugins Workflow",
  "兼容标准 SKILL.md、页内 /slash 技能补全、工具权限自动审批与对话一键导出。":
    "SKILL.md library, in-page /slash completion, auto-approve permissions, and Markdown export.",
  "快捷键：": "Shortcuts:",
  "⌘1–9 切号": "⌘1–9 Switch",
  "⌘[ / ] 上下号": "⌘[ / ] Prev/Next",
  "⌘\\ 侧栏": "⌘\\ Sidebar",
  "⌘\\\\ 侧栏": "⌘\\ Sidebar",
  "Ctrl+1–9 切号": "Ctrl+1–9 Switch",
  "Ctrl+[ / ] 上下号": "Ctrl+[ / ] Prev/Next",
  "Ctrl+\\ 侧栏": "Ctrl+\\ Sidebar",
  "Ctrl+\\\\ 侧栏": "Ctrl+\\ Sidebar",

  // Group chat & skills & plugins
  "将多个独立隔离的 Muse 账号与 OpenAI 兼容 API / 本地 CLI Agent 拉入群聊，支持并行讨论、评审流水线、A2A 接力与按额度自动选号。":
    "Combine isolated Muse accounts with OpenAI-compatible API or local CLI agents for parallel discussions, review pipelines, A2A relay, and quota-aware routing.",
  "在下方输入问题，可点名特定成员、使用「@Muse 自动选号」按剩余额度智能路由，或直接发给全体成员。":
    "Ask below — mention specific members, use @Muse for quota-aware auto-routing, or send to everyone.",
  "协作模式": "Workflow",
  "并行": "Parallel",
  "评审流": "Review",
  "A2A接力": "A2A Relay",
  "接力上限": "Max Hops",
  "@全体成员": "@Everyone",
  "插件附带": "From Plugin",
  "内置预设：": "Built-in Presets:",
  "目录：": "Directory:",
  "没有匹配的技能。": "No matching skills.",
  "内置": "Built-in",
  "自定义": "Custom",

  // Sync & Backup
  "加密备份与云同步": "Encrypted Backup & Cloud Sync",
  "所有账号 Cookie、代理配置、群聊记录与 Skill/插件均采用本地 AES-256-GCM 端到端加密。":
    "All account cookies, proxies, group chats, skills, and plugins are encrypted locally with AES-256-GCM.",
  "口令仅在本地用于 PBKDF2-SHA256 密钥派生与加解密，绝不上传。导入采用增量合并，不会覆盖本地已有数据。":
    "Passphrase is used locally for PBKDF2-SHA256 key derivation and never uploaded. Imports merge incrementally.",
  "加密 / 解密口令（至少 4 位）": "Encryption / Decryption Passphrase (min 4 chars)",
  "兼容坚果云、Nextcloud、AList / OpenList、NAS 等标准 WebDAV 服务（公网强制 HTTPS，局域网支持 HTTP）。":
    "Compatible with Nextcloud, Jianguoyun, AList/OpenList, and NAS WebDAV (HTTPS required for public endpoints).",
  "WebDAV 目录地址": "WebDAV Directory URL",
  "用户名": "Username",
  "应用密码": "App Password",
  "同步文件名": "Sync Filename",
  "测试连接": "Test Connection",
  "选择旧版扩展导出的": "Select legacy extension export",
  "，一键迁移全部账号与登录态到独立桌面容器。": "to migrate all accounts and sessions in one click.",

  // Mobile Relay modal
  "未开启": "Off",
  "正在启动局域网服务…": "Starting LAN relay server…",
  "启用手机端远程连接": "Enable Mobile Remote Connection",
  "电脑保持开机时，手机浏览器扫码即可像 App 一样控制所有 Muse 账号与群聊":
    "Scan the QR code on your phone to control all desktop Muse accounts and group chats over E2EE.",
  "局域网 / Tailscale 直连": "LAN / Tailscale Direct",
  "公网加密中继 (4G/5G)": "Public E2EE Relay (4G/5G)",
  "手机相机扫码即用（可添加到主屏幕）": "Scan with phone camera (Add to Home Screen for PWA)",
  "复制配对链接": "Copy Pairing URL",
  "本机浏览器预览": "Preview in Browser",
  "点击上方「立即开启」后，将自动生成局域网 / Tailscale 扫码配对二维码。":
    'Enable the toggle above to generate a LAN / Tailscale pairing QR code.',
  "监听端口": "Listen Port",
  "应用端口": "Apply Port",
  "手机需与电脑在同一 Wi-Fi 或 Tailscale 虚拟局域网":
    "Phone and computer must be on the same Wi-Fi or Tailscale network",
  "Cloudflare Worker 中继地址（AES-256-GCM 端到端加密，服务器看不到明文）":
    "Cloudflare Worker Relay URL (AES-256-GCM E2EE; server never sees plaintext)",
  "保存并连接": "Save & Connect",
  "查看 1 分钟部署说明": "View 1-min Deploy Guide",
  "🔧 部署报错 / 不确定好没好？粘贴终端输出一键排障":
    "🔧 Deploy issue? Paste terminal output for instant diagnosis",
  "自动识别常见部署报错，或自动提取网址并实测连通性":
    "Automatically detects common deploy errors or extracts URL and tests connectivity",
  "立即诊断": "Diagnose",
  "原因：": "Cause:",
  "解决：": "Fix:",
  "复制命令": "Copy Command",
  "4G / 5G 外网端到端加密配对码": "4G / 5G Public E2EE Pairing QR",
  "加密密钥仅保存在二维码与本地设备中，中继服务器仅转发密文。":
    "Encryption keys stay only in the QR code and your devices; relay only forwards ciphertext.",
  "复制外网配对链接": "Copy Public Pairing URL",
  "填入你的 Cloudflare Worker 中继地址并开启服务后，这里会生成外网端到端加密配对二维码。":
    "Enter your Cloudflare Worker URL and enable relay to generate the public E2EE QR code.",
  "重置配对密钥": "Reset Pairing Secret",
  "完成": "Done",

  // Downloads & Update modals
  "当前没有下载记录": "No downloads yet",
  "下载管理 · 保存至「下载」文件夹": "Downloads · Saved to Downloads folder",
  "清空已完成": "Clear Finished",
  "打开下载文件夹": "Open Downloads Folder",
  "软件更新 · Muse Switcher": "Software Update · Muse Switcher",
  "⚠️ 自动更新失败（未重启）": "⚠️ Auto-update failed (not restarted)",
  "点击下方「重试自动更新」将自动启用兼容通道重试；若网络仍受限，可点「前往 GitHub」手动下载安装包覆盖安装。":
    'Click "Retry Update" below, or open GitHub Releases to download and install manually.',
  "前往 GitHub": "Open GitHub",
  "稍后再说": "Later",
  "知道了": "Got It",

  // Account, Quick Prompts, Group, Agent, Skill, Plugin modals
  "账号名称 / 备注名（留空则自动识别邮箱）": "Account Alias (leave blank to auto-detect email)",
  "登录关联邮箱（修改后自动锁定，不会被 Muse 内绑定的收发信邮箱覆盖）":
    "Login Email (locked once edited; won't be overwritten by in-app mail)",
  "备注说明（选填）": "Notes (optional)",
  "分组标签（选填，多个标签用逗号分隔）": "Tags (optional, comma-separated)",
  "独立代理（选填，支持 HTTP / SOCKS5，如 http://127.0.0.1:7890）":
    "Dedicated Proxy (optional, HTTP / SOCKS5, e.g. http://127.0.0.1:7890)",
  "自定义时区（选填，如 America/Los_Angeles、Asia/Shanghai）":
    "Custom Timezone (optional, e.g. America/Los_Angeles)",
  "导入 Cookie（可选，支持 JSON 数组 / Netscape cookies.txt / HTTP Cookie 请求头）":
    "Import Cookies (optional: JSON array / Netscape cookies.txt / HTTP Cookie header)",
  "提示：同时包含 .muse.ai 与 .meta.com Cookie 时，可自动识别真实邮箱。":
    "Tip: Include both .muse.ai and .meta.com cookies to auto-detect account email.",
  "管理常用 Prompt 快捷指令": "Manage Quick Prompts",
  "暂无常用指令，可在下方新增。": "No quick prompts yet. Add one below.",
  "指令内容（点击胶囊填入 Muse 输入框，Shift+点击直接发送）":
    "Prompt Content (click pill to insert, Shift+Click to send immediately)",
  "群聊名称": "Group Chat Name",
  "选择群成员（可多选 Muse 账号与外部 API/CLI Agent）":
    "Select Members (Muse accounts and external API/CLI agents)",
  "暂无可选账号或外部 Agent，请先添加。": "No accounts or external agents available yet.",
  "保存群聊": "Save Group Chat",
  "尚未添加外部 API 或 CLI Agent。": "No external API or CLI agents added yet.",
  "外部 API / 本地 CLI Agent 管理": "External API / Local CLI Agents",
  "快速填充：": "Quick Fill:",
  "Ollama 本地": "Ollama Local",
  "类型": "Type",
  "OpenAI 兼容 API": "OpenAI-Compatible API",
  "本地 CLI 工具": "Local CLI Tool",
  "成员名称": "Member Name",
  "CLI 命令": "CLI Command",
  "工作目录（选填）": "Working Directory (optional)",
  "共享背景上下文（自动同步给所有群成员）": "Shared Background Context (synced to all members)",
  "从全局 Skill 库一键引入：": "Attach from Global Skill Library:",
  "当前群聊暂未挂载技能，点击上方按钮从 Skill 库引入。":
    "No skills attached to this group yet. Pick one above.",
  "群聊知识库、技能与角色": "Group Knowledge, Skills & Roles",
  "共享上下文": "Shared Context",
  "成员角色": "Member Roles",
  "技能名称": "Skill Name",
  "Slash 触发词 (/slug)": "Slash Trigger (/slug)",
  "分类": "Category",
  "生效范围": "Scope",
  "全局（Muse 对话 + 群聊）": "Global (Muse + Group Chat)",
  "仅 Muse 对话": "Muse Chat Only",
  "仅群聊": "Group Chat Only",
  "简短描述": "Short Description",
  "保存 Skill": "Save Skill",
  "安装自定义 Muse 插件（JSON 清单）": "Install Custom Muse Plugin (JSON Manifest)",
  "支持声明": "Supports declaring",
  "与": "and",
  "填入示例插件": "Fill Example Plugin",
  "验证并安装": "Validate & Install",
  "点击冷却时间（毫秒）": "Click Cooldown (ms)",
  "额外拦截高危关键词（逗号分隔，命中则绝不自动点击）":
    "Extra Dangerous Keywords (comma-separated, never auto-clicked)",
  "后台巡检间隔（分钟，0 为仅手动）": "Background Check Interval (minutes, 0 = manual)",
  "注入到 Muse 页面的自定义 CSS": "Custom CSS Injected into Muse Pages",

  // Placeholders & Tooltips
  "输入群聊问题（⌘/Ctrl + Enter 发送，支持 @成员名 或 @Muse）…":
    "Ask the group (⌘/Ctrl + Enter to send, @member or @Muse)…",
  "搜索技能名 / slug / 分类…": "Search skills by name / slug / category…",
  "输入自定义口令…": "Enter custom passphrase…",
  "例如 https://dav.jianguoyun.com/dav/muse-switcher/":
    "e.g. https://dav.example.com/dav/muse-switcher/",
  "留空表示使用内置 Muse 适配规则…": "Leave blank to use built-in Muse selectors…",
  "例如：wss://muse-switcher-relay.your-name.workers.dev":
    "e.g. wss://muse-switcher-relay.your-name.workers.dev",
  "把终端的报错信息（如 ✘ [ERROR] ...）或部署后打印的网址整段粘贴到这里…":
    "Paste terminal error output or deployed Worker URL here…",
  "例如 Muse 主号 / work@gmail.com": "e.g. Primary Muse / work@gmail.com",
  "留空则重新从 Meta 账户中心自动识别": "Leave blank to auto-detect from Meta Account Center",
  "如：Plus 订阅 / 备用号": "e.g. Pro account / backup",
  "例如：主力, 调研, 免费备用": "e.g. primary, research, backup",
  "留空则跟随系统代理": "Leave blank to follow system proxy",
  "留空跟随系统时区": "Leave blank to follow system timezone",
  "粘贴 muse.ai（及可选 meta.com）Cookie，系统自动过滤其他域名…":
    "Paste muse.ai (and optional meta.com) cookies; other domains are filtered out…",
  "例如：翻译成英文 / 生成周报": "e.g. Translate to English / Weekly Summary",
  "输入完整提示词…": "Enter full prompt text…",
  "例如：架构评审组 / Muse 讨论群": "e.g. Architecture Review / Muse Squad",
  "如 DeepSeek / Claude-Code": "e.g. DeepSeek / Claude Code",
  "输入项目背景、目标约束或已沉淀的讨论结论…":
    "Enter project context, constraints, or pinned conclusions…",
  "例如：资深架构师 / 安全审计官 / 产品经理":
    "e.g. Principal Architect / Security Auditor / PM",
  "如：代码安全审查": "e.g. Code Security Review",
  "如：sec-review": "e.g. sec-review",
  "工程 / 调研 / 写作": "Engineering / Research / Writing",
  "一句话说明这个技能做什么": "One-line summary of what this skill does",
  "输入详细的提示词或工作流指令…": "Enter detailed prompt or workflow instructions…",
  "粘贴插件清单 JSON…": "Paste plugin manifest JSON…",
  "例如：drop table, 生产环境, 格式化": "e.g. drop table, production, format",
  "查看下载进度与文件": "View downloads & files",
  "查看最近下载的文件": "View recent downloads",
  "已后台预热，点击即可秒切": "Warm in background — click for instant switch",
  "已置顶": "Pinned",
  "账号设置 / 标签 / 代理 / Cookie": "Account settings / tags / proxy / cookies",
  "点击立即切换到该账号处理确认": "Click to open this account and review approval",
  "刷新所有账号额度": "Refresh all account quotas",
  "删除群聊": "Delete group chat",
  "填入当前 Muse 对话框": "Insert into active Muse composer",
  "导出 SKILL.md": "Export SKILL.md",
  "导出插件 JSON": "Export Plugin JSON",
  "卸载插件": "Uninstall Plugin",
  "立即作废旧二维码与已配对手机": "Immediately revoke old QR codes and paired phones",
  "移除": "Remove",
  "最多 3 个（更流畅）": "Up to 3 (Faster Switch)",
  "最多 8 个（全预热）": "Up to 8 (Keep All Warm)",
  "后台账号静默休眠（降低同 IP 风控）": "Hibernate & Auto-Reclaim Idle Background Accounts",
  "切走后自动暂停隐藏账号的后台长连接与心跳请求，减少同网络下的并发活动并节省内存与电量；切回时自动无感恢复。":
    "Suspends background connections after switching away and automatically unloads idle WebViews after 4 min to save RAM and battery (sessions stay saved on disk).",
  "后台任务完成与授权提醒（macOS 系统通知）": "Background Completion & Approval Notifications",
  "后台任务完成与授权提醒（系统通知）": "Background Completion & Approval Notifications",
  "当后台或最小化的 Muse 账号完成回复，或等待授权确认时，发送系统通知，点击直达对应账号。":
    "Send a desktop notification when a background account finishes replying or requests tool approval.",
  "关闭窗口时最小化到系统托盘": "Minimize to System Tray on Close",
  "保留菜单栏快捷入口与后台保活状态。": "Keep menu bar / tray shortcut active when closing the window.",
  "后台静默保活 / 额度巡检间隔": "Background Quota & Keep-Alive Interval",
  "按设定间隔静默巡检账号额度与会话状态。": "Silently refresh account quota and session status on this interval.",
  "立即释放后台内存": "Free Background Memory",
  "立即卸载所有非当前展示的后台 WebView 进程以释放内存（账号登录态与 Cookie 会完整保留在本地磁盘）。":
    "Immediately unload all hidden background WebView processes to reclaim RAM (login sessions & cookies remain persisted on disk).",
  "释放内存": "Free RAM",
  "全局呼出快捷键": "Global Show/Hide Shortcut",
  "快捷键": "Shortcut",
  "外观与个性化": "Appearance & Personalization",
  "头像动态主题色": "Dynamic Avatar Accent",
  "开启后根据当前选中账号头像提取强调色（默认关闭，保持原生蓝白/深色质感）。":
    "Subtly adapt the accent color from the active account avatar (off by default).",
  "数据目录与高级适配": "Data Directory & Site Adapters",
  "本地数据目录": "Local Data Directory",
  "技能目录": "Skills Directory",
  "站点选择器覆写（高级）": "Site Adapter Overrides (Advanced)",
  "保存覆写": "Save Overrides",
  "恢复默认": "Reset Defaults",
  "外观与语言": "Appearance & Language",
  "隐私与安全": "Privacy & Security",
  "每 15 分钟": "Every 15 min",
  "每 30 分钟": "Every 30 min",
  "每 60 分钟": "Every 60 min",
  "每 2 小时": "Every 2 hours",
  "关闭定时巡检": "Disabled",

  // Group chat, skills, plugins, sync
  "创建一个 Muse 多号协作群聊": "Create a Multi-Account Muse Group Chat",
  "创建群聊": "Create Group Chat",
  "Skill 技能库（兼容 SKILL.md）": "Skill Library (SKILL.md Compatible)",
  "Muse 插件管理": "Muse Plugins",
  "加密备份与跨设备同步": "Encrypted Backup & Cross-Device Sync",
  "导出加密备份": "Export Encrypted Backup",
  "导入加密备份": "Import Encrypted Backup",
  "保存配置": "Save Config",
  "取消": "Cancel",
  "确定": "Confirm",
  "保存": "Save",
  "关闭": "Close",
  "删除": "Delete",
  "编辑": "Edit",
  "刷新": "Refresh",
  "新建": "New",
  "导入": "Import",
  "清空": "Clear",
  "启用": "Enabled",
  "已禁用": "Disabled",
  "已启用": "Enabled",
  "发送": "Send",
  "重试": "Retry",
  "复制": "Copy",
  "手机互联（Muse Relay）": "Mobile Relay (Muse Relay)",
  "已停止": "Stopped",
  "运行中": "Running",
  "全部成员": "All Members",
  "并行讨论": "Parallel",
  "评审流水线": "Review Pipeline",
  "A2A 接力": "A2A Relay",
  "新话题": "New Topic",
  "知识库": "Shared Context",
  "外部 Agent": "External Agents",
  "添加外部 Agent": "Add External Agent",
  "导入本地 .md": "Import .md",
  "扫描文件夹": "Scan Folder",
  "跨号同步": "Cross-Account Sync",
  "技能库": "Skills",
  "插件": "Plugins",
  "释放后台容器内存": "Free Background WebView Memory",
  // Fork: native (Swift/Rust) error strings surfaced in toasts/pills
  "账号不存在": "Account not found",
  "账号视图不可用": "Account view unavailable",
  "账号容器未就绪": "Account container not ready",
  "缺少目标账号 ID": "Missing target account ID",
  "当前未选中 Muse 账号": "No Muse account selected",
  "未选中 Muse 账号": "No Muse account selected",
};

const REGEX_RULES: Array<[RegExp, string]> = [
  [/^当前\s*v([\d.]+)$/, "Current v$1"],
  [/^当前版本\s*v([\d.]+)$/, "Current v$1"],
  [/^最新\s*v([\d.]+)$/, "Latest v$1"],
  [/^安装包约\s*(.+)$/, "Installer ~$1"],
  [/^知识与技能\s*\((\d+)\)$/, "Knowledge & Skills ($1)"],
  [/^群聊技能\s*\((\d+)\)$/, "Group Skills ($1)"],
  [/^配置插件[：:]\s*(.+)$/, "Configure Plugin: $1"],
  [/^●\s*局域网服务运行中\s*\(端口\s*(\d+)\)$/, "● LAN Relay Running (Port $1)"],
  [/^(\d+)\s*个账号等待确认[：:]\s*(.+)$/, "$1 account(s) awaiting approval: $2"],
  [/^(\d+)\s*人$/, "$1 members"],
  [/^(\d+)\s*跳$/, "$1 hops"],
  [/^(\d+)\s*条消息\s*·\s*(.+)$/, "$1 messages · $2"],
  [/^(\d+)\s*个技能已启用$/, "$1 skills enabled"],
  [/^(\d+)\s*成员$/, "$1 members"],
  [/^(\d+)\s*群聊\s*·\s*(\d+)\s*外部成员$/, "$1 groups · $2 external"],
  [/^自动选号:\s*(.+)$/, "Auto-route: $1"],
  [/^当前已是最新版本\s*[（(]?\s*v?([\d.]+)\s*[）)]?$/, "You're up to date (v$1)"],
  [/^发现新版本\s*v?([\d.]+).*$/, "New version v$1 available"],
  [/^正在更新至\s*v?([\d.]+).*$/, "Updating to v$1, app will restart automatically…"],
  [/^已完成全部\s*(\d+)\s*个账号的额度与状态同步$/, "Synced quota & status for all $1 account(s)"],
  [/^已清空旧会话并为「(.+)」导入\s*(\d+)\s*条 Cookie$/, 'Cleared session and imported $2 cookies for "$1"'],
  [/^已删除账号「(.+)」$/, 'Deleted account "$1"'],
  [/^已清理「(.+)」会话数据，请重新登录$/, 'Cleared session for "$1" — please sign in again'],
  [/^已复制\s*(\d+)\s*条 Cookie[（(]([^）)]+)[）)]$/, "Copied $1 cookies ($2)"],
  [/^已切换至额度最充裕的「(.+)」$/, 'Switched to best-quota account "$1"'],
  [/^已切至「(.+)」并将最近对话上下文填入输入框.*$/, 'Switched to "$1" and inserted recent context into composer'],
  [/^已保存常用指令「(.+)」$/, 'Saved quick prompt "$1"'],
  [/^已导出\s*(\d+)\s*段对话至\s*(.+)$/, "Exported $1 messages to $2"],
  [/^已导入\s*(\d+)\s*个 SKILL\.md$/, "Imported $1 SKILL.md file(s)"],
  [/^已导出\s*(.+)$/, "Exported $1"],
  [/^已将「(.+)」挂载到群聊「(.+)」$/, 'Attached "$1" to group "$2"'],
  [/^已保存插件「(.+)」配置$/, 'Saved plugin "$1" configuration'],
  [/^已安装插件「(.+)」$/, 'Installed plugin "$1"'],
  [/^已导出插件「(.+)」$/, 'Exported plugin "$1"'],
  [/^已卸载插件「(.+)」$/, 'Uninstalled plugin "$1"'],
  [/^Webhook「(.+)」执行成功$/, 'Webhook "$1" succeeded'],
  [/^已加密导出\s*(\d+)\s*个账号$/, "Encrypted & exported $1 account(s)"],
  [/^增量导入完成[：:]新增\s*(\d+)\s*个账号、(\d+)\s*个技能$/, "Import complete: +$1 account(s), +$2 skill(s)"],
  [/^已从旧版 Chrome 扩展迁移\s*(\d+)\s*个 Muse 账号$/, "Migrated $1 Muse account(s) from legacy Chrome extension"],
  [/^已加密上传\s*(\d+)\s*个账号至 WebDAV$/, "Encrypted & uploaded $1 account(s) to WebDAV"],
  [/^WebDAV 拉取合并完成[：:]新增\s*(\d+)\s*账号$/, "WebDAV pull complete: +$1 account(s)"],
  [/^正在检查更新.*$/, "Checking for updates…"],
  [/^检查更新失败[：:]\s*(.+)$/, "Update check failed: $1"],
  [/^新版本\s*v([\d.]+)$/, "New v$1"],
  [/^更新中\s*(\d+)%$/, "Updating $1%"],
  [/^剩余\s*(\d+)\s*天$/, "$1d left"],
  [/^剩余\s*(\d+)\s*小时$/, "$1h left"],
  [/^(\d+)\s*天$/, "$1d"],
  [/^(\d+)\s*小时$/, "$1h"],
  [/^免费版\s*[·•]?\s*(\d+)%$/, "Free $1%"],
  [/^专业版\s*[·•]?\s*(\d+)%$/, "Pro $1%"],
  [/^基础版\s*[·•]?\s*(\d+)%$/, "Basic $1%"],
  [/^团队版\s*[·•]?\s*(\d+)%$/, "Team $1%"],
  [/^额外\s*(\d+)%$/, "Extra $1%"],
  [/^已使用\s*(\d+)%$/, "$1% used"],
  [/^已使用\s*(\d+)%\s*（剩余\s*([^）]+)）$/, "$1% used ($2 left)"],
  [/^周限额重置时间[：:]\s*(.+)$/, "Weekly reset: $1"],
  [/^基础已满\s*·\s*额外\s*(\d+)%$/, "Base full · Extra $1%"],
  [/^(\d+)\s*账号\s*·\s*(\d+)\s*已预热$/, "$1 accounts · $2 warm"],
  [/^(\d+)\s*账号$/, "$1 accounts"],
  [/^⌘1-9\s*切号$/, "⌘1-9 Switch"],
  [/^Ctrl\+1-9\s*切号$/, "Ctrl+1-9 Switch"],
  [/^正在呈现「(.+)」的独立 Muse 会话容器…$/, 'Loading isolated Muse workspace for "$1"…'],
  [/^「(.+)」等待确认\s*\/\s*批准$/, '"$1" awaiting approval'],
  [/^已释放\s*(\d+)\s*个后台容器内存$/, "Freed $1 background WebView(s)"],
  [/^暂无可释放的后台容器$/, "No idle background WebViews to free"],
  [/^已发送「(.+)」$/, 'Sent "$1"'],
  [/^已填入「(.+)」到 Muse 输入框$/, 'Inserted "$1" into composer'],
  [/^已向左右双号发送「(.+)」$/, 'Sent "$1" to both split panes'],
  [/^已将「(.+)」同步填入左右双号$/, 'Inserted "$1" into both split panes'],
  [/^已将技能「(.+)」填入 Muse 输入框$/, 'Inserted skill "$1" into composer'],
  [/^已将技能「(.+)」同步填入左右双号$/, 'Inserted skill "$1" into both split panes'],
  [/^(\d+)\s*个账号等待确认\/批准$/, "$1 account(s) awaiting approval"],
];

const EN_MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

function localizeEmbeddedUnits(text: string): string {
  if (!/[\u4e00-\u9fff]/.test(text)) return text;
  let out = text;
  // Dates like "12月16日" -> "Dec 16"
  out = out.replace(/(\d{1,2})\s*月\s*(\d{1,2})\s*日/g, (_m, mo, day) => {
    const idx = Number(mo) - 1;
    const mon = idx >= 0 && idx < 12 ? EN_MONTHS[idx] : `${mo}/`;
    return mon.endsWith("/") ? `${mon}${day}` : `${mon} ${day}`;
  });
  // Token counts like "265 亿个词元" -> "26.5B tokens", "120 万个词元" -> "1.2M tokens", "500 个词元" -> "500 tokens"
  out = out.replace(/([\d.]+)\s*亿\s*个?\s*词元/g, (_m, num) => {
    const b = Number(num) / 10;
    const fmt = Number.isFinite(b) ? (Number.isInteger(b) ? String(b) : b.toFixed(1).replace(/\.0$/, "")) : num;
    return `${fmt}B tokens`;
  });
  out = out.replace(/([\d.]+)\s*万\s*个?\s*词元/g, (_m, num) => {
    const n = Number(num);
    if (!Number.isFinite(n)) return `${num}0K tokens`;
    if (n >= 100) return `${(n / 100).toFixed(1).replace(/\.0$/, "")}M tokens`;
    return `${(n * 10).toFixed(0)}K tokens`;
  });
  out = out.replace(/([\d.,]+)\s*个?\s*词元/g, "$1 tokens");
  out = out.replace(/明天/g, "Tomorrow").replace(/今天/g, "Today");
  return out;
}

export function translateZhToEn(raw: string): string {
  if (!raw || !/[\u4e00-\u9fff]/.test(raw)) return raw;
  const trimmed = raw.trim();
  if (!trimmed) return raw;

  const exact = EXACT_PHRASES[trimmed];
  if (exact) {
    return raw.replace(trimmed, exact);
  }
  for (const [pattern, replacement] of REGEX_RULES) {
    if (pattern.test(trimmed)) {
      const replaced = localizeEmbeddedUnits(trimmed.replace(pattern, replacement));
      return raw.replace(trimmed, replaced);
    }
  }
  const unitPass = localizeEmbeddedUnits(trimmed);
  if (unitPass !== trimmed) {
    return raw.replace(trimmed, unitPass);
  }
  return raw;
}

const SKIP_TAGS = new Set(["SCRIPT", "STYLE", "TEXTAREA", "CODE", "PRE"]);


// ---------------------------------------------------------------------------
// Bahasa Indonesia pass (en -> id).
// The renderer is English-first: bi(zh, en) returns the English string for
// id-ID, hardcoded strings are English, and leftover hardcoded Chinese is
// first run through translateZhToEn. This map then turns that English UI
// text into Indonesian. Exact whole-node matches only, so user-authored
// account names, emails, and chat contents are left untouched.
// ---------------------------------------------------------------------------

const ID_PHRASES: Record<string, string> = {
  // Topbar, navigation & subbar
  "Dashboard": "Dasbor",
  "Workspace": "Ruang Kerja",
  "Group Chat": "Grup Chat",
  "Skills & Plugins": "Skill & Plugin",
  "Add Account": "Tambah Akun",
  "New Group": "Grup Baru",
  "New Skill": "Skill Baru",
  "Install Plugin": "Pasang Plugin",
  "Back to Workspace": "Kembali ke Ruang Kerja",
  "Back": "Kembali",
  "Forward": "Maju",
  "New Chat / Muse Home": "Chat Baru / Beranda Muse",
  "New chat / Back to Muse home": "Chat baru / Kembali ke beranda Muse",
  "Copy Current URL": "Salin URL Saat Ini",
  "Copy current page link": "Salin tautan halaman saat ini",
  "Reload Current Page": "Muat Ulang Halaman",
  "Refresh current page": "Muat ulang halaman saat ini",
  "Open Muse Spaces": "Buka Muse Spaces",
  "Spaces": "Spaces",
  "Export Conversation as Markdown": "Ekspor Obrolan sebagai Markdown",
  "Export the current Muse chat as Markdown": "Ekspor chat Muse saat ini sebagai Markdown",
  "Export": "Ekspor",
  "Sync Account Quota": "Sinkron Kuota Akun",
  "Sync current account quota": "Sinkron kuota akun saat ini",
  "Quota": "Kuota",
  "Quota ·": "Kuota ·",
  "Extra ·": "Ekstra ·",
  "Last synced ·": "Terakhir sinkron ·",
  "Never synced": "Belum pernah sinkron",
  "Switch to Account with Most Quota": "Pindah ke Akun Kuota Terbanyak",
  "Automatically switch to the account with the most remaining quota":
    "Otomatis pindah ke akun dengan sisa kuota terbanyak",
  "Best Quota": "Kuota Terbanyak",
  "Fullest account": "Akun Terpenuh",
  "Quota Low · Switch": "Kuota Hampir Habis · Pindah",
  "Quota almost full · Switch to a fuller account": "Kuota hampir penuh · Pindah ke akun lebih longgar",
  "Continue Conversation on Best-Quota Account": "Lanjut Obrolan di Akun Kuota Terbanyak",
  "Extract the current chat context and continue on the account with the most quota":
    "Ambil konteks chat saat ini dan lanjut di akun kuota terbanyak",
  "Continue chat": "Lanjut Chat",
  "Handoff": "Oper Chat",
  "Quick Prompts": "Prompt Cepat",
  "Manage": "Kelola",
  "Manage Quick Prompts": "Kelola Prompt Cepat",
  "Manage custom quick prompts": "Kelola prompt cepat kustom",
  "Manage quick Prompt shortcuts": "Kelola pintasan Prompt cepat",
  "Inject Skill…": "Suntik Skill…",
  "Quick inject Skill…": "Suntik Skill cepat…",
  "Encrypted Backup & WebDAV Sync": "Backup Terenkripsi & Sinkron WebDAV",
  "Encrypted backup & WebDAV sync": "Backup terenkripsi & sinkron WebDAV",
  "Settings & Updates": "Pengaturan & Update",
  "Preferences & check for updates": "Preferensi & cek update",
  "Toggle Light / Dark Theme": "Ganti Tema Terang / Gelap",
  "Switch light/dark theme": "Ganti tema terang/gelap",
  "Toggle Sidebar": "Buka/Tutup Sidebar",
  "Split View": "Tampilan Belah",
  "Exit Split View": "Keluar Tampilan Belah",
  "Open in Split View": "Buka di Tampilan Belah",
  "Exit Mini Mode to use Split View": "Keluar Mode Mini untuk pakai Tampilan Belah",
  "Add at least 2 accounts to use Split View": "Tambah minimal 2 akun untuk Tampilan Belah",
  "Left": "Kiri",
  "Right": "Kanan",
  "Left Only": "Kiri Saja",
  "Both Panes": "Dua Panel",
  "Send prompts/skills to both split panes": "Kirim prompt/skill ke dua panel belah",
  "Switch right pane account": "Ganti akun panel kanan",
  "Swap left and right": "Tukar kiri dan kanan",
  "Drag to resize · Double-click to reset": "Seret untuk ubah ukuran · Klik dua kali untuk reset",
  "Phone Link running · Click to view QR pairing": "Phone Link berjalan · Klik untuk lihat pairing QR",
  "Phone Link (Muse Relay) · Scan with your phone to connect multiple Muse accounts":
    "Phone Link (Muse Relay) · Scan pakai HP untuk menghubungkan banyak akun Muse",
  "New version available": "Versi baru tersedia",
  "Pending": "Menunggu",
  "Updating": "Memperbarui",
  "Update": "Update",

  // Sidebar, dashboard & account cards / badges
  "Filter accounts / email / tags…": "Saring akun / email / tag…",
  "All": "Semua",
  "Config": "Atur",
  "Configure": "Atur",
  "Configure Account": "Atur Akun",
  "Configure account": "Atur akun",
  "Account settings / Tags / Proxy / Cookie": "Pengaturan akun / Tag / Proxy / Cookie",
  "Account settings / tags / proxy / cookies": "Pengaturan akun / tag / proxy / cookie",
  "Pin Account": "Sematkan Akun",
  "Pin account": "Sematkan akun",
  "Unpin Account": "Lepas Sematan Akun",
  "Unpin account": "Lepas sematan akun",
  "Pinned": "Disematkan",
  "Copy Cookies (Netscape)": "Salin Cookie (Netscape)",
  "Copy Cookie (Netscape)": "Salin Cookie (Netscape)",
  "Open Meta Account Center": "Buka Pusat Akun Meta",
  "Open Meta Account Center to identify email": "Buka Pusat Akun Meta untuk identifikasi email",
  "Clear Session & Re-login": "Bersihkan Sesi & Login Ulang",
  "Clear container and sign in again": "Bersihkan kontainer dan login lagi",
  "Delete Account": "Hapus Akun",
  "Delete account": "Hapus akun",
  "Custom Proxy": "Proxy Khusus",
  "Dedicated proxy": "Proxy khusus",
  "Working": "Bekerja",
  "Needs Approval": "Butuh Persetujuan",
  "Awaiting approval": "Menunggu persetujuan",
  "Awaiting authorization": "Menunggu otorisasi",
  "Awaiting confirmation": "Menunggu konfirmasi",
  "Awaiting confirmation / approval · Click to handle": "Menunggu konfirmasi / persetujuan · Klik untuk tangani",
  "Awaiting approval · Click to open": "Menunggu persetujuan · Klik untuk buka",
  "Click to switch to this account and handle the confirmation":
    "Klik untuk pindah ke akun ini dan tangani konfirmasi",
  "Click to open this account and review approval": "Klik untuk buka akun ini dan tinjau persetujuan",
  "Muse Bot working": "Muse Bot bekerja",
  "Muse Bot is working": "Muse Bot sedang bekerja",
  "Warm": "Aktif",
  "Online": "Online",
  "Instant": "Instan",
  "Instant switch": "Pindah instan",
  "Prewarmed in background — click for instant switch": "Sudah aktif di latar — klik untuk pindah instan",
  "Warm in background — click for instant switch": "Aktif di latar — klik untuk pindah instan",
  "Syncing": "Menyinkronkan",
  "Syncing…": "Menyinkronkan…",
  "Syncing quota…": "Menyinkronkan kuota…",
  "Syncing quota and status…": "Menyinkronkan kuota dan status…",
  "Syncing quota & status…": "Menyinkronkan kuota & status…",
  "Open →": "Buka →",
  "Go →": "Buka →",
  "Open account": "Buka akun",
  "View usage": "Lihat pemakaian",
  "Your accounts,": "Akun-akunmu,",
  "at a glance": "sekilas pandang",
  "Add your first Muse account to see its quota, session status, and last sync here — then open it in one click.":
    "Tambah akun Muse pertamamu untuk melihat kuota, status sesi, dan sinkron terakhir di sini — lalu buka sekali klik.",
  "Drive multiple Muse accounts": "Kelola banyak akun Muse",
  "in parallel, from one desktop": "secara paralel, dari satu desktop",
  "No more repeated QR scans in the browser or cookies leaking between accounts. Each Meta Muse account gets its own WebKit container, proxy, and quota detection — plus multi-account group chats and SKILL.md extensions.":
    "Tidak ada lagi scan QR berulang di browser atau cookie bocor antar-akun. Tiap akun Meta Muse dapat kontainer WebKit, proxy, dan deteksi kuota sendiri — plus grup chat multi-akun dan ekstensi SKILL.md.",
  "Native container isolation": "Isolasi kontainer native",
  "Each account has its own WKWebsiteDataStore, cookies, proxy, and time zone — instant switching with no refresh and no cross-account leaks.":
    "Tiap akun punya WKWebsiteDataStore, cookie, proxy, dan zona waktu sendiri — pindah instan tanpa refresh dan tanpa bocor antar-akun.",
  "Multi-account group chats": "Grup chat multi-akun",
  "Bring multiple Muse accounts and external API/CLI agents into one group chat, with parallel discussion, review flows, and smart account selection by quota.":
    "Satukan banyak akun Muse dan agent API/CLI eksternal dalam satu grup chat, dengan diskusi paralel, alur review, dan pemilihan akun pintar berdasarkan kuota.",
  "Skill & plugin workflows": "Alur kerja Skill & plugin",
  "Compatible with standard SKILL.md, in-page /slash skill completion, automatic tool-permission approval, and one-click conversation export.":
    "Kompatibel dengan SKILL.md standar, pelengkapan skill /slash di halaman, persetujuan izin tool otomatis, dan ekspor obrolan sekali klik.",
  "Shortcuts:": "Pintasan:",
  "Report Issue": "Lapor Issue",
  "File an issue": "Buat issue",
  "Feedback": "Masukan",
  "Star on GitHub": "Beri Star di GitHub",
  "Like it? Star us on GitHub": "Suka? Beri Star di GitHub",
  "Feature request or bug? Open an Issue": "Minta fitur atau ada bug? Buat Issue",
  "Want more features? File an issue": "Mau fitur lain? Buat issue",
  "Dismiss": "Tutup",
  "Refresh All Account Quotas": "Muat Ulang Kuota Semua Akun",
  "Refresh all account quotas": "Muat ulang kuota semua akun",
  "Refresh": "Muat Ulang",
  "Free": "Gratis",
  "Extra Usage": "Kuota Ekstra",
  "Base Full": "Kuota Dasar Penuh",
  "Signed Out": "Sudah Logout",
  "Not Signed In": "Belum Login",
  "Not signed in": "Belum login",
  "Session": "Sesi",
  "Unknown": "Tidak diketahui",
  "Expired": "Kedaluwarsa",
  "No Muse accounts yet.": "Belum ada akun Muse.",
  "Click \"Add Account\" in the top-right to get started.": "Klik \"Tambah Akun\" di kanan atas untuk mulai.",
  "Click “Add account” at the top right to get started.": "Klik “Tambah akun” di kanan atas untuk mulai.",
  "No matching accounts found.": "Tidak ada akun yang cocok.",
  "Click to switch": "Klik untuk pindah",

  // Settings page
  "Preferences & Updates": "Preferensi & Update",
  "Software Updates": "Update Perangkat Lunak",
  "Software updates & auto-upgrade": "Update perangkat lunak & upgrade otomatis",
  "Up to Date": "Sudah Terbaru",
  "Up to date": "Sudah terbaru",
  "Check GitHub Releases for new versions with one-click download and update.":
    "Cek GitHub Releases untuk versi baru, unduh dan update sekali klik.",
  "Check GitHub Releases for new versions, with one-click download, automatic replacement, and restart.":
    "Cek GitHub Releases untuk versi baru, dengan unduh sekali klik, penggantian otomatis, dan restart.",
  "Checking…": "Mengecek…",
  "Check for Updates": "Cek Update",
  "Check for updates": "Cek update",
  "Update Now": "Update Sekarang",
  "Update automatically now": "Update otomatis sekarang",
  "Updating…": "Memperbarui…",
  "Check for Updates on Startup": "Cek Update Saat Aplikasi Dibuka",
  "Check for updates on launch": "Cek update saat aplikasi dibuka",
  "Silently check GitHub Releases on launch and show a subtle badge when an update is ready.":
    "Diam-diam cek GitHub Releases saat aplikasi dibuka dan tampilkan penanda kecil kalau ada update.",
  "Silently checks GitHub Releases in the background and shows a subtle notice in the top bar when an update is available.":
    "Diam-diam cek GitHub Releases di latar dan tampilkan pemberitahuan kecil di bar atas kalau ada update.",
  "General & Memory": "Umum & Memori",
  "General & keep-alive": "Umum & keep-alive",
  "Auto-Approve Tool Permissions (Active & Warm Accounts)":
    "Auto-Approve Izin Tool (Akun Aktif & Latar)",
  "Auto-approve tool permissions — per account, off by default":
    "Auto-approve izin tool — per akun, mati secara default",
  "Automatically click one-time allow buttons while blocking destructive, sign-out, payment, and password actions.":
    "Otomatis klik tombol izinkan sekali pakai sambil memblokir aksi destruktif, logout, pembayaran, dan kata sandi.",
  "Max Warm Accounts on Same Network": "Maks Akun Aktif di Jaringan Sama",
  "Max prewarmed accounts on the same network": "Maks akun prewarm di jaringan yang sama",
  "Accounts without dedicated proxies share one network exit. Default keeps at most 2 recent accounts warm; accounts with custom proxies are unaffected.":
    "Akun tanpa proxy khusus berbagi satu jalur keluar jaringan. Default maksimal 2 akun terakhir tetap aktif; akun dengan proxy khusus tidak terpengaruh.",
  "Accounts without a dedicated proxy share the same network exit. By default, at most 2 recently used accounts are prewarmed, balancing instant switching and account safety. Accounts with a dedicated proxy are not subject to this limit.":
    "Akun tanpa proxy khusus berbagi jalur keluar jaringan yang sama. Secara default, maksimal 2 akun yang baru dipakai di-prewarm, menyeimbangkan pindah instan dan keamanan akun. Akun dengan proxy khusus tidak kena batas ini.",
  "Active only (1 · Lowest RAM)": "Hanya akun aktif (1 · RAM Terkecil)",
  "Only the current 1 (safest)": "Hanya 1 akun saat ini (teraman)",
  "Up to 2 (Recommended)": "Maksimal 2 (Direkomendasikan)",
  "At most 2 (recommended)": "Maksimal 2 (direkomendasikan)",
  "Up to 3 (Faster Switch)": "Maksimal 3 (Pindah Lebih Cepat)",
  "At most 3 (smoother)": "Maksimal 3 (lebih mulus)",
  "Up to 8 (Keep All Warm)": "Maksimal 8 (Semua Tetap Aktif)",
  "At most 8 (prewarm all)": "Maksimal 8 (prewarm semua)",
  "Set to 0 for manual refresh only.": "Atur ke 0 untuk muat ulang manual saja.",
  "Hibernate & Auto-Reclaim Idle Background Accounts": "Hibernasi & Rebut Ulang Akun Latar yang Diam",
  "Silently hibernate background accounts (reduces same-IP risk controls)":
    "Hibernasi akun latar diam-diam (mengurangi kontrol risiko IP sama)",
  "Suspends background connections after switching away and automatically unloads idle WebViews after 4 min to save RAM and battery (sessions stay saved on disk).":
    "Menjeda koneksi latar setelah pindah akun dan otomatis membongkar WebView yang diam setelah 4 menit untuk hemat RAM dan baterai (sesi tetap tersimpan di disk).",
  "After switching away, automatically pauses hidden accounts' background connections and heartbeat requests, and unloads idle hidden WebViews after 4 minutes to save memory and battery; resumes seamlessly when you switch back. Accounts with auto-approve on stay loaded so their watcher keeps running.":
    "Setelah pindah, otomatis menjeda koneksi latar dan permintaan heartbeat akun tersembunyi, dan membongkar WebView tersembunyi yang diam setelah 4 menit untuk hemat memori dan baterai; lanjut mulus saat kembali. Akun dengan auto-approve menyala tetap dimuat agar watcher-nya terus jalan.",
  "Background Completion & Approval Notifications": "Notifikasi Selesai & Persetujuan di Latar",
  "Background task & authorization alerts (macOS notifications)":
    "Peringatan tugas latar & otorisasi (notifikasi macOS)",
  "Send a desktop notification when a background account finishes replying or requests tool approval.":
    "Kirim notifikasi desktop saat akun latar selesai membalas atau meminta persetujuan tool.",
  "Sends a system notification when a background or minimized Muse account finishes replying or is awaiting authorization — click to jump straight to that account.":
    "Mengirim notifikasi sistem saat akun Muse di latar atau diminimalkan selesai membalas atau menunggu otorisasi — klik untuk langsung ke akun itu.",
  "Minimize to System Tray on Close": "Minimalkan ke System Tray Saat Ditutup",
  "Minimize to the system tray when the window closes": "Minimalkan ke system tray saat jendela ditutup",
  "Keep menu bar / tray shortcut active when closing the window.":
    "Jaga pintasan menu bar / tray tetap aktif saat jendela ditutup.",
  "Keeps the menu-bar shortcut and background keep-alive state.":
    "Menjaga pintasan menu-bar dan status keep-alive latar.",
  "Background Quota & Keep-Alive Interval": "Interval Kuota Latar & Keep-Alive",
  "Background silent keep-alive / quota check interval": "Interval keep-alive diam latar / cek kuota",
  "Silently refresh account quota and session status on this interval.":
    "Diam-diam muat ulang kuota akun dan status sesi pada interval ini.",
  "Free Background Memory": "Bebaskan Memori Latar",
  "Free background memory now": "Bebaskan memori latar sekarang",
  "Free RAM": "Bebaskan RAM",
  "Free Background WebView Memory": "Bebaskan Memori WebView Latar",
  "Immediately unload all hidden background WebView processes to reclaim RAM (login sessions & cookies remain persisted on disk).":
    "Segera bongkar semua proses WebView latar tersembunyi untuk merebut RAM (sesi login & cookie tetap tersimpan di disk).",
  "Immediately unloads hidden background WebView processes to reclaim RAM (login sessions and cookies stay saved on disk). Accounts with auto-approve on are kept running so their watcher never stops.":
    "Segera membongkar proses WebView latar tersembunyi untuk merebut RAM (sesi login dan cookie tetap tersimpan di disk). Akun dengan auto-approve menyala tetap jalan agar watcher-nya tidak berhenti.",
  "Global Show/Hide Shortcut": "Pintasan Global Tampil/Sembunyi",
  "Shortcut": "Pintasan",
  "Appearance & Personalization": "Tampilan & Personalisasi",
  "Appearance & Language": "Tampilan & Bahasa",
  "Privacy & Security": "Privasi & Keamanan",
  "Dynamic Avatar Accent": "Aksen Dinamis dari Avatar",
  "Dynamic Avatar Accent (Optional)": "Aksen Dinamis Avatar (Opsional)",
  "Subtly adapt the accent color from the active account avatar (off by default).":
    "Sesuaikan warna aksen dari avatar akun aktif secara halus (mati secara default).",
  "Subtly adapts accent color from active Muse avatar; off keeps default accent.":
    "Menyesuaikan warna aksen dari avatar Muse aktif secara halus; mati berarti aksen default.",
  "Data Directory & Site Adapters": "Direktori Data & Adapter Situs",
  "Local Data Directory": "Direktori Data Lokal",
  "Local data directory": "Direktori data lokal",
  "Skills Directory": "Direktori Skill",
  "Data Dir:": "Dir Data:",
  "Skills Dir:": "Dir Skill:",
  "Data directory:": "Direktori data:",
  "Skills directory:": "Direktori skill:",
  "Site Adapter Overrides (Advanced)": "Override Adapter Situs (Lanjutan)",
  "Muse Site Selector Adapter Overrides (Advanced)": "Override Adapter Selektor Situs Muse (Lanjutan)",
  "Muse site selector adapter overrides (Advanced)": "Override adapter selektor situs Muse (Lanjutan)",
  "Override DOM selectors (JSON arrays) if muse.ai frontend updates break composer or reply detection in group chat.":
    "Override selektor DOM (array JSON) kalau update frontend muse.ai merusak deteksi kotak ketik atau balasan di grup chat.",
  "If a muse.ai front-end DOM update stops group chat from finding the input box or reply area, override the selector configuration here (JSON array).":
    "Kalau update DOM front-end muse.ai membuat grup chat tidak menemukan kotak ketik atau area balasan, override konfigurasi selektor di sini (array JSON).",
  "Save Overrides": "Simpan Override",
  "Save adapter overrides": "Simpan override adapter",
  "Reset Defaults": "Reset ke Default",
  "Restore defaults": "Pulihkan default",
  "Leave blank to use built-in Muse selectors…": "Kosongkan untuk pakai selektor Muse bawaan…",
  "Leave blank to use the built-in Muse adapter rules…": "Kosongkan untuk pakai aturan adapter Muse bawaan…",
  "Open Source & Feedback": "Open Source & Masukan",
  "Open-source repo & feedback": "Repo open-source & masukan",
  "Star on GitHub if you like Muse Switcher, or open an Issue for feedback & feature requests.":
    "Beri Star di GitHub kalau suka Muse Switcher, atau buat Issue untuk masukan & permintaan fitur.",
  "If you like it, please Star the repo. For feature requests or issues, file an Issue.":
    "Kalau suka, beri Star repo-nya. Untuk permintaan fitur atau masalah, buat Issue.",
  "Every 15 min": "Setiap 15 menit",
  "Every 30 min": "Setiap 30 menit",
  "Every 60 min": "Setiap 60 menit",
  "Every 2 hours": "Setiap 2 jam",
  "Disabled": "Nonaktif",
  "Enabled": "Aktif",
  "Manual only (0)": "Manual saja (0)",
  "Saved": "Tersimpan",
  "Save settings": "Simpan pengaturan",
  "Save Config": "Simpan Konfigurasi",

  // Account dialog, proxy & auto-approve
  "Account Settings & Cookie Import": "Pengaturan Akun & Impor Cookie",
  "Account settings & Cookie import": "Pengaturan akun & impor Cookie",
  "Add Muse Account": "Tambah Akun Muse",
  "Add Muse account": "Tambah akun Muse",
  "Save Changes": "Simpan Perubahan",
  "Save changes": "Simpan perubahan",
  "Create & Open": "Buat & Buka",
  "Create & open": "Buat & buka",
  "Account Alias (leave blank to auto-detect email)": "Nama Akun (kosongkan untuk deteksi email otomatis)",
  "Account name / nickname (leave blank to auto-detect the email)":
    "Nama akun / panggilan (kosongkan untuk deteksi email otomatis)",
  "Login Email (locked once edited; won't be overwritten by in-app mail)":
    "Email Login (terkunci setelah diubah; tidak ditimpa email di aplikasi)",
  "Sign-in email (locks automatically after editing and will not be overwritten by the email bound inside Muse)":
    "Email login (terkunci otomatis setelah diubah dan tidak akan ditimpa email yang terikat di Muse)",
  "Notes (optional)": "Catatan (opsional)",
  "Tags (optional, comma-separated)": "Tag (opsional, pisahkan koma)",
  "Group tags (optional, separate multiple tags with commas)":
    "Tag grup (opsional, pisahkan beberapa tag dengan koma)",
  "Dedicated Proxy (optional, HTTP / SOCKS5, e.g. http://127.0.0.1:7890)":
    "Proxy Khusus (opsional, HTTP / SOCKS5, mis. http://127.0.0.1:7890)",
  "Dedicated proxy (optional, supports HTTP / SOCKS5, e.g. http://127.0.0.1:7890)":
    "Proxy khusus (opsional, mendukung HTTP / SOCKS5, mis. http://127.0.0.1:7890)",
  "Leave blank to follow system proxy": "Kosongkan untuk ikut proxy sistem",
  "Leave blank to follow the system proxy": "Kosongkan untuk ikut proxy sistem",
  "Custom Timezone (optional, e.g. America/Los_Angeles)": "Zona Waktu Kustom (opsional, mis. Asia/Jakarta)",
  "Custom time zone (optional, e.g. America/Los_Angeles, Asia/Shanghai)":
    "Zona waktu kustom (opsional, mis. Asia/Jakarta, America/Los_Angeles)",
  "Leave blank to follow system timezone": "Kosongkan untuk ikut zona waktu sistem",
  "Leave blank to follow the system time zone": "Kosongkan untuk ikut zona waktu sistem",
  "Import Cookies (optional: JSON array / Netscape cookies.txt / HTTP Cookie header)":
    "Impor Cookie (opsional: array JSON / Netscape cookies.txt / header HTTP Cookie)",
  "Import cookies (optional, supports JSON array / Netscape cookies.txt / HTTP Cookie header)":
    "Impor cookie (opsional, mendukung array JSON / Netscape cookies.txt / header HTTP Cookie)",
  "Tip: Include both .muse.ai and .meta.com cookies to auto-detect account email.":
    "Tips: Sertakan cookie .muse.ai dan .meta.com untuk deteksi email akun otomatis.",
  "Tip: if both .muse.ai and .meta.com cookies are present, the real email can be identified automatically.":
    "Tips: kalau cookie .muse.ai dan .meta.com ada, email asli bisa diidentifikasi otomatis.",
  "Test Connection": "Tes Koneksi",
  "Test connection": "Tes koneksi",
  "Check IP": "Cek IP",
  "Measure the exit IP inside this account's container and compare it with the proxy's exit IP":
    "Ukur IP keluar di dalam kontainer akun ini dan bandingkan dengan IP keluar proxy",
  "Checking exit IP inside the account…": "Mengecek IP keluar di dalam akun…",
  "Set for this account; it applies as soon as the account opens. Saving a proxy applies immediately — no app restart.":
    "Terpasang untuk akun ini; berlaku begitu akun dibuka. Menyimpan proxy langsung berlaku — tanpa restart aplikasi.",
  "Reloading the account through the new proxy and checking its exit IP…":
    "Memuat ulang akun lewat proxy baru dan mengecek IP keluarnya…",
  "This account's view is open through this proxy. Use Check IP to prove the exit IP inside the account.":
    "Tampilan akun ini terbuka lewat proxy ini. Pakai Cek IP untuk membuktikan IP keluar di dalam akun.",
  "Verified: the exit IP inside this account matches the proxy's exit IP.":
    "Terverifikasi: IP keluar di dalam akun ini cocok dengan IP keluar proxy.",
  "The exit IP inside this account is not the proxy's exit IP.":
    "IP keluar di dalam akun ini bukan IP keluar proxy.",
  "The proxy is unreachable; the account is not falling back to your real IP.":
    "Proxy tidak terjangkau; akun tidak jatuh kembali ke IP aslimu.",
  "Auto-approve tool permissions for this account only": "Auto-approve izin tool hanya untuk akun ini",
  "Automatically click one-time “Allow” on tool-approval cards":
    "Otomatis klik “Allow” sekali pakai di kartu persetujuan tool",
  "Off": "Mati",
  "Every approval waits for you. (Default.)": "Semua persetujuan menunggu kamu. (Default.)",
  "Filtered": "Terfilter",
  "Full — allow everything": "Penuh — izinkan semua",
  "Auto-approve: FULL": "Auto-approve: PENUH",
  "Auto-approve: Filtered": "Auto-approve: Terfilter",
  "Per-account": "Per akun",
  "Enable per account in the account's Configure dialog": "Aktifkan per akun di dialog Atur akun",
  "No auto-approvals logged yet.": "Belum ada auto-approve tercatat.",
  "Click Cooldown (ms)": "Jeda Klik (ms)",
  "Click cooldown (ms)": "Jeda klik (ms)",
  "Extra Dangerous Keywords (comma-separated, never auto-clicked)":
    "Kata Kunci Berbahaya Tambahan (pisahkan koma, tidak pernah diklik otomatis)",
  "Extra high-risk keywords to block (comma-separated; never auto-click on a match)":
    "Kata kunci risiko tinggi tambahan untuk diblokir (pisahkan koma; tidak pernah klik otomatis kalau cocok)",
  "Background Check Interval (minutes, 0 = manual)": "Interval Cek Latar (menit, 0 = manual)",
  "Background check interval (minutes, 0 = manual only)": "Interval cek latar (menit, 0 = manual saja)",

  // Group chat
  "No group chats yet.": "Belum ada grup chat.",
  "Bring multiple Muse accounts and external agents into one collaborative group chat.":
    "Satukan banyak akun Muse dan agent eksternal dalam satu grup chat kolaboratif.",
  "Add multiple Muse accounts or external agents to one group chat to collaborate.":
    "Tambah banyak akun Muse atau agent eksternal ke satu grup chat untuk kolaborasi.",
  "Group Chats": "Grup Chat",
  "Group chat list": "Daftar grup chat",
  "Create a Multi-Account Muse Group Chat": "Buat Grup Chat Muse Multi-Akun",
  "Create a multi-account Muse group chat": "Buat grup chat Muse multi-akun",
  "Create Group Chat": "Buat Grup Chat",
  "New Group Chat": "Grup Chat Baru",
  "Edit Group Chat": "Ubah Grup Chat",
  "Delete group chat": "Hapus grup chat",
  "Group Chat Name": "Nama Grup Chat",
  "Group chat name": "Nama grup chat",
  "Select Members (Muse accounts and external API/CLI agents)":
    "Pilih Anggota (akun Muse dan agent API/CLI eksternal)",
  "Select group members (multiple Muse accounts and external API/CLI agents)":
    "Pilih anggota grup (banyak akun Muse dan agent API/CLI eksternal)",
  "No accounts or external agents available yet.": "Belum ada akun atau agent eksternal tersedia.",
  "No accounts or external agents available yet — add some first.":
    "Belum ada akun atau agent eksternal tersedia — tambah dulu.",
  "Save Group Chat": "Simpan Grup Chat",
  "Save group chat": "Simpan grup chat",
  "Workflow": "Alur Kerja",
  "Collaboration mode": "Mode kolaborasi",
  "Parallel": "Paralel",
  "Review": "Review",
  "Review Pipeline": "Alur Review",
  "Review flow": "Alur review",
  "A2A Relay": "Oper A2A",
  "A2A handoff": "Oper A2A",
  "Max Hops": "Maks Operan",
  "Handoff limit": "Batas operan",
  "@Everyone": "@Semua",
  "@All members": "@Semua anggota",
  "All Members": "Semua Anggota",
  "All target members reply in parallel": "Semua anggota tujuan membalas paralel",
  "1st drafts → middle review → last synthesizes": "Pertama membuat draf → tengah me-review → terakhir menyimpulkan",
  "Members can @mention each other to relay": "Anggota bisa saling @mention untuk mengoper",
  "Split tasks by mention": "Bagi tugas per mention",
  "Discord Bridge": "Jembatan Discord",
  "Telegram Bridge": "Jembatan Telegram",
  "Bot & chat": "Bot & chat",
  "Chat ID (only this chat is accepted)": "Chat ID (hanya chat ini yang diterima)",
  "Main bot & group channel": "Bot utama & channel grup",
  "Separate bot per Muse (optional)": "Bot terpisah per Muse (opsional)",
  "Status & log": "Status & log",
  "Sync @roles": "Sinkronkan @role",
  "Connect": "Hubungkan",
  "Disconnect": "Putuskan",
  "Channel ID": "ID Channel",
  "Group chat": "Grup chat",
  "Streaming replies (edit every ~2.5s)": "Balasan streaming (diedit tiap ~2,5 dtk)",
  "Ping requester when done": "Ping peminta saat selesai",
  "Pin Context": "Sematkan Konteks",
  "Pin Round": "Sematkan Ronde Ini",
  "@Muse Auto-Route": "@Muse Pilih Otomatis",
  "Send to Muse": "Kirim ke Muse",
  "Attach to Group": "Pasang ke Grup",
  "Add Member": "Tambah Anggota",
  "New Topic": "Topik Baru",
  "Shared Context": "Konteks Bersama",
  "Shared context": "Konteks bersama",
  "External Agents": "Agent Eksternal",
  "Add External Agent": "Tambah Agent Eksternal",
  "No external API or CLI agents added yet.": "Belum ada agent API atau CLI eksternal ditambahkan.",
  "External API / Local CLI Agents": "Agent API Eksternal / CLI Lokal",
  "External API / local CLI agent management": "Kelola agent API eksternal / CLI lokal",
  "Quick Fill:": "Isi Cepat:",
  "Quick fill:": "Isi cepat:",
  "Type": "Jenis",
  "OpenAI-Compatible API": "API Kompatibel OpenAI",
  "OpenAI-compatible API": "API kompatibel OpenAI",
  "Local CLI Tool": "Tool CLI Lokal",
  "Local CLI tool": "Tool CLI lokal",
  "Member Name": "Nama Anggota",
  "Member name": "Nama anggota",
  "CLI Command": "Perintah CLI",
  "CLI command": "Perintah CLI",
  "Working Directory (optional)": "Direktori Kerja (opsional)",
  "Working directory (optional)": "Direktori kerja (opsional)",
  "Shared Background Context (synced to all members)": "Konteks Latar Bersama (disinkronkan ke semua anggota)",
  "Shared background context (synced automatically to all group members)":
    "Konteks latar bersama (otomatis disinkronkan ke semua anggota grup)",
  "Attach from Global Skill Library:": "Pasang dari Pustaka Skill Global:",
  "Import from the global Skill library in one click:": "Impor dari pustaka Skill global sekali klik:",
  "No skills attached to this group yet. Pick one above.":
    "Belum ada skill terpasang di grup ini. Pilih satu di atas.",
  "This group chat has no skills attached yet — click the button above to import from the Skill library.":
    "Grup chat ini belum punya skill terpasang — klik tombol di atas untuk impor dari pustaka Skill.",
  "Group Knowledge, Skills & Roles": "Pengetahuan, Skill & Peran Grup",
  "Group chat knowledge base, skills & roles": "Basis pengetahuan, skill & peran grup chat",
  "Member Roles": "Peran Anggota",
  "Member roles": "Peran anggota",
  "Ask the group (⌘/Ctrl + Enter to send, @member or @Muse)…":
    "Tanya grup (⌘/Ctrl + Enter untuk kirim, @anggota atau @Muse)…",
  "Ask a group chat question (⌘/Ctrl + Enter to send, supports @member or @Muse)…":
    "Tulis pertanyaan grup chat (⌘/Ctrl + Enter untuk kirim, mendukung @anggota atau @Muse)…",
  "Queued…": "Antre…",
  "Sending…": "Mengirim…",
  "Generating…": "Menghasilkan…",
  "Failed": "Gagal",
  "Waiting for reply…": "Menunggu balasan…",
  "No description": "Tanpa deskripsi",

  // Skills & plugins
  "Skills": "Skill",
  "Plugins": "Plugin",
  "Extensions": "Ekstensi",
  "Skills Library": "Pustaka Skill",
  "Skill Library (SKILL.md Compatible)": "Pustaka Skill (Kompatibel SKILL.md)",
  "Muse Plugins": "Plugin Muse",
  "Muse plugin manager": "Pengelola plugin Muse",
  "Install Custom Plugin": "Pasang Plugin Kustom",
  "Install custom plugin": "Pasang plugin kustom",
  "Install Plugin JSON": "Pasang JSON Plugin",
  "Import Plugin File": "Impor File Plugin",
  "Import SKILL.md": "Impor SKILL.md",
  "Import .md": "Impor .md",
  "Scan Folder": "Pindai Folder",
  "Scan Local Folder": "Pindai Folder Lokal",
  "Cross-Account Sync": "Sinkron Antar-Akun",
  "Skill & MCP Sync": "Sinkron Skill & MCP",
  "Audit Active Account": "Inventaris Akun Aktif",
  "From Plugin": "Dari Plugin",
  "Included with plugin": "Termasuk plugin",
  "Built-in Presets:": "Preset Bawaan:",
  "Built-in presets:": "Preset bawaan:",
  "Directory:": "Direktori:",
  "No matching skills.": "Tidak ada skill yang cocok.",
  "Built-in": "Bawaan",
  "Custom": "Kustom",
  "Edit Skill": "Ubah Skill",
  "New Custom Skill": "Skill Kustom Baru",
  "Skill Name": "Nama Skill",
  "Skill name": "Nama skill",
  "Slash Trigger (/slug)": "Pemicu Slash (/slug)",
  "Slash trigger (/slug)": "Pemicu slash (/slug)",
  "Category": "Kategori",
  "Scope": "Cakupan",
  "Global (Muse + Group Chat)": "Global (Chat Muse + Grup Chat)",
  "Global (Muse chats + group chats)": "Global (chat Muse + grup chat)",
  "Muse Chat Only": "Chat Muse Saja",
  "Muse chats only": "Chat Muse saja",
  "Group Chat Only": "Grup Chat Saja",
  "Group chats only": "Grup chat saja",
  "Short Description": "Deskripsi Singkat",
  "Short description": "Deskripsi singkat",
  "Save Skill": "Simpan Skill",
  "Install Custom Muse Plugin (JSON Manifest)": "Pasang Plugin Muse Kustom (Manifest JSON)",
  "Install a custom Muse plugin (JSON manifest)": "Pasang plugin Muse kustom (manifest JSON)",
  "Fill Example Plugin": "Isi Contoh Plugin",
  "Insert sample plugin": "Masukkan contoh plugin",
  "Validate & Install": "Validasi & Pasang",
  "Validate & install": "Validasi & pasang",
  "Export SKILL.md": "Ekspor SKILL.md",
  "Export Plugin JSON": "Ekspor JSON Plugin",
  "Export plugin JSON": "Ekspor JSON plugin",
  "Uninstall Plugin": "Copot Plugin",
  "Uninstall plugin": "Copot plugin",
  "Custom CSS Injected into Muse Pages": "CSS Kustom Disuntikkan ke Halaman Muse",
  "Custom CSS injected into Muse pages": "CSS kustom disuntikkan ke halaman Muse",
  "Search skills by name / slug / category…": "Cari skill berdasarkan nama / slug / kategori…",
  "Search by skill name / slug / category…": "Cari berdasarkan nama skill / slug / kategori…",
  "Tips": "Tips",
  "Quick Actions": "Aksi Cepat",

  // Backup & sync
  "Encrypted Backup & Cloud Sync": "Backup Terenkripsi & Sinkron Cloud",
  "Encrypted backup & cloud sync": "Backup terenkripsi & sinkron cloud",
  "Encrypted Backup & Cross-Device Sync": "Backup Terenkripsi & Sinkron Antar-Perangkat",
  "All account cookies, proxies, group chats, skills, and plugins are encrypted locally with AES-256-GCM.":
    "Semua cookie akun, proxy, grup chat, skill, dan plugin dienkripsi lokal dengan AES-256-GCM.",
  "All account cookies, proxy settings, group chat history, and Skills/plugins are protected with local AES-256-GCM end-to-end encryption.":
    "Semua cookie akun, pengaturan proxy, riwayat grup chat, dan Skill/plugin dilindungi enkripsi ujung-ke-ujung AES-256-GCM lokal.",
  "Passphrase is used locally for PBKDF2-SHA256 key derivation and never uploaded. Imports merge incrementally.":
    "Kata sandi hanya dipakai lokal untuk derivasi kunci PBKDF2-SHA256 dan tidak pernah diunggah. Impor menggabung bertahap.",
  "The passphrase is only used locally for PBKDF2-SHA256 key derivation and encryption — it is never uploaded. Import merges incrementally and never overwrites existing local data.":
    "Kata sandi hanya dipakai lokal untuk derivasi kunci PBKDF2-SHA256 dan enkripsi — tidak pernah diunggah. Impor menggabung bertahap dan tidak menimpa data lokal yang ada.",
  "Encryption / Decryption Passphrase (min 4 chars)": "Kata Sandi Enkripsi / Dekripsi (min 4 karakter)",
  "Encryption / decryption passphrase (at least 4 characters)":
    "Kata sandi enkripsi / dekripsi (minimal 4 karakter)",
  "Enter custom passphrase…": "Masukkan kata sandi kustom…",
  "Enter a custom passphrase…": "Masukkan kata sandi kustom…",
  "Local Encrypted Backup (.musebackup)": "Backup Terenkripsi Lokal (.musebackup)",
  "Local encrypted backup file (.musebackup)": "File backup terenkripsi lokal (.musebackup)",
  "Export Encrypted Backup": "Ekspor Backup Terenkripsi",
  "Export encrypted backup": "Ekspor backup terenkripsi",
  "Import Encrypted Backup": "Impor Backup Terenkripsi",
  "Import & Merge": "Impor & Gabung",
  "Import & merge incrementally": "Impor & gabung bertahap",
  "Plain cookies backup (JSON)": "Backup cookie polos (JSON)",
  "Export all cookies": "Ekspor semua cookie",
  "Import backup": "Impor backup",
  "WebDAV E2EE Cloud Sync": "Sinkron Cloud WebDAV E2EE",
  "WebDAV end-to-end encrypted cloud sync": "Sinkron cloud WebDAV terenkripsi ujung-ke-ujung",
  "Compatible with Nextcloud, Jianguoyun, AList/OpenList, and NAS WebDAV (HTTPS required for public endpoints).":
    "Kompatibel dengan WebDAV Nextcloud, Jianguoyun, AList/OpenList, dan NAS (HTTPS wajib untuk endpoint publik).",
  "Compatible with standard WebDAV services such as Nutstore, Nextcloud, AList / OpenList, and NAS (HTTPS required on public networks, HTTP allowed on LAN).":
    "Kompatibel dengan layanan WebDAV standar seperti Nutstore, Nextcloud, AList / OpenList, dan NAS (HTTPS wajib di jaringan publik, HTTP boleh di LAN).",
  "WebDAV Directory URL": "URL Direktori WebDAV",
  "WebDAV directory URL": "URL direktori WebDAV",
  "Username": "Nama pengguna",
  "App Password": "Kata Sandi Aplikasi",
  "App password": "Kata sandi aplikasi",
  "Sync Filename": "Nama File Sinkron",
  "Sync file name": "Nama file sinkron",
  "Encrypt & Upload": "Enkripsi & Unggah",
  "Encrypt & upload": "Enkripsi & unggah",
  "Pull & Merge": "Tarik & Gabung",
  "Pull & merge": "Tarik & gabung",
  "Migrate from Legacy Chrome Extension": "Migrasi dari Ekstensi Chrome Lama",
  "Migrate from the legacy Chrome extension": "Migrasi dari ekstensi Chrome lama",
  "Import Legacy JSON": "Impor JSON Lama",
  "Import legacy extension JSON": "Impor JSON ekstensi lama",
  "Sign In or Import Muse Account": "Login atau Impor Akun Muse",
  "Migrate Legacy Backup": "Migrasi Backup Lama",

  // Phone Link / relay
  "Mobile Relay · Muse Relay": "Phone Link · Muse Relay",
  "Phone Link · Muse Relay": "Phone Link · Muse Relay",
  "Mobile Relay (Muse Relay)": "Phone Link (Muse Relay)",
  "Not enabled": "Belum aktif",
  "Starting LAN relay server…": "Menyalakan server relay LAN…",
  "Starting LAN service…": "Menyalakan layanan LAN…",
  "Enable Mobile Remote Connection": "Aktifkan Koneksi Jarak Jauh HP",
  "Enable remote connection from your phone": "Aktifkan koneksi jarak jauh dari HP",
  "Scan the QR code on your phone to control all desktop Muse accounts and group chats over E2EE.":
    "Scan kode QR pakai HP untuk mengontrol semua akun Muse dan grup chat desktop lewat E2EE.",
  "While the computer stays on, scan the QR code with your phone browser to control all Muse accounts and group chats like an app":
    "Selama komputer menyala, scan kode QR pakai browser HP untuk mengontrol semua akun Muse dan grup chat seperti aplikasi",
  "LAN / Tailscale Direct": "Langsung LAN / Tailscale",
  "LAN / Tailscale direct": "Langsung LAN / Tailscale",
  "Public E2EE Relay (4G/5G)": "Relay E2EE Publik (4G/5G)",
  "Public encrypted relay (4G/5G)": "Relay terenkripsi publik (4G/5G)",
  "Scan with phone camera (Add to Home Screen for PWA)":
    "Scan pakai kamera HP (Tambah ke Layar Utama untuk PWA)",
  "Scan with your phone camera to use (can be added to the Home Screen)":
    "Scan pakai kamera HP untuk memakai (bisa ditambah ke Layar Utama)",
  "Copy Pairing URL": "Salin URL Pairing",
  "Copy pairing link": "Salin tautan pairing",
  "Preview in Browser": "Pratinjau di Browser",
  "Preview in this computer's browser": "Pratinjau di browser komputer ini",
  "Enable the toggle above to generate a LAN / Tailscale pairing QR code.":
    "Aktifkan tombol di atas untuk membuat kode QR pairing LAN / Tailscale.",
  "After clicking “Enable now” above, a LAN / Tailscale QR pairing code will be generated automatically.":
    "Setelah klik “Aktifkan sekarang” di atas, kode QR pairing LAN / Tailscale akan dibuat otomatis.",
  "Listen Port": "Port Dengar",
  "Listen port": "Port dengar",
  "Apply Port": "Terapkan Port",
  "Apply port": "Terapkan port",
  "Phone and computer must be on the same Wi-Fi or Tailscale network":
    "HP dan komputer harus di Wi-Fi atau jaringan Tailscale yang sama",
  "Your phone must be on the same Wi-Fi or Tailscale virtual LAN as your computer":
    "HP kamu harus di Wi-Fi atau LAN virtual Tailscale yang sama dengan komputer",
  "Cloudflare Worker Relay URL (AES-256-GCM E2EE; server never sees plaintext)":
    "URL Relay Cloudflare Worker (E2EE AES-256-GCM; server tidak pernah melihat teks asli)",
  "Cloudflare Worker relay address (AES-256-GCM end-to-end encryption — the server cannot see plaintext)":
    "Alamat relay Cloudflare Worker (enkripsi ujung-ke-ujung AES-256-GCM — server tidak bisa melihat teks asli)",
  "Save & Connect": "Simpan & Hubungkan",
  "Save & connect": "Simpan & hubungkan",
  "View 1-min Deploy Guide": "Lihat Panduan Deploy 1 Menit",
  "See the 1-minute deploy guide": "Lihat panduan deploy 1 menit",
  "Diagnose": "Diagnosis",
  "Diagnose now": "Diagnosis sekarang",
  "Cause:": "Penyebab:",
  "Fix:": "Perbaikan:",
  "Copy Command": "Salin Perintah",
  "Copy command": "Salin perintah",
  "4G / 5G Public E2EE Pairing QR": "QR Pairing E2EE Publik 4G / 5G",
  "4G / 5G public end-to-end encrypted pairing code": "Kode pairing terenkripsi ujung-ke-ujung publik 4G / 5G",
  "Encryption keys stay only in the QR code and your devices; relay only forwards ciphertext.":
    "Kunci enkripsi hanya ada di kode QR dan perangkatmu; relay hanya meneruskan teks sandi.",
  "Encryption keys are stored only in the QR code and on local devices; the relay server only forwards ciphertext.":
    "Kunci enkripsi hanya disimpan di kode QR dan perangkat lokal; server relay hanya meneruskan teks sandi.",
  "Copy Public Pairing URL": "Salin URL Pairing Publik",
  "Copy public pairing link": "Salin tautan pairing publik",
  "Enter your Cloudflare Worker URL and enable relay to generate the public E2EE QR code.":
    "Masukkan URL Cloudflare Worker dan aktifkan relay untuk membuat kode QR E2EE publik.",
  "Reset Pairing Secret": "Reset Kunci Pairing",
  "Reset pairing key": "Reset kunci pairing",
  "Immediately revoke old QR codes and paired phones": "Segera cabut kode QR lama dan HP terpairing",
  "Immediately invalidate the old QR code and paired phones":
    "Segera batalkan kode QR lama dan HP terpairing",
  "Running · Click to stop": "Berjalan · Klik untuk berhenti",
  "Enabled · Click to disable": "Aktif · Klik untuk nonaktifkan",
  "Enable Now": "Aktifkan Sekarang",
  "Enable now": "Aktifkan sekarang",
  "Testing…": "Menguji…",
  "Test Relay": "Tes Relay",
  "Test relay": "Tes relay",
  "Recheck": "Cek Ulang",
  "Connecting to public relay…": "Menghubungkan ke relay publik…",
  "Connecting to the public relay…": "Menghubungkan ke relay publik…",
  "Relay URL not configured": "URL relay belum diatur",
  "No relay address entered": "Alamat relay belum dimasukkan",
  "Stopped": "Berhenti",
  "Running": "Berjalan",
  "Failed to generate QR code": "Gagal membuat kode QR",

  // Downloads & update modal
  "No downloads yet": "Belum ada unduhan",
  "No download history": "Tidak ada riwayat unduhan",
  "Downloads · Saved to Downloads folder": "Unduhan · Tersimpan di folder Unduhan",
  "Download manager · Saved to the “Downloads” folder": "Pengelola unduhan · Tersimpan di folder “Unduhan”",
  "Clear Finished": "Bersihkan yang Selesai",
  "Clear finished": "Bersihkan yang selesai",
  "Open Downloads Folder": "Buka Folder Unduhan",
  "Open downloads folder": "Buka folder unduhan",
  "View downloads & files": "Lihat unduhan & file",
  "View download progress and files": "Lihat progres unduhan dan file",
  "View recent downloads": "Lihat unduhan terakhir",
  "View recently downloaded files": "Lihat file yang baru diunduh",
  "Software Update · Muse Switcher": "Update Perangkat Lunak · Muse Switcher",
  "Software update · Muse Switcher": "Update perangkat lunak · Muse Switcher",
  "⚠️ Auto-update failed (not restarted)": "⚠️ Update otomatis gagal (tidak restart)",
  "Open GitHub": "Buka GitHub",
  "Go to GitHub": "Ke GitHub",
  "Later": "Nanti",
  "Got It": "Mengerti",
  "Got it": "Mengerti",
  "Retry Auto-Update": "Coba Lagi Update Otomatis",
  "Retry auto-update": "Coba lagi update otomatis",
  "Update & Restart Now": "Update & Restart Sekarang",
  "Update automatically & restart now": "Update otomatis & restart sekarang",
  "Network interrupted; download incomplete": "Jaringan terputus; unduhan tidak selesai",
  "Network connection interrupted, download incomplete": "Koneksi jaringan terputus, unduhan tidak selesai",
  "Checking for updates…": "Mengecek update…",
  "Auto-updating…": "Update otomatis…",

  // Common buttons & dialog labels
  "Cancel": "Batal",
  "Confirm": "Konfirmasi",
  "Save": "Simpan",
  "Close": "Tutup",
  "Delete": "Hapus",
  "Edit": "Ubah",
  "New": "Baru",
  "Import": "Impor",
  "Clear": "Bersihkan",
  "Send": "Kirim",
  "Retry": "Coba Lagi",
  "Copy": "Salin",
  "Remove": "Hapus",
  "Done": "Selesai",
  "Add Prompt": "Tambah Prompt",
  "Edit Prompt Name": "Ubah Nama Prompt",
  "Edit prompt name": "Ubah nama prompt",
  "New Prompt Name": "Nama Prompt Baru",
  "New prompt name": "Nama prompt baru",
  "Prompt Content (click pill to insert, Shift+Click to send immediately)":
    "Isi Prompt (klik pil untuk sisipkan, Shift+Klik untuk kirim langsung)",
  "Prompt content (click the pill to insert into the Muse input box, Shift+Click to send directly)":
    "Isi prompt (klik pil untuk sisipkan ke kotak ketik Muse, Shift+Klik untuk kirim langsung)",
  "No quick prompts yet. Add one below.": "Belum ada prompt cepat. Tambah satu di bawah.",
  "No quick prompts yet — add one below.": "Belum ada prompt cepat — tambah satu di bawah.",
  "Insert into active Muse composer": "Sisipkan ke kotak ketik Muse aktif",
  "Insert into the current Muse chat box": "Sisipkan ke kotak chat Muse saat ini",
  "Reveal in Explorer": "Tampilkan di Explorer",
  "Reveal in Finder": "Tampilkan di Finder",
  "Unknown error": "Kesalahan tidak diketahui",
  "Cancelled": "Dibatalkan",
  "Preparing…": "Menyiapkan…",
  "Error": "Kesalahan",
  "Signed in · Syncing email & quota…": "Sudah login · Menyinkronkan email & kuota…",
  "Signed in (click mail icon to detect email)": "Sudah login (klik ikon email untuk deteksi email)",
  "Account not found": "Akun tidak ditemukan",
  "Account view unavailable": "Tampilan akun tidak tersedia",
  "Account container not ready": "Kontainer akun belum siap",
  "Missing target account ID": "ID akun tujuan hilang",
  "No Muse account selected": "Tidak ada akun Muse terpilih",
  "Select and open a Muse account first": "Pilih dan buka akun Muse dulu",
  "Injection failed": "Suntikan gagal",
  "Port must be between 1024 and 65535": "Port harus antara 1024 dan 65535",
  "Enter a relay URL first": "Masukkan URL relay dulu",
  "Connectivity check failed": "Cek konektivitas gagal",
  "Copied fix command to clipboard": "Perintah perbaikan tersalin ke clipboard",
  "Fix command copied to clipboard": "Perintah perbaikan tersalin ke clipboard",
  "Copied LAN pairing URL": "URL pairing LAN tersalin",
  "LAN pairing link copied": "Tautan pairing LAN tersalin",
  "Copied public E2EE pairing URL": "URL pairing E2EE publik tersalin",
  "Public encrypted pairing link copied": "Tautan pairing terenkripsi publik tersalin",
  "Testing latency…": "Menguji latensi…",
  "External agent added": "Agent eksternal ditambahkan",
  "Group knowledge & skills saved": "Pengetahuan & skill grup tersimpan",
  "Skill saved": "Skill tersimpan",
  "Muse account deleted": "Akun Muse dihapus",
  "Quick prompt deleted": "Prompt cepat dihapus",
  "Opened Meta Account Center (email will sync automatically)":
    "Pusat Akun Meta dibuka (email akan sinkron otomatis)",
  "Pairing secret reset — re-scan QR on previously paired devices":
    "Kunci pairing direset — scan ulang QR di perangkat yang sudah terpairing",
  "Pinned to shared context": "Disematkan ke konteks bersama",
  "Site adapter overrides updated": "Override adapter situs diperbarui",
  "Restored default Muse site adapter rules": "Aturan adapter situs Muse default dipulihkan",
  "Synced current account quota, avatar & status": "Kuota, avatar & status akun saat ini tersinkron",
  "Syncing quota, email & status across all accounts…": "Menyinkronkan kuota, email & status semua akun…",
  "Copied current Muse page URL": "URL halaman Muse saat ini tersalin",
  "Deleted account and its isolated data directory": "Akun dan direktori data terisolasinya dihapus",
  "No valid JSON array found": "Array JSON valid tidak ditemukan",
  "No valid Skill/MCP JSON array found in latest reply.":
    "Array JSON Skill/MCP valid tidak ditemukan di balasan terakhir.",
  "Parse & Import": "Urai & Impor",
  "Paste JSON code block returned by Muse…": "Tempel blok kode JSON dari Muse…",
  "Audit prompt sent. Click 'Import Latest Reply' once Muse finishes.":
    "Prompt inventaris terkirim. Klik 'Impor Balasan Terakhir' setelah Muse selesai.",
  "Could not read latest reply. You can paste JSON manually.":
    "Tidak bisa membaca balasan terakhir. Kamu bisa tempel JSON manual.",
  "Failed to send audit prompt": "Gagal mengirim prompt inventaris",
  "Failed to fill sync prompt": "Gagal mengisi prompt sinkron",
  "Privacy PIN lock disabled": "Kunci PIN privasi dimatikan",
  "Privacy PIN saved": "PIN privasi tersimpan",
  "Enter 4–8 digit PIN": "Masukkan PIN 4–8 digit",
  "Enter a 4–8 digit numeric PIN": "Masukkan PIN angka 4–8 digit",
  "Confirm PIN": "Konfirmasi PIN",
  "Save PIN": "Simpan PIN",
  "PIN codes do not match": "Kode PIN tidak cocok",
  "Scanning warm accounts for scheduled tasks…": "Memindai akun aktif untuk tugas terjadwal…",
  "No idle background WebViews to free": "Tidak ada WebView latar diam untuk dibebaskan",
  "Export every account's name and cookies to a single plain JSON file, or restore accounts from such a file. Unlike the encrypted backup above, this file is not protected by a passphrase — treat it like a password and do not share it.": "Ekspor nama dan cookie semua akun ke satu file JSON polos, atau pulihkan akun dari file seperti itu. Berbeda dengan backup terenkripsi di atas, file ini tidak dilindungi kata sandi — perlakukan seperti kata sandi dan jangan dibagikan.",
  "There is no global switch. Open an account's Configure dialog and choose Off, Filtered or Full for that account only; its card then shows the mode badge, and the account is watched in the background even if you never open its chat. Only exact one-time “Allow”/“Approve” buttons on standard tool-approval cards are clicked, and “Always allow” is never clicked in either mode. Filtered keeps payment/purchase, sending email or messages to people, pure deletes, password/credential/security changes and anything ambiguous manual, while publish/post/upload/schedule cards pass. Full allows every standard one-time Allow card, including payment, deletes and passwords. The setting is local to this device and is not included in cookie backups or sync.": "Tidak ada sakelar global. Buka dialog Atur akun dan pilih Mati, Terfilter, atau Penuh hanya untuk akun itu; kartunya lalu menampilkan badge mode, dan akun diawasi di latar walau chat-nya tidak pernah kamu buka. Hanya tombol “Allow”/“Approve” sekali pakai yang persis pada kartu persetujuan tool standar yang diklik, dan “Always allow” tidak pernah diklik di mode mana pun. Terfilter membuat pembayaran/pembelian, pengiriman email atau pesan ke orang, hapus murni, perubahan kata sandi/kredensial/keamanan, dan apa pun yang ambigu tetap manual, sementara kartu publish/post/upload/jadwal lolos. Penuh mengizinkan semua kartu Allow sekali pakai standar, termasuk pembayaran, hapus, dan kata sandi. Pengaturan ini lokal di perangkat ini dan tidak termasuk dalam backup cookie atau sinkron.",
  "Off by default. The account is watched in the background even if you never open its chat. “Always allow” (permanent permission) is never clicked in either mode. Local to this device; not in backups or sync. Importing cookies or clearing the session turns it back off.": "Mati secara default. Akun diawasi di latar walau chat-nya tidak pernah kamu buka. “Always allow” (izin permanen) tidak pernah diklik di mode mana pun. Lokal di perangkat ini; tidak ada di backup atau sinkron. Impor cookie atau membersihkan sesi mematikannya lagi.",
  "Ordinary tool approvals are clicked automatically, including publish/post/upload/schedule-content cards. Payment/purchase, sending email or messages to people, pure deletes, password/credential/security changes and anything ambiguous stay manual. Detection is text-based and cannot be perfect.": "Persetujuan tool biasa diklik otomatis, termasuk kartu publish/post/upload/jadwal konten. Pembayaran/pembelian, pengiriman email atau pesan ke orang, hapus murni, perubahan kata sandi/kredensial/keamanan, dan apa pun yang ambigu tetap manual. Deteksi berbasis teks dan tidak bisa sempurna.",
  "Warning: EVERY standard one-time “Allow”/“Approve” card is clicked automatically, whatever the task — including payments, deleting data and password/credential use. Nothing waits for you except “Always allow”, which is still never clicked. Only choose this for an account where you fully accept that.": "Peringatan: SEMUA kartu “Allow”/“Approve” sekali pakai standar diklik otomatis, apa pun tugasnya — termasuk pembayaran, menghapus data, dan pemakaian kata sandi/kredensial. Tidak ada yang menunggu kamu kecuali “Always allow”, yang tetap tidak pernah diklik. Pilih ini hanya untuk akun yang risikonya benar-benar kamu terima.",
  "Select a": "Pilih",
  "file exported by the legacy extension to migrate all accounts and sign-in state into isolated desktop containers in one click.": "yang diekspor ekstensi lama untuk migrasi semua akun dan status login ke kontainer desktop terisolasi sekali klik.",
};

const ID_REGEX_RULES: Array<[RegExp, string]> = [
  [/^Current version v([\d.]+)$/, "Versi saat ini v$1"],
  [/^Current v([\d.]+)$/, "Saat ini v$1"],
  [/^Latest v([\d.]+)$/, "Terbaru v$1"],
  [/^New version v([\d.]+)$/, "Versi baru v$1"],
  [/^New v([\d.]+)$/, "Baru v$1"],
  [/^Updating (\d+)%$/, "Memperbarui $1%"],
  [/^Installer ~(.+)$/, "Penginstal ~$1"],
  [/^You're up to date \(v([\d.]+)\)$/, "Sudah versi terbaru (v$1)"],
  [/^New version v([\d.]+) available$/, "Versi baru v$1 tersedia"],
  [/^Updating to v([\d.]+), app will restart automatically…$/,
    "Memperbarui ke v$1, aplikasi akan restart otomatis…"],
  [/^Update check failed: (.+)$/, "Cek update gagal: $1"],
  [/^(\d+) accounts · (\d+) warm$/, "$1 akun · $2 aktif"],
  [/^(\d+) accounts$/, "$1 akun"],
  [/^(\d+) account\(s\) awaiting approval$/, "$1 akun menunggu persetujuan"],
  [/^(\d+) account\(s\) awaiting approval: (.+)$/, "$1 akun menunggu persetujuan: $2"],
  [/^(\d+) accounts awaiting confirmation — expand the sidebar to review$/,
    "$1 akun menunggu konfirmasi — buka sidebar untuk meninjau"],
  [/^(\d+) account\(s\) currently marked \((\d+) Filtered, (\d+) Full\)\.$/,
    "$1 akun saat ini ditandai ($2 Terfilter, $3 Penuh)."],
  [/^Recent auto-approvals: (.+)$/, "Auto-approve terakhir: $1"],
  [/^Proxy saved · (.+)$/, "Proxy tersimpan · $1"],
  [/^Proxy applying… · (.+)$/, "Proxy menerapkan… · $1"],
  [/^Proxy on · (.+)$/, "Proxy terpasang · $1"],
  [/^Proxy active · (.+)$/, "Proxy aktif · $1"],
  [/^Proxy NOT in effect · (.+)$/, "Proxy TIDAK berlaku · $1"],
  [/^Proxy error · (.+)$/, "Proxy error · $1"],
  [/^Auto-approve FULL: (.+)$/, "Auto-approve PENUH: $1"],
  [/^Auto-approve Filtered: (.+)$/, "Auto-approve Terfilter: $1"],
  [/^(\d+)d left$/, "sisa $1 hari"],
  [/^(\d+)h left$/, "sisa $1 jam"],
  [/^(\d+)% used$/, "terpakai $1%"],
  [/^·\s*(\d+)% used$/, "· terpakai $1%"],
  [/^(\d+)% used \((.+) left\)$/, "terpakai $1% (sisa $2)"],
  [/^Free (\d+)%$/, "Gratis $1%"],
  [/^Pro (\d+)%$/, "Pro $1%"],
  [/^Basic (\d+)%$/, "Dasar $1%"],
  [/^Team (\d+)%$/, "Tim $1%"],
  [/^Extra (\d+)%$/, "Ekstra $1%"],
  [/^Base full · Extra (\d+)%$/, "Kuota dasar penuh · Ekstra $1%"],
  [/^Weekly reset: (.+)$/, "Reset mingguan: $1"],
  [/^(\d+) members$/, "$1 anggota"],
  [/^(\d+) hops$/, "$1 operan"],
  [/^(\d+) messages · (.+)$/, "$1 pesan · $2"],
  [/^(\d+) skills enabled$/, "$1 skill aktif"],
  [/^(\d+) groups · (\d+) external$/, "$1 grup · $2 eksternal"],
  [/^Knowledge & Skills \((\d+)\)$/, "Pengetahuan & Skill ($1)"],
  [/^Group Skills \((\d+)\)$/, "Skill Grup ($1)"],
  [/^Configure Plugin: (.+)$/, "Atur Plugin: $1"],
  [/^Auto-route: (.+)$/, "Pilih otomatis: $1"],
  [/^● LAN Relay Running \(Port (\d+)\)$/, "● Relay LAN Berjalan (Port $1)"],
  [/^● LAN service running \(port (\d+)\)$/, "● Layanan LAN berjalan (port $1)"],
  [/^● Public encrypted relay connected · (\d+) phones online$/,
    "● Relay terenkripsi publik terhubung · $1 HP online"],
  [/^● Public E2EE Relay Connected$/, "● Relay E2EE Publik Terhubung"],
  [/^Every (\d+) minutes$/, "Setiap $1 menit"],
  [/^Expand \/ collapse sidebar \((.+)\)$/, "Buka / tutup sidebar ($1)"],
  [/^Split View \((.+)\)$/, "Tampilan Belah ($1)"],
  [/^Synced quota & status for all (\d+) account\(s\)$/,
    "Kuota & status semua $1 akun tersinkron"],
  [/^Cleared session and imported (\d+) cookies for "(.+)"$/,
    'Sesi dibersihkan dan $1 cookie diimpor untuk "$2"'],
  [/^Deleted account "(.+)"$/, 'Akun "$1" dihapus'],
  [/^Cleared session for "(.+)" — please sign in again$/,
    'Sesi "$1" dibersihkan — silakan login lagi'],
  [/^Copied (\d+) cookies \((.+)\)$/, "$1 cookie tersalin ($2)"],
  [/^Switched to best-quota account "(.+)"$/, 'Pindah ke akun kuota terbanyak "$1"'],
  [/^Switched to "(.+)" and inserted recent context into composer$/,
    'Pindah ke "$1" dan konteks terakhir disisipkan ke kotak ketik'],
  [/^Saved quick prompt "(.+)"$/, 'Prompt cepat "$1" tersimpan'],
  [/^Exported (\d+) messages to (.+)$/, "$1 pesan diekspor ke $2"],
  [/^Imported (\d+) SKILL\.md file\(s\)$/, "$1 file SKILL.md diimpor"],
  [/^Exported (.+)$/, "Diekspor $1"],
  [/^Attached "(.+)" to group "(.+)"$/, '"$1" dipasang ke grup "$2"'],
  [/^Saved plugin "(.+)" configuration$/, 'Konfigurasi plugin "$1" tersimpan'],
  [/^Installed plugin "(.+)"$/, 'Plugin "$1" terpasang'],
  [/^Exported plugin "(.+)"$/, 'Plugin "$1" diekspor'],
  [/^Uninstalled plugin "(.+)"$/, 'Plugin "$1" dicopot'],
  [/^Webhook "(.+)" succeeded$/, 'Webhook "$1" berhasil'],
  [/^Encrypted & exported (\d+) account\(s\)$/, "$1 akun terenkripsi & diekspor"],
  [/^Import complete: \+(\d+) account\(s\), \+(\d+) skill\(s\)$/,
    "Impor selesai: +$1 akun, +$2 skill"],
  [/^Migrated (\d+) Muse account\(s\) from legacy Chrome extension$/,
    "$1 akun Muse dimigrasi dari ekstensi Chrome lama"],
  [/^Encrypted & uploaded (\d+) account\(s\) to WebDAV$/,
    "$1 akun terenkripsi & diunggah ke WebDAV"],
  [/^WebDAV pull complete: \+(\d+) account\(s\)$/, "Tarik WebDAV selesai: +$1 akun"],
  [/^Loading isolated Muse workspace for "(.+)"…$/,
    'Memuat ruang kerja Muse terisolasi untuk "$1"…'],
  [/^Loading the dedicated Muse session container for “(.+)”…$/,
    "Memuat kontainer sesi Muse khusus untuk “$1”…"],
  [/^"(.+)" awaiting approval$/, '"$1" menunggu persetujuan'],
  [/^Freed (\d+) background WebView\(s\)$/, "$1 WebView latar dibebaskan"],
  [/^Sent "(.+)" to both split panes$/, '"$1" terkirim ke dua panel belah'],
  [/^Sent "(.+)"$/, '"$1" terkirim'],
  [/^Inserted "(.+)" into both split panes$/, '"$1" disisipkan ke dua panel belah'],
  [/^Inserted skill "(.+)" into both split panes$/, 'Skill "$1" disisipkan ke dua panel belah'],
  [/^Inserted skill "(.+)" into composer$/, 'Skill "$1" disisipkan ke kotak ketik'],
  [/^Inserted "(.+)" into composer$/, '"$1" disisipkan ke kotak ketik'],
  [/^Inserted '(.+)'$/, "'$1' disisipkan"],
  [/^Filled (\d+) capabilities into target account composer$/,
    "$1 kemampuan diisi ke kotak ketik akun tujuan"],
  [/^Filled '(.+)' sync prompt into target account$/,
    "Prompt sinkron '$1' diisi ke akun tujuan"],
  [/^Imported (\d+) capabilities from (.+)$/, "$1 kemampuan diimpor dari $2"],
  [/^Imported (\d+) shared capabilities$/, "$1 kemampuan bersama diimpor"],
  [/^Synced to (\d+)$/, "Tersinkron ke $1"],
  [/^(\d+) pending$/, "$1 menunggu"],
  [/^Save applies immediately — the account reloads through the new proxy.*Windows note:.*$/, "Simpan langsung berlaku — akun dimuat ulang lewat proxy baru (login tetap, popup ditutup), tanpa restart aplikasi, dan badge-nya menampilkan IP keluar terverifikasi. Proxy mati menampilkan error, bukan diam-diam memakai IP aslimu. Catatan Windows: WebView2 tidak bisa mengirim nama pengguna/kata sandi proxy, jadi proxy terautentikasi akan gagal di tampilan akun walau Tes koneksi (yang memakai kredensial) bilang terjangkau — pakai proxy whitelist IP atau tanpa auth di Windows."],
  [/^Save applies immediately — the account reloads through the new proxy.*$/, "Simpan langsung berlaku — akun dimuat ulang lewat proxy baru (login tetap, popup ditutup), tanpa restart aplikasi, dan badge-nya menampilkan IP keluar terverifikasi. Proxy mati menampilkan error, bukan diam-diam memakai IP aslimu."],
];

export function translateEnToId(raw: string): string {
  if (!raw) return raw;
  // Hardcoded Chinese strings first go through the zh -> en pass.
  const en = /[\u4e00-\u9fff]/.test(raw) ? translateZhToEn(raw) : raw;
  const trimmed = en.trim();
  if (!trimmed) return en;
  const exact = ID_PHRASES[trimmed];
  if (exact) return en.replace(trimmed, exact);
  for (const [pattern, replacement] of ID_REGEX_RULES) {
    if (pattern.test(trimmed)) {
      return en.replace(trimmed, trimmed.replace(pattern, replacement));
    }
  }
  return en;
}

export type DomLang = "en-US" | "id-ID";

export function translateForDomLang(raw: string, lang: DomLang): string {
  return lang === "id-ID" ? translateEnToId(raw) : translateZhToEn(raw);
}

export function pickLocalizedReleaseNotes(
  raw: string,
  lang: "zh-CN" | "en-US" | "id-ID"
): string {
  const text = (raw || "").trim();
  if (!text) return "";
  const enMatch = text.match(/(?:^|\n)#{1,3}\s*English\s*\n([\s\S]*?)(?=\n#{1,3}\s|$)/i);
  const zhMatch = text.match(/(?:^|\n)#{1,3}\s*中文\s*\n([\s\S]*?)(?=\n#{1,3}\s|$)/);
  const idMatch = text.match(
    /(?:^|\n)#{1,3}\s*(?:Bahasa Indonesia|Indonesia)\s*\n([\s\S]*?)(?=\n#{1,3}\s|$)/i
  );
  if (lang === "id-ID" && idMatch?.[1]?.trim()) return idMatch[1].trim();
  // Indonesian falls back to the English section (same rule as bi()).
  if ((lang === "en-US" || lang === "id-ID") && enMatch?.[1]?.trim()) return enMatch[1].trim();
  if (lang === "zh-CN" && zhMatch?.[1]?.trim()) return zhMatch[1].trim();
  return text;
}

export function applyDomI18nPass(root: HTMLElement, lang: DomLang): void {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  let node: Node | null = walker.nextNode();
  while (node) {
    const parent = node.parentElement;
    if (parent && !SKIP_TAGS.has(parent.tagName) && !parent.closest('[data-no-i18n="1"]')) {
      const val = node.nodeValue;
      // English pass only needs to touch Chinese text; the Indonesian pass
      // translates the English UI text (and any leftover Chinese via en).
      if (val && (lang === "id-ID" ? /[A-Za-z\u4e00-\u9fff]/.test(val) : /[\u4e00-\u9fff]/.test(val))) {
        const next = translateForDomLang(val, lang);
        if (next !== val) node.nodeValue = next;
      }
    }
    node = walker.nextNode();
  }

  root.querySelectorAll<HTMLElement>("[placeholder], [title], [aria-label]").forEach((el) => {
    if (el.closest('[data-no-i18n="1"]')) return;
    for (const attr of ["placeholder", "title", "aria-label"] as const) {
      const val = el.getAttribute(attr);
      if (val && (lang === "id-ID" ? /[A-Za-z\u4e00-\u9fff]/.test(val) : /[\u4e00-\u9fff]/.test(val))) {
        const next = translateForDomLang(val, lang);
        if (next !== val) el.setAttribute(attr, next);
      }
    }
  });
}

export function applyEnglishDomPass(root: HTMLElement): void {
  applyDomI18nPass(root, "en-US");
}
