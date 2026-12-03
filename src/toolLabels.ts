import type { AiToolCount } from "./types";

/**
 * 把三端 AI 的原始工具名（Claude 的 Read/Bash、Codex 的 exec/apply_patch、
 * Antigravity 的 view_file/run_command、各种 mcp__server__tool）归到人能读懂的动作上。
 * 按关键词匹配，规则从具体到宽泛排列，先命中先算。
 */
interface ToolKind {
  key: string;
  test: RegExp;
  label: string;
  phrase: (n: number) => string;
}

const KINDS: ToolKind[] = [
  { key: "web-search", test: /web_?search|search_web/, label: "网络搜索", phrase: (n) => `网络搜索 ${n} 次` },
  { key: "fetch", test: /fetch|read_url|url_content|browse_url|page_text|read_page/, label: "读取网页", phrase: (n) => `读取网页 ${n} 次` },
  { key: "output", test: /command_status|bash_?output|get_output|read_terminal|kill_shell/, label: "查看命令输出", phrase: (n) => `查看命令输出 ${n} 次` },
  { key: "plan", test: /todo|update_plan|plan_mode|set_plan|^plan$|task_boundary/, label: "更新计划", phrase: (n) => `更新计划 ${n} 次` },
  { key: "edit", test: /edit|replace|patch|str_replace|modify/, label: "修改代码", phrase: (n) => `修改 ${n} 处` },
  { key: "write", test: /write|create_file|new_file/, label: "写入文件", phrase: (n) => `写入 ${n} 个文件` },
  { key: "read", test: /^read$|read_file|view_file|view_code|^view$|open_file|notebook_read|^cat$/, label: "读取文件", phrase: (n) => `读取 ${n} 个文件` },
  { key: "run", test: /bash|powershell|shell|^exec|exec_command|run_command|terminal|^run$/, label: "运行命令", phrase: (n) => `运行 ${n} 条命令` },
  { key: "loadtool", test: /tool_?search|load_tool/, label: "加载工具", phrase: (n) => `加载工具 ${n} 次` },
  { key: "dir", test: /list_dir|list_files|^ls$|directory/, label: "浏览目录", phrase: (n) => `浏览目录 ${n} 次` },
  { key: "app", test: /open_application|launch_app|open_app/, label: "打开应用", phrase: (n) => `打开应用 ${n} 次` },
  { key: "upload", test: /upload/, label: "上传文件", phrase: (n) => `上传文件 ${n} 次` },
  { key: "publish", test: /publish/, label: "发布页面", phrase: (n) => `发布 ${n} 次` },
  { key: "docs", test: /^guide$|docs?$|^help$|describe_/, label: "查阅说明", phrase: (n) => `查阅说明 ${n} 次` },
  { key: "query", test: /^list_|^get_/, label: "查询信息", phrase: (n) => `查询信息 ${n} 次` },
  { key: "search", test: /grep|glob|search|find/, label: "搜索代码", phrase: (n) => `搜索 ${n} 次` },
  { key: "agent", test: /^task$|^agent$|subagent|spawn|delegate/, label: "派出子代理", phrase: (n) => `派出 ${n} 个子代理` },
  { key: "screenshot", test: /screenshot|zoom|capture/, label: "截屏查看", phrase: (n) => `截屏 ${n} 次` },
  { key: "access", test: /request_access|permission/, label: "申请权限", phrase: (n) => `申请权限 ${n} 次` },
  { key: "operate", test: /click|type|key|scroll|mouse|drag|computer|browser|navigate|form_input/, label: "操作界面", phrase: (n) => `操作界面 ${n} 次` },
  { key: "skill", test: /skill/, label: "调用技能", phrase: (n) => `调用技能 ${n} 次` },
  { key: "ask", test: /ask|question/, label: "向你提问", phrase: (n) => `向你提问 ${n} 次` },
  { key: "notify", test: /notify|message_user/, label: "通知你", phrase: (n) => `通知你 ${n} 次` },
];

/** 去掉 mcp__server__ 前缀，只留最后的动作名，并统一成小写下划线形式。 */
function baseName(raw: string): string {
  const parts = raw.split("__");
  const last = parts[parts.length - 1] || raw;
  return last
    .replace(/([a-z0-9])([A-Z])/g, "$1_$2")
    .replace(/[-\s]+/g, "_")
    .toLowerCase();
}

function kindOf(raw: string): ToolKind | null {
  const name = baseName(raw);
  return KINDS.find((k) => k.test.test(name)) ?? null;
}

/** 单个工具调用的中文动作名；认不出的原样返回去掉前缀后的名字。 */
export function toolLabel(raw: string): string {
  return kindOf(raw)?.label ?? baseName(raw).replace(/_/g, " ");
}

/** 一组连续工具调用的一句话概括，例如「读取 4 个文件 · 运行 3 条命令 · 更新计划 2 次」。 */
export function describeToolGroup(summary: AiToolCount[], maxParts = 3): string {
  const buckets = new Map<string, { phrase: (n: number) => string; count: number }>();
  for (const t of summary) {
    const kind = kindOf(t.name);
    const key = kind?.key ?? `other:${baseName(t.name)}`;
    const phrase =
      kind?.phrase ?? ((n: number) => `调用 ${baseName(t.name).replace(/_/g, " ")} ${n} 次`);
    const b = buckets.get(key);
    if (b) b.count += t.count;
    else buckets.set(key, { phrase, count: t.count });
  }
  const parts = [...buckets.values()].sort((a, b) => b.count - a.count);
  const shown = parts.slice(0, maxParts).map((b) => b.phrase(b.count));
  return parts.length > maxParts ? `${shown.join(" · ")} 等` : shown.join(" · ");
}
