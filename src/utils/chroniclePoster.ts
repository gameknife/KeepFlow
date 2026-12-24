import {
  computeTokenStats,
  formatPercent,
  formatTokens,
  maskProjectLabel,
  maskText,
  SOURCE_META,
} from "../api";
import type {
  ChronicleMilestone,
  ChronicleMilestoneOverride,
  ProjectChronicle,
} from "../types";

export type PosterLayout = "long" | "card" | "wide";
export type PosterTheme = "light" | "dark";

export interface ResolvedMilestone {
  raw: ChronicleMilestone;
  title: string;
  phaseTag: string;
  note: string;
  promptExcerpt: string;
  imageId: string | null;
}

export interface ChroniclePosterOptions {
  chronicle: ProjectChronicle;
  title: string;
  subtitle: string;
  summary: string;
  coverImageUrl: string | null;
  selectedMilestones: ResolvedMilestone[];
  milestoneImages: Record<string, string>; // imageId -> dataUrl
  layout: PosterLayout;
  theme: PosterTheme;
  showPrompts: boolean;
  showCharts: boolean;
  showTokens: boolean;
  privacyMasked: boolean;
}

export function resolveMilestone(
  m: ChronicleMilestone,
  override?: ChronicleMilestoneOverride,
): ResolvedMilestone {
  return {
    raw: m,
    title: override?.title?.trim() || m.title,
    phaseTag: override?.phaseTag?.trim() || m.phaseTag,
    note: override?.note?.trim() || "",
    promptExcerpt:
      override?.promptExcerpt !== undefined && override?.promptExcerpt !== null
        ? override.promptExcerpt.trim()
        : m.promptExcerpt,
    imageId: override?.imageId ?? null,
  };
}

export function formatLinesCompact(n: number): string {
  const abs = Math.abs(n);
  const sign = n < 0 ? "-" : "";
  if (abs >= 1_000_000) return `${sign}${(abs / 1_000_000).toFixed(2)}M`;
  if (abs >= 10_000) return `${sign}${(abs / 10_000).toFixed(1)}万`;
  if (abs >= 1_000) return `${sign}${(abs / 1_000).toFixed(1)}k`;
  return `${sign}${abs}`;
}

/**
 * Downscale a user-picked local image file into a crisp JPEG data URL
 * so screenshots stay sharp on 1080px/1600px posters without bloating disk.
 */
export async function resizeImageFileToDataUrl(
  file: File,
  maxWidth = 1440,
  quality = 0.88,
): Promise<string> {
  const rawUrl = await new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result || ""));
    reader.onerror = () => reject(new Error("读取图片文件失败"));
    reader.readAsDataURL(file);
  });

  const img = await loadHtmlImage(rawUrl);
  const scale = img.width > maxWidth ? maxWidth / img.width : 1;
  const w = Math.max(1, Math.round(img.width * scale));
  const h = Math.max(1, Math.round(img.height * scale));

  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext("2d");
  if (!ctx) return rawUrl;
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = "high";
  ctx.drawImage(img, 0, 0, w, h);
  return canvas.toDataURL("image/jpeg", quality);
}

function loadHtmlImage(src: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error("图片解码失败"));
    img.src = src;
  });
}

export function buildChronicleMarkdown(opts: {
  chronicle: ProjectChronicle;
  title: string;
  subtitle: string;
  summary: string;
  selectedMilestones: ResolvedMilestone[];
  showPrompts: boolean;
  privacyMasked: boolean;
}): string {
  const { chronicle, title, subtitle, summary, selectedMilestones, showPrompts, privacyMasked } = opts;
  const projLabel = maskProjectLabel(chronicle.projectName, privacyMasked, false, 1);
  const cl = chronicle.sessionsBySource["claude"] ?? 0;
  const cx = chronicle.sessionsBySource["codex"] ?? 0;
  const ag = chronicle.sessionsBySource["antigravity"] ?? 0;

  const lines: string[] = [];
  lines.push(`# ${title}`);
  if (subtitle.trim()) lines.push(`> ${subtitle.trim()}`);
  lines.push("");
  if (summary.trim()) {
    lines.push(summary.trim());
    lines.push("");
  }
  lines.push("## 构建全景数据");
  lines.push(`- **项目**：${projLabel}${chronicle.scopeKeyword ? ` · 专题 \`${chronicle.scopeKeyword}\`` : ""}`);
  lines.push(
    `- **时间跨度**：${chronicle.firstDate || "—"} ~ ${chronicle.lastDate || "—"}（历时 **${chronicle.totalSpanDays}** 天，活跃 **${chronicle.activeDays}** 天）`,
  );
  lines.push(
    `- **代码产出**：**${chronicle.totalCommits}** 次 Git 提交，累计 **+${chronicle.totalAdditions.toLocaleString()} / -${chronicle.totalDeletions.toLocaleString()}** 行（净增 ${chronicle.netLines >= 0 ? "+" : ""}${chronicle.netLines.toLocaleString()} 行）`,
  );
  lines.push(
    `- **多 Agent 协同**：**${chronicle.totalSessions}** 场 AI 会话（**${chronicle.totalTurns}** 轮对话）— Claude Code ${cl} · Codex ${cx} · Antigravity ${ag}`,
  );
  if (chronicle.parallelDays > 0) {
    lines.push(
      `- **并行推进**：**${chronicle.parallelDays}** 天多 Agent 并行协作（三端同日推进 ${chronicle.triAgentDays} 天，峰值 ${chronicle.peakConcurrency} 路并发）`,
    );
  }
  lines.push("");
  lines.push("## 从 0 到 1 关键演进路径");
  lines.push("");
  for (const m of selectedMilestones) {
    const agentNames = m.raw.sources.map((s) => SOURCE_META[s]?.label ?? s).join(" + ");
    lines.push(`### Day ${m.raw.dayIndex}（${m.raw.date}）· [${m.phaseTag}] ${maskText(m.title, privacyMasked, "关键里程碑")}`);
    const meta: string[] = [];
    if (agentNames) meta.push(`协作：${agentNames}`);
    if (m.raw.turnCount > 0) meta.push(`${m.raw.turnCount} 轮对话`);
    if (m.raw.commitCount > 0) meta.push(`${m.raw.commitCount} 提交 (+${m.raw.additions} / -${m.raw.deletions})`);
    if (meta.length > 0) lines.push(`*${meta.join(" · ")}*`);
    if (m.note) {
      lines.push("");
      lines.push(maskText(m.note, privacyMasked, "阶段复盘记录"));
    }
    if (showPrompts && m.promptExcerpt) {
      lines.push("");
      lines.push(`> **Prompt**：${maskText(m.promptExcerpt, privacyMasked, "已脱敏对话指令")}`);
    }
    if (m.raw.commitSubjects.length > 0) {
      lines.push("");
      for (const subj of m.raw.commitSubjects.slice(0, 2)) {
        lines.push(`- \`commit\` ${maskText(subj, privacyMasked, "关键代码提交")}`);
      }
    }
    lines.push("");
  }
  lines.push("---");
  lines.push("*由 知脉 · KeepFlow 演进叙事模块生成*");
  return lines.join("\n");
}

// ── Canvas Drawing Engine ──

interface Palette {
  bg: string;
  cardBg: string;
  plateBg: string;
  subtleBg: string;
  ink: string;
  ink2: string;
  muted: string;
  accent: string;
  accentSoft: string;
  border: string;
  borderStrong: string;
  claude: string;
  codex: string;
  ag: string;
  addColor: string;
}

function getPalette(theme: PosterTheme): Palette {
  if (theme === "dark") {
    return {
      bg: "#171411",
      cardBg: "#211c17",
      plateBg: "#2a231b",
      subtleBg: "#27211a",
      ink: "#f2ece1",
      ink2: "#d6cdc0",
      muted: "#9e9384",
      accent: "#dfb988",
      accentSoft: "rgba(223, 185, 136, 0.14)",
      border: "rgba(240, 226, 204, 0.11)",
      borderStrong: "rgba(240, 226, 204, 0.22)",
      claude: "#e4a182",
      codex: "#8ec9b4",
      ag: "#a6b8e8",
      addColor: "#9cc99a",
    };
  }
  return {
    bg: "#f4efe5",
    cardBg: "#fcf9f3",
    plateBg: "#ece2d0",
    subtleBg: "#f2eadc",
    ink: "#282119",
    ink2: "#4b4135",
    muted: "#746858",
    accent: "#8a5526",
    accentSoft: "rgba(138, 85, 38, 0.11)",
    border: "rgba(84, 64, 36, 0.12)",
    borderStrong: "rgba(84, 64, 36, 0.22)",
    claude: "#b8633e",
    codex: "#2f6b57",
    ag: "#46609c",
    addColor: "#356b45",
  };
}

const FONT_SERIF = '"Keep Serif", "Noto Serif SC", "Songti SC", "STSong", Georgia, serif';
const FONT_SANS = '"Segoe UI Variable", "Microsoft YaHei UI", "PingFang SC", system-ui, sans-serif';
const FONT_MONO = 'ui-monospace, "Cascadia Code", Consolas, "PingFang SC", "Microsoft YaHei UI", monospace';

function roundRect(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number,
) {
  const rad = Math.min(r, w / 2, h / 2);
  ctx.beginPath();
  ctx.moveTo(x + rad, y);
  ctx.arcTo(x + w, y, x + w, y + h, rad);
  ctx.arcTo(x + w, y + h, x, y + h, rad);
  ctx.arcTo(x, y + h, x, y, rad);
  ctx.arcTo(x, y, x + w, y, rad);
  ctx.closePath();
}

function drawRoundedImageCover(
  ctx: CanvasRenderingContext2D,
  img: HTMLImageElement,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number,
  borderColor: string,
) {
  ctx.save();
  roundRect(ctx, x, y, w, h, r);
  ctx.clip();

  const imgRatio = img.width / Math.max(1, img.height);
  const boxRatio = w / Math.max(1, h);
  let dw = w;
  let dh = h;
  let dx = x;
  let dy = y;
  if (imgRatio > boxRatio) {
    dh = h;
    dw = h * imgRatio;
    dx = x - (dw - w) / 2;
  } else {
    dw = w;
    dh = w / imgRatio;
    dy = y - (dh - h) / 2;
  }
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = "high";
  ctx.drawImage(img, dx, dy, dw, dh);
  ctx.restore();

  ctx.save();
  roundRect(ctx, x, y, w, h, r);
  ctx.strokeStyle = borderColor;
  ctx.lineWidth = 2;
  ctx.stroke();
  ctx.restore();
}

/** Wraps mixed CJK + Latin text accurately using canvas measureText. */
function wrapCanvasText(
  ctx: CanvasRenderingContext2D,
  text: string,
  maxWidth: number,
  maxLines: number,
): string[] {
  const clean = text.replace(/\r?\n/g, " ").replace(/\s+/g, " ").trim();
  if (!clean) return [];
  const chars = Array.from(clean);
  const lines: string[] = [];
  let current = "";

  for (let i = 0; i < chars.length; i++) {
    const ch = chars[i];
    const test = current + ch;
    if (ctx.measureText(test).width > maxWidth && current.length > 0) {
      if (lines.length + 1 >= maxLines) {
        let trimmed = current;
        while (trimmed.length > 1 && ctx.measureText(`${trimmed}…`).width > maxWidth) {
          trimmed = trimmed.slice(0, -1);
        }
        lines.push(`${trimmed}…`);
        return lines;
      }
      lines.push(current);
      current = ch === " " ? "" : ch;
    } else {
      current = test;
    }
  }
  if (current) lines.push(current);
  return lines;
}

function sourceColor(source: string, p: Palette): string {
  if (source === "claude") return p.claude;
  if (source === "codex") return p.codex;
  if (source === "antigravity") return p.ag;
  return p.accent;
}

function drawPill(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  label: string,
  bg: string,
  fg: string,
  font = `600 20px ${FONT_SANS}`,
  padX = 14,
  height = 34,
): number {
  ctx.save();
  ctx.font = font;
  const w = Math.ceil(ctx.measureText(label).width) + padX * 2;
  ctx.fillStyle = bg;
  roundRect(ctx, x, y, w, height, height / 2);
  ctx.fill();
  ctx.fillStyle = fg;
  ctx.textBaseline = "middle";
  ctx.fillText(label, x + padX, y + height / 2 + 1);
  ctx.restore();
  return w;
}

function drawEvolutionChartOnCanvas(
  ctx: CanvasRenderingContext2D,
  chronicle: ProjectChronicle,
  x: number,
  y: number,
  w: number,
  h: number,
  p: Palette,
) {
  ctx.save();
  ctx.fillStyle = p.cardBg;
  roundRect(ctx, x, y, w, h, 22);
  ctx.fill();
  ctx.strokeStyle = p.border;
  ctx.lineWidth = 2;
  ctx.stroke();

  const padX = 34;
  ctx.fillStyle = p.muted;
  ctx.font = `600 22px ${FONT_SANS}`;
  ctx.fillText("演进节律 · 代码累计增长与三端 AI 协作密度", x + padX, y + 44);

  // Legend on top-right
  const legendItems = [
    { label: "Claude", color: p.claude },
    { label: "Codex", color: p.codex },
    { label: "AGY", color: p.ag },
    { label: "累计代码", color: p.accent },
  ];
  let lx = x + w - padX;
  ctx.font = `500 19px ${FONT_SANS}`;
  for (let i = legendItems.length - 1; i >= 0; i--) {
    const it = legendItems[i];
    const tw = ctx.measureText(it.label).width;
    lx -= tw;
    ctx.fillStyle = p.muted;
    ctx.fillText(it.label, lx, y + 44);
    lx -= 18;
    ctx.fillStyle = it.color;
    ctx.beginPath();
    ctx.arc(lx + 4, y + 37, 5.5, 0, Math.PI * 2);
    ctx.fill();
    lx -= 20;
  }

  const series = chronicle.dailySeries;
  const chartX = x + padX;
  const chartY = y + 74;
  const chartW = w - padX * 2;
  const chartH = h - 122;

  if (series.length === 0) {
    ctx.fillStyle = p.muted;
    ctx.font = `400 22px ${FONT_SANS}`;
    ctx.fillText("暂无时间序列数据", chartX, chartY + chartH / 2);
    ctx.restore();
    return;
  }

  // Subtle horizontal grid lines
  ctx.strokeStyle = p.border;
  ctx.lineWidth = 1;
  for (let i = 0; i <= 3; i++) {
    const gy = chartY + (chartH / 3) * i;
    ctx.beginPath();
    ctx.moveTo(chartX, gy);
    ctx.lineTo(chartX + chartW, gy);
    ctx.stroke();
  }

  const maxDailySess = Math.max(
    1,
    ...series.map((d) => d.claudeSessions + d.codexSessions + d.antigravitySessions),
  );
  const maxCum = Math.max(1, ...series.map((d) => d.cumulativeAdditions));

  const n = series.length;
  const slotW = chartW / Math.max(1, n);
  const barW = Math.max(6, Math.min(30, slotW * 0.56));

  // Stacked bars for daily AI sessions
  series.forEach((d, idx) => {
    const cx = chartX + slotW * idx + slotW / 2;
    const bx = cx - barW / 2;
    let curY = chartY + chartH;

    // Parallel day subtle wash
    if (d.parallelAgentCount >= 2) {
      ctx.fillStyle = p.accentSoft;
      ctx.fillRect(chartX + slotW * idx + 1, chartY, Math.max(2, slotW - 2), chartH);
    }

    const stacks: Array<[number, string]> = [
      [d.claudeSessions, p.claude],
      [d.codexSessions, p.codex],
      [d.antigravitySessions, p.ag],
    ];
    for (const [cnt, color] of stacks) {
      if (cnt <= 0) continue;
      const segH = Math.max(4, (cnt / maxDailySess) * (chartH * 0.62));
      ctx.fillStyle = color;
      roundRect(ctx, bx, curY - segH, barW, segH - 1.5, 4);
      ctx.fill();
      curY -= segH;
    }
  });

  // Cumulative LOC curve + soft area fill
  const pts = series.map((d, idx) => ({
    px: chartX + (n === 1 ? chartW / 2 : (chartW * idx) / (n - 1)),
    py: chartY + chartH - (d.cumulativeAdditions / maxCum) * (chartH * 0.9),
  }));

  if (pts.length >= 2) {
    ctx.beginPath();
    ctx.moveTo(pts[0].px, chartY + chartH);
    for (const pt of pts) ctx.lineTo(pt.px, pt.py);
    ctx.lineTo(pts[pts.length - 1].px, chartY + chartH);
    ctx.closePath();
    const grad = ctx.createLinearGradient(0, chartY, 0, chartY + chartH);
    grad.addColorStop(0, p.accentSoft);
    grad.addColorStop(1, "rgba(138, 85, 38, 0)");
    ctx.fillStyle = grad;
    ctx.fill();

    ctx.beginPath();
    ctx.moveTo(pts[0].px, pts[0].py);
    for (let i = 1; i < pts.length; i++) {
      ctx.lineTo(pts[i].px, pts[i].py);
    }
    ctx.strokeStyle = p.accent;
    ctx.lineWidth = 3.5;
    ctx.lineJoin = "round";
    ctx.stroke();

    // End dot + label
    const lastPt = pts[pts.length - 1];
    ctx.fillStyle = p.accent;
    ctx.beginPath();
    ctx.arc(lastPt.px, lastPt.py, 6, 0, Math.PI * 2);
    ctx.fill();

    ctx.fillStyle = p.accent;
    ctx.font = `700 20px ${FONT_MONO}`;
    const label = `+${formatLinesCompact(chronicle.totalAdditions)} LOC`;
    const lw = ctx.measureText(label).width;
    ctx.fillText(label, Math.min(chartX + chartW - lw, lastPt.px - lw + 8), lastPt.py - 14);
  }

  // X-axis ticks (first, middle, last)
  ctx.fillStyle = p.muted;
  ctx.font = `500 18px ${FONT_MONO}`;
  const tickIndices = n <= 4 ? series.map((_, i) => i) : [0, Math.floor((n - 1) / 3), Math.floor(((n - 1) * 2) / 3), n - 1];
  const seen = new Set<number>();
  for (const ti of tickIndices) {
    if (seen.has(ti)) continue;
    seen.add(ti);
    const d = series[ti];
    const tx = chartX + (n === 1 ? chartW / 2 : (chartW * ti) / (n - 1));
    const lbl = `D${d.dayIndex} ${d.date.slice(5)}`;
    const tw = ctx.measureText(lbl).width;
    const drawX = Math.max(chartX, Math.min(chartX + chartW - tw, tx - tw / 2));
    ctx.fillText(lbl, drawX, y + h - 18);
  }

  ctx.restore();
}

function drawSwimlaneOnCanvas(
  ctx: CanvasRenderingContext2D,
  chronicle: ProjectChronicle,
  x: number,
  y: number,
  w: number,
  h: number,
  p: Palette,
) {
  ctx.save();
  ctx.fillStyle = p.cardBg;
  roundRect(ctx, x, y, w, h, 22);
  ctx.fill();
  ctx.strokeStyle = p.border;
  ctx.lineWidth = 2;
  ctx.stroke();

  const padX = 34;
  ctx.fillStyle = p.muted;
  ctx.font = `600 22px ${FONT_SANS}`;
  ctx.fillText("三端 Agent 并行泳道", x + padX, y + 44);

  const parallelText =
    chronicle.parallelDays > 0
      ? `${chronicle.parallelDays} 天并行推进 · 峰值 ${chronicle.peakConcurrency} 路并发`
      : `${chronicle.totalSessions} 场 AI 会话轨迹`;
  ctx.font = `500 19px ${FONT_MONO}`;
  const ptW = ctx.measureText(parallelText).width;
  ctx.fillStyle = p.accent;
  ctx.fillText(parallelText, x + w - padX - ptW, y + 44);

  const lanes: Array<{ key: string; label: string; color: string }> = [
    { key: "claude", label: "Claude", color: p.claude },
    { key: "codex", label: "Codex", color: p.codex },
    { key: "antigravity", label: "AGY", color: p.ag },
  ];

  const labelColW = 104;
  const trackX = x + padX + labelColW;
  const trackW = w - padX * 2 - labelColW;
  const spanDays = Math.max(1, chronicle.totalSpanDays);
  const startY = y + 72;
  const rowH = 44;

  // Highlight parallel day vertical bands across all 3 lanes
  for (const d of chronicle.dailySeries) {
    if (d.parallelAgentCount >= 2) {
      const rx = trackX + ((d.dayIndex - 1) / spanDays) * trackW;
      const rw = Math.max(6, trackW / spanDays);
      ctx.fillStyle = p.accentSoft;
      roundRect(ctx, rx, startY - 4, rw, rowH * 3 - 4, 6);
      ctx.fill();
    }
  }

  lanes.forEach((lane, idx) => {
    const ry = startY + idx * rowH;
    const count = chronicle.sessionsBySource[lane.key] ?? 0;

    // Lane baseline
    ctx.strokeStyle = p.border;
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    ctx.moveTo(trackX, ry + 18);
    ctx.lineTo(trackX + trackW, ry + 18);
    ctx.stroke();

    // Label
    ctx.fillStyle = lane.color;
    ctx.beginPath();
    ctx.arc(x + padX + 6, ry + 18, 5, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = p.ink2;
    ctx.font = `600 20px ${FONT_SANS}`;
    ctx.fillText(`${lane.label}`, x + padX + 20, ry + 25);

    // Count tag on far right? Put tiny count in muted text next to track? Already have in KPIs, keep clean.
    const blocks = chronicle.swimlane.filter((b) => b.source === lane.key);
    for (const blk of blocks) {
      const ratio = spanDays <= 1 ? 0.5 : (blk.dayIndex - 1 + 0.5) / spanDays;
      const cx = trackX + ratio * trackW;
      const bw = Math.max(10, Math.min(34, 8 + blk.turnCount * 2.5));
      ctx.fillStyle = lane.color;
      ctx.globalAlpha = blk.linkedCommitCount > 0 ? 0.95 : 0.65;
      roundRect(ctx, cx - bw / 2, ry + 8, bw, 20, 10);
      ctx.fill();
    }
    ctx.globalAlpha = 1;

    if (count === 0) {
      ctx.fillStyle = p.muted;
      ctx.font = `400 17px ${FONT_SANS}`;
      ctx.fillText("未参与", trackX + 8, ry + 23);
    }
  });

  ctx.restore();
}

function drawTriAgentBar(
  ctx: CanvasRenderingContext2D,
  chronicle: ProjectChronicle,
  x: number,
  y: number,
  w: number,
  p: Palette,
) {
  const cl = chronicle.sessionsBySource["claude"] ?? 0;
  const cx = chronicle.sessionsBySource["codex"] ?? 0;
  const ag = chronicle.sessionsBySource["antigravity"] ?? 0;
  const total = Math.max(1, cl + cx + ag);

  const barH = 14;
  ctx.save();
  ctx.fillStyle = p.subtleBg;
  roundRect(ctx, x, y, w, barH, 7);
  ctx.fill();

  let curX = x;
  const parts: Array<[number, string]> = [
    [cl, p.claude],
    [cx, p.codex],
    [ag, p.ag],
  ];
  parts.forEach(([val, col], idx) => {
    if (val <= 0) return;
    const segW = Math.max(10, (val / total) * w);
    const drawW = idx === parts.length - 1 ? Math.max(0, x + w - curX) : Math.min(segW, x + w - curX);
    ctx.fillStyle = col;
    roundRect(ctx, curX, y, Math.max(4, drawW - 3), barH, 7);
    ctx.fill();
    curX += drawW;
  });

  ctx.font = `600 20px ${FONT_SANS}`;
  const labels: Array<[string, number, string]> = [
    ["Claude Code", cl, p.claude],
    ["Codex", cx, p.codex],
    ["Antigravity", ag, p.ag],
  ];
  let tx = x;
  for (const [name, cnt, col] of labels) {
    ctx.fillStyle = col;
    ctx.beginPath();
    ctx.arc(tx + 6, y + 36, 5.5, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = p.ink2;
    const txt = `${name} ${cnt}`;
    ctx.fillText(txt, tx + 20, y + 43);
    tx += ctx.measureText(txt).width + 54;
  }
  ctx.restore();
}

export async function renderChroniclePosterCanvas(
  opts: ChroniclePosterOptions,
): Promise<HTMLCanvasElement> {
  // Preload all attached images
  const coverImg = opts.coverImageUrl
    ? await loadHtmlImage(opts.coverImageUrl).catch(() => null)
    : null;
  const milestoneImgMap = new Map<string, HTMLImageElement>();
  for (const m of opts.selectedMilestones) {
    if (m.imageId && opts.milestoneImages[m.imageId]) {
      const img = await loadHtmlImage(opts.milestoneImages[m.imageId]).catch(() => null);
      if (img) milestoneImgMap.set(m.imageId, img);
    }
  }

  if (opts.layout === "card") {
    return renderCompactCardPoster(opts, coverImg);
  }
  if (opts.layout === "wide") {
    return renderWideCoverPoster(opts, coverImg);
  }
  return renderLongChroniclePoster(opts, coverImg, milestoneImgMap);
}

function renderLongChroniclePoster(
  opts: ChroniclePosterOptions,
  coverImg: HTMLImageElement | null,
  milestoneImgMap: Map<string, HTMLImageElement>,
): HTMLCanvasElement {
  const { chronicle, privacyMasked } = opts;
  const p = getPalette(opts.theme);
  const W = 1080;
  const PAD = 64;
  const CONTENT_W = W - PAD * 2; // 952

  // Scratch measuring context
  const measureCanvas = document.createElement("canvas");
  measureCanvas.width = W;
  measureCanvas.height = 100;
  const mctx = measureCanvas.getContext("2d")!;

  const safeTitle = maskText(opts.title.trim() || `${chronicle.projectName} 演进实录`, privacyMasked, "项目构建演进实录");
  const safeSub = maskText(opts.subtitle.trim(), privacyMasked, "多 Agent 协同开发全流程记录");
  const safeSummary = maskText(opts.summary.trim(), privacyMasked, "");

  mctx.font = `700 54px ${FONT_SERIF}`;
  const titleLines = wrapCanvasText(mctx, safeTitle, CONTENT_W - 88, 2);
  mctx.font = `400 26px ${FONT_SANS}`;
  const subLines = wrapCanvasText(mctx, safeSub, CONTENT_W - 88, 2);
  mctx.font = `400 24px ${FONT_SANS}`;
  const summaryLines = safeSummary ? wrapCanvasText(mctx, safeSummary, CONTENT_W - 88, 3) : [];

  const headerH =
    118 +
    titleLines.length * 68 +
    (subLines.length > 0 ? 14 + subLines.length * 36 : 0) +
    (summaryLines.length > 0 ? 16 + summaryLines.length * 34 : 0) +
    62;

  const coverH = coverImg ? 500 : 0;
  const kpiBlockH = 310;
  const agentCardH = 132;
  const chartBlockH = opts.showCharts ? 310 + 22 + 226 : 0;

  // Measure every milestone card dynamically so zero text/image ever clips!
  interface MeasuredMilestone {
    item: ResolvedMilestone;
    titleLines: string[];
    noteLines: string[];
    promptLines: string[];
    commits: string[];
    img: HTMLImageElement | null;
    cardH: number;
  }

  const cardX = PAD + 74;
  const cardW = W - PAD - cardX; // 878
  const innerW = cardW - 64; // 814

  const measured: MeasuredMilestone[] = opts.selectedMilestones.map((item) => {
    const tStr = maskText(item.title, privacyMasked, "阶段关键突破");
    const nStr = item.note ? maskText(item.note, privacyMasked, "开发手记") : "";
    const pStr =
      opts.showPrompts && item.promptExcerpt
        ? maskText(item.promptExcerpt, privacyMasked, "已脱敏协作 Prompt")
        : "";

    mctx.font = `700 30px ${FONT_SANS}`;
    const tLines = wrapCanvasText(mctx, tStr, innerW, 2);

    mctx.font = `400 23px ${FONT_SANS}`;
    const nLines = nStr ? wrapCanvasText(mctx, nStr, innerW, 4) : [];

    mctx.font = `400 22px ${FONT_SANS}`;
    const pLines = pStr ? wrapCanvasText(mctx, pStr, innerW - 36, 4) : [];

    const commits = item.raw.commitSubjects
      .slice(0, 2)
      .map((s) => maskText(s, privacyMasked, "关联代码提交"));
    const img = item.imageId ? milestoneImgMap.get(item.imageId) ?? null : null;

    let h = 28 + 38 + 14; // top padding + meta badge row + gap
    h += tLines.length * 40;
    if (nLines.length > 0) h += 14 + nLines.length * 33;
    if (pLines.length > 0) h += 16 + (pLines.length * 31 + 26);
    if (commits.length > 0) h += 16 + commits.length * 29;
    if (img) h += 20 + 410;
    h += 28; // bottom padding

    return { item, titleLines: tLines, noteLines: nLines, promptLines: pLines, commits, img, cardH: h };
  });

  const milestonesSectionHeaderH = measured.length > 0 ? 74 : 0;
  const milestonesTotalH = measured.reduce((acc, m) => acc + m.cardH + 24, 0);
  const footerH = 126;

  const totalH =
    60 +
    headerH +
    (coverH > 0 ? 28 + coverH : 0) +
    28 +
    kpiBlockH +
    22 +
    agentCardH +
    (chartBlockH > 0 ? 24 + chartBlockH : 0) +
    (measured.length > 0 ? 36 + milestonesSectionHeaderH + milestonesTotalH : 24) +
    footerH;

  const canvas = document.createElement("canvas");
  canvas.width = W;
  canvas.height = Math.max(1200, Math.ceil(totalH));
  const ctx = canvas.getContext("2d")!;

  // Background
  ctx.fillStyle = p.bg;
  ctx.fillRect(0, 0, canvas.width, canvas.height);

  // Subtle decorative top corner accent glow
  const glow = ctx.createRadialGradient(W - 120, 80, 20, W - 120, 80, 420);
  glow.addColorStop(0, p.accentSoft);
  glow.addColorStop(1, "rgba(0,0,0,0)");
  ctx.fillStyle = glow;
  ctx.fillRect(0, 0, W, 520);

  let y = 60;

  // 1. Header Editorial Plate
  ctx.fillStyle = p.plateBg;
  roundRect(ctx, PAD, y, CONTENT_W, headerH, 28);
  ctx.fill();
  ctx.strokeStyle = p.border;
  ctx.lineWidth = 2;
  ctx.stroke();

  let hy = y + 54;
  ctx.fillStyle = p.accent;
  ctx.font = `700 22px ${FONT_SANS}`;
  const eyebrow = chronicle.scopeKeyword
    ? `知脉 · KEEPFLOW  演进手记  /  ${maskProjectLabel(chronicle.projectName, privacyMasked, false, 1)}`
    : "知脉 · KEEPFLOW  项目演进手记";
  ctx.fillText(eyebrow, PAD + 44, hy);

  hy += 58;
  ctx.fillStyle = p.ink;
  ctx.font = `700 54px ${FONT_SERIF}`;
  for (const line of titleLines) {
    ctx.fillText(line, PAD + 44, hy);
    hy += 68;
  }

  if (subLines.length > 0) {
    hy -= 4;
    ctx.fillStyle = p.ink2;
    ctx.font = `400 26px ${FONT_SANS}`;
    for (const line of subLines) {
      ctx.fillText(line, PAD + 44, hy);
      hy += 36;
    }
  }

  if (summaryLines.length > 0) {
    hy += 6;
    ctx.fillStyle = p.muted;
    ctx.font = `400 24px ${FONT_SANS}`;
    for (const line of summaryLines) {
      ctx.fillText(line, PAD + 44, hy);
      hy += 34;
    }
  }

  // Date & Span pill inside header bottom
  const spanLabel = `${chronicle.firstDate || "—"}  →  ${chronicle.lastDate || "—"}   ·   历时 ${chronicle.totalSpanDays} 天（${chronicle.activeDays} 天活跃）`;
  ctx.fillStyle = p.muted;
  ctx.font = `500 22px ${FONT_MONO}`;
  ctx.fillText(spanLabel, PAD + 44, y + headerH - 30);

  y += headerH;

  // 2. Optional Cover Hero Screenshot
  if (coverImg) {
    y += 28;
    drawRoundedImageCover(ctx, coverImg, PAD, y, CONTENT_W, coverH, 24, p.borderStrong);
    y += coverH;
  }

  // 3. 2x2 Vibe Coding KPI Cards
  y += 28;
  const kpis = [
    {
      label: "代码构建规模",
      val: `+${formatLinesCompact(chronicle.totalAdditions)}`,
      foot: `净增 ${chronicle.netLines >= 0 ? "+" : ""}${formatLinesCompact(chronicle.netLines)} 行 · ${chronicle.totalCommits} 次提交`,
    },
    {
      label: "多 Agent 协作",
      val: `${chronicle.totalSessions} 场`,
      foot: `共 ${chronicle.totalTurns} 轮对话 · 关联 ${chronicle.linkedCommitCount} 次提交`,
    },
    {
      label: "多 Agent 并行战绩",
      val: `${chronicle.parallelDays} 天并行`,
      foot:
        chronicle.triAgentDays > 0
          ? `三端同日 ${chronicle.triAgentDays} 天 · 峰值 ${chronicle.peakConcurrency} 路并发`
          : `峰值 ${chronicle.peakConcurrency} 路并发推进`,
    },
    {
      label: opts.showTokens ? "AI Token 吞吐" : "爆发峰值日",
      val: opts.showTokens
        ? formatTokens(chronicle.totalTokens)
        : chronicle.peakDay
          ? `Day ${chronicle.peakDay.dayIndex}`
          : "—",
      foot: opts.showTokens
        ? (() => {
            const st = computeTokenStats(
              chronicle.totalTokenInput,
              chronicle.totalTokenCacheRead,
              chronicle.totalTokenCacheWrite,
              chronicle.totalTokenOutput,
            );
            return st.cacheHitRate !== null
              ? `净耗 ${formatTokens(st.uncachedTotal)} · 缓存命中 ${formatPercent(st.cacheHitRate)}`
              : `输入 ${formatTokens(st.input)} / 输出 ${formatTokens(st.output)}`;
          })()
        : chronicle.peakDay
          ? `${chronicle.peakDay.date} · ${chronicle.peakDay.commits} 提交 · +${formatLinesCompact(chronicle.peakDay.additions)}`
          : "持续稳步推进",
    },
  ];

  kpis.forEach((k, idx) => {
    const col = idx % 2;
    const row = Math.floor(idx / 2);
    const kx = PAD + col * 488;
    const ky = y + row * 162;
    ctx.fillStyle = p.cardBg;
    roundRect(ctx, kx, ky, 464, 146, 20);
    ctx.fill();
    ctx.strokeStyle = p.border;
    ctx.lineWidth = 2;
    ctx.stroke();

    ctx.fillStyle = p.muted;
    ctx.font = `500 22px ${FONT_SANS}`;
    ctx.fillText(k.label, kx + 30, ky + 44);

    ctx.fillStyle = p.ink;
    ctx.font = `700 48px ${FONT_SANS}`;
    ctx.fillText(k.val, kx + 30, ky + 100);

    ctx.fillStyle = p.muted;
    ctx.font = `500 19px ${FONT_MONO}`;
    ctx.fillText(k.foot, kx + 30, ky + 130);
  });
  y += kpiBlockH;

  // 4. Tri-Agent Breakdown Strip Card
  y += 22;
  ctx.fillStyle = p.cardBg;
  roundRect(ctx, PAD, y, CONTENT_W, agentCardH, 20);
  ctx.fill();
  ctx.strokeStyle = p.border;
  ctx.lineWidth = 2;
  ctx.stroke();

  ctx.fillStyle = p.muted;
  ctx.font = `600 22px ${FONT_SANS}`;
  ctx.fillText("三端 AI 协作分工比例", PAD + 34, y + 42);
  drawTriAgentBar(ctx, chronicle, PAD + 34, y + 60, CONTENT_W - 68, p);
  y += agentCardH;

  // 5. Optional Charts (Evolution Curve + Multi-Agent Swimlane)
  if (opts.showCharts) {
    y += 24;
    drawEvolutionChartOnCanvas(ctx, chronicle, PAD, y, CONTENT_W, 310, p);
    y += 310 + 22;
    drawSwimlaneOnCanvas(ctx, chronicle, PAD, y, CONTENT_W, 226, p);
    y += 226;
  }

  // 6. Milestones Vertical Editorial Timeline
  if (measured.length > 0) {
    y += 36;
    ctx.fillStyle = p.ink;
    ctx.font = `700 34px ${FONT_SERIF}`;
    ctx.fillText("从 0 到 1 · 关键演进路径", PAD, y + 36);
    ctx.fillStyle = p.muted;
    ctx.font = `500 21px ${FONT_MONO}`;
    const countTxt = `${measured.length} 个精选里程碑`;
    ctx.fillText(countTxt, W - PAD - ctx.measureText(countTxt).width, y + 34);
    y += milestonesSectionHeaderH;

    const spineX = PAD + 32;
    const spineStartY = y + 34;
    const spineEndY = y + milestonesTotalH - 48;

    // Continuous vertical spine
    if (measured.length > 1) {
      ctx.strokeStyle = p.borderStrong;
      ctx.lineWidth = 3;
      ctx.beginPath();
      ctx.moveTo(spineX, spineStartY);
      ctx.lineTo(spineX, spineEndY);
      ctx.stroke();
    }

    for (const m of measured) {
      const primarySrc = m.item.raw.sources[0] || "git";
      const nodeColor = sourceColor(primarySrc, p);

      // Timeline node circle + Day badge
      ctx.fillStyle = p.bg;
      ctx.beginPath();
      ctx.arc(spineX, y + 42, 16, 0, Math.PI * 2);
      ctx.fill();
      ctx.fillStyle = nodeColor;
      ctx.beginPath();
      ctx.arc(spineX, y + 42, 10, 0, Math.PI * 2);
      ctx.fill();

      // Milestone Card
      ctx.fillStyle = p.cardBg;
      roundRect(ctx, cardX, y, cardW, m.cardH, 22);
      ctx.fill();
      ctx.strokeStyle = p.border;
      ctx.lineWidth = 2;
      ctx.stroke();

      let cy = y + 28;
      let mx = cardX + 32;

      // Meta pills row: Day X · Date | Phase Tag | Agent pills
      const dayPillW = drawPill(
        ctx,
        mx,
        cy,
        `Day ${m.item.raw.dayIndex} · ${m.item.raw.date.slice(5)}`,
        p.accentSoft,
        p.accent,
        `700 19px ${FONT_MONO}`,
        14,
        32,
      );
      mx += dayPillW + 10;

      const phaseW = drawPill(
        ctx,
        mx,
        cy,
        m.item.phaseTag,
        p.subtleBg,
        p.ink2,
        `600 19px ${FONT_SANS}`,
        14,
        32,
      );
      mx += phaseW + 12;

      for (const src of m.item.raw.sources.slice(0, 3)) {
        const meta = SOURCE_META[src];
        const col = sourceColor(src, p);
        ctx.fillStyle = col;
        ctx.beginPath();
        ctx.arc(mx + 6, cy + 16, 5, 0, Math.PI * 2);
        ctx.fill();
        ctx.fillStyle = p.muted;
        ctx.font = `600 18px ${FONT_SANS}`;
        const lbl = meta?.short ?? src;
        ctx.fillText(lbl, mx + 16, cy + 23);
        mx += ctx.measureText(lbl).width + 30;
      }

      // Right-aligned impact metric
      if (m.item.raw.commitCount > 0 || m.item.raw.turnCount > 0) {
        const parts: string[] = [];
        if (m.item.raw.turnCount > 0) parts.push(`${m.item.raw.turnCount}轮`);
        if (m.item.raw.commitCount > 0) parts.push(`${m.item.raw.commitCount}c`);
        if (m.item.raw.additions > 0) parts.push(`+${formatLinesCompact(m.item.raw.additions)}`);
        const statTxt = parts.join(" · ");
        ctx.fillStyle = p.addColor;
        ctx.font = `600 19px ${FONT_MONO}`;
        const sw = ctx.measureText(statTxt).width;
        ctx.fillText(statTxt, cardX + cardW - 32 - sw, cy + 23);
      }

      cy += 38 + 38;

      // Milestone Title
      ctx.fillStyle = p.ink;
      ctx.font = `700 30px ${FONT_SANS}`;
      for (const line of m.titleLines) {
        ctx.fillText(line, cardX + 32, cy);
        cy += 40;
      }

      // Optional Author Note
      if (m.noteLines.length > 0) {
        cy += 4;
        ctx.fillStyle = p.ink2;
        ctx.font = `400 23px ${FONT_SANS}`;
        for (const line of m.noteLines) {
          ctx.fillText(line, cardX + 32, cy);
          cy += 33;
        }
      }

      // Optional Prompt Quote Block
      if (m.promptLines.length > 0) {
        const boxTop = cy - 10;
        const boxH = m.promptLines.length * 31 + 22;
        ctx.fillStyle = p.subtleBg;
        roundRect(ctx, cardX + 32, boxTop, innerW, boxH, 12);
        ctx.fill();
        ctx.fillStyle = nodeColor;
        roundRect(ctx, cardX + 32, boxTop, 5, boxH, 3);
        ctx.fill();

        ctx.fillStyle = p.ink2;
        ctx.font = `400 22px ${FONT_SANS}`;
        let py = boxTop + 31;
        for (const line of m.promptLines) {
          ctx.fillText(line, cardX + 52, py);
          py += 31;
        }
        cy = boxTop + boxH + 22;
      }

      // Commit subjects
      if (m.commits.length > 0) {
        ctx.font = `500 19px ${FONT_MONO}`;
        for (const subj of m.commits) {
          ctx.fillStyle = p.accent;
          ctx.fillText("↳", cardX + 32, cy);
          ctx.fillStyle = p.muted;
          const clipped = wrapCanvasText(ctx, subj, innerW - 28, 1)[0] ?? subj;
          ctx.fillText(clipped, cardX + 56, cy);
          cy += 29;
        }
      }

      // Optional Milestone Screenshot
      if (m.img) {
        const imgY = cy - 4;
        drawRoundedImageCover(ctx, m.img, cardX + 32, imgY, innerW, 410, 16, p.borderStrong);
      }

      y += m.cardH + 24;
    }
  }

  // 7. Colophon Footer
  const footY = canvas.height - 54;
  ctx.strokeStyle = p.border;
  ctx.lineWidth = 1.5;
  ctx.beginPath();
  ctx.moveTo(PAD, footY - 38);
  ctx.lineTo(W - PAD, footY - 38);
  ctx.stroke();

  ctx.fillStyle = p.muted;
  ctx.font = `500 22px ${FONT_SERIF}`;
  ctx.fillText("通代码之脉 · 续思维之流  |  知脉 · KeepFlow", PAD, footY);

  const todayStr = new Date().toISOString().slice(0, 10);
  ctx.font = `500 20px ${FONT_MONO}`;
  const genStr = `GENERATED ${todayStr}`;
  ctx.fillText(genStr, W - PAD - ctx.measureText(genStr).width, footY);

  return canvas;
}

function renderCompactCardPoster(
  opts: ChroniclePosterOptions,
  coverImg: HTMLImageElement | null,
): HTMLCanvasElement {
  const { chronicle, privacyMasked } = opts;
  const p = getPalette(opts.theme);
  const W = 1080;
  const H = 1440;
  const PAD = 60;
  const CONTENT_W = W - PAD * 2;

  const canvas = document.createElement("canvas");
  canvas.width = W;
  canvas.height = H;
  const ctx = canvas.getContext("2d")!;

  ctx.fillStyle = p.bg;
  ctx.fillRect(0, 0, W, H);

  // Header band
  ctx.fillStyle = p.plateBg;
  roundRect(ctx, PAD, 56, CONTENT_W, 240, 26);
  ctx.fill();

  ctx.fillStyle = p.accent;
  ctx.font = `700 22px ${FONT_SANS}`;
  ctx.fillText("知脉 · KEEPFLOW  VIBE CODING 演进卡", PAD + 40, 108);

  const safeTitle = maskText(opts.title.trim() || `${chronicle.projectName} 演进实录`, privacyMasked, "项目构建演进");
  ctx.fillStyle = p.ink;
  ctx.font = `700 48px ${FONT_SERIF}`;
  const tLines = wrapCanvasText(ctx, safeTitle, CONTENT_W - 80, 2);
  tLines.forEach((line, idx) => {
    ctx.fillText(line, PAD + 40, 174 + idx * 58);
  });

  ctx.fillStyle = p.muted;
  ctx.font = `500 22px ${FONT_MONO}`;
  ctx.fillText(
    `${chronicle.firstDate || "—"} → ${chronicle.lastDate || "—"}  ·  ${chronicle.totalSpanDays} 天  ·  ${chronicle.parallelDays} 天多 Agent 并行`,
    PAD + 40,
    270,
  );

  let y = 320;
  if (coverImg) {
    drawRoundedImageCover(ctx, coverImg, PAD, y, CONTENT_W, 330, 22, p.borderStrong);
    y += 352;
  }

  // 4 compact KPIs in one row
  const statW = (CONTENT_W - 36) / 4;
  const stats = [
    { label: "累计代码", val: `+${formatLinesCompact(chronicle.totalAdditions)}` },
    { label: "Git 提交", val: String(chronicle.totalCommits) },
    { label: "AI 协作", val: `${chronicle.totalSessions} 场` },
    { label: "并行峰值", val: `${chronicle.peakConcurrency} 路` },
  ];
  stats.forEach((st, i) => {
    const sx = PAD + i * (statW + 12);
    ctx.fillStyle = p.cardBg;
    roundRect(ctx, sx, y, statW, 126, 18);
    ctx.fill();
    ctx.strokeStyle = p.border;
    ctx.lineWidth = 2;
    ctx.stroke();

    ctx.fillStyle = p.muted;
    ctx.font = `500 20px ${FONT_SANS}`;
    ctx.fillText(st.label, sx + 22, y + 42);
    ctx.fillStyle = p.ink;
    ctx.font = `700 40px ${FONT_SANS}`;
    ctx.fillText(st.val, sx + 22, y + 98);
  });
  y += 148;

  // Evolution chart
  const chartH = coverImg ? 230 : 290;
  drawEvolutionChartOnCanvas(ctx, chronicle, PAD, y, CONTENT_W, chartH, p);
  y += chartH + 22;

  // Condensed Milestone Beats card
  const remH = H - y - 84;
  ctx.fillStyle = p.cardBg;
  roundRect(ctx, PAD, y, CONTENT_W, remH, 22);
  ctx.fill();
  ctx.strokeStyle = p.border;
  ctx.lineWidth = 2;
  ctx.stroke();

  ctx.fillStyle = p.muted;
  ctx.font = `600 22px ${FONT_SANS}`;
  ctx.fillText("从 0 到 1 关键里程碑", PAD + 32, y + 42);

  const maxItems = Math.max(3, Math.floor((remH - 72) / 56));
  const picks = opts.selectedMilestones.slice(0, maxItems);
  picks.forEach((m, idx) => {
    const ry = y + 84 + idx * 54;
    const col = sourceColor(m.raw.sources[0] || "git", p);
    ctx.fillStyle = col;
    ctx.beginPath();
    ctx.arc(PAD + 40, ry - 6, 6, 0, Math.PI * 2);
    ctx.fill();

    ctx.fillStyle = p.accent;
    ctx.font = `700 20px ${FONT_MONO}`;
    ctx.fillText(`D${m.raw.dayIndex}`, PAD + 60, ry);

    ctx.fillStyle = p.ink;
    ctx.font = `600 23px ${FONT_SANS}`;
    const line = wrapCanvasText(
      ctx,
      maskText(m.title, privacyMasked, "阶段里程碑"),
      CONTENT_W - 290,
      1,
    )[0];
    ctx.fillText(line || "", PAD + 122, ry);

    ctx.fillStyle = p.muted;
    ctx.font = `500 19px ${FONT_MONO}`;
    const rightTxt = m.raw.additions > 0 ? `+${formatLinesCompact(m.raw.additions)}` : m.phaseTag;
    ctx.fillText(rightTxt, W - PAD - 32 - ctx.measureText(rightTxt).width, ry);
  });

  // Footer
  ctx.fillStyle = p.muted;
  ctx.font = `500 22px ${FONT_SERIF}`;
  ctx.fillText("通代码之脉 · 续思维之流  |  知脉 · KeepFlow", PAD, H - 36);

  return canvas;
}

function renderWideCoverPoster(
  opts: ChroniclePosterOptions,
  coverImg: HTMLImageElement | null,
): HTMLCanvasElement {
  const { chronicle, privacyMasked } = opts;
  const p = getPalette(opts.theme);
  const W = 1600;
  const H = 1000;
  const PAD = 60;

  const canvas = document.createElement("canvas");
  canvas.width = W;
  canvas.height = H;
  const ctx = canvas.getContext("2d")!;

  ctx.fillStyle = p.bg;
  ctx.fillRect(0, 0, W, H);

  const leftW = 720;
  const rightX = PAD + leftW + 36;
  const rightW = W - PAD - rightX;

  // Left Top Editorial Block
  ctx.fillStyle = p.plateBg;
  roundRect(ctx, PAD, 56, leftW, 290, 26);
  ctx.fill();

  ctx.fillStyle = p.accent;
  ctx.font = `700 22px ${FONT_SANS}`;
  ctx.fillText("知脉 · KEEPFLOW  演进手记", PAD + 36, 108);

  const safeTitle = maskText(opts.title.trim() || `${chronicle.projectName} 演进实录`, privacyMasked, "项目演进实录");
  ctx.fillStyle = p.ink;
  ctx.font = `700 48px ${FONT_SERIF}`;
  const tLines = wrapCanvasText(ctx, safeTitle, leftW - 72, 2);
  tLines.forEach((l, i) => ctx.fillText(l, PAD + 36, 174 + i * 58));

  ctx.fillStyle = p.ink2;
  ctx.font = `400 23px ${FONT_SANS}`;
  const sub = wrapCanvasText(
    ctx,
    maskText(opts.subtitle.trim(), privacyMasked, "多 Agent 协同构建实录"),
    leftW - 72,
    1,
  )[0];
  if (sub) ctx.fillText(sub, PAD + 36, 294);

  ctx.fillStyle = p.muted;
  ctx.font = `500 20px ${FONT_MONO}`;
  ctx.fillText(
    `${chronicle.firstDate || "—"} → ${chronicle.lastDate || "—"}  ·  ${chronicle.totalSpanDays} 天`,
    PAD + 36,
    328,
  );

  // Left Middle Stats
  const sW = (leftW - 24) / 3;
  const stats = [
    { label: "代码构建", val: `+${formatLinesCompact(chronicle.totalAdditions)}`, sub: `${chronicle.totalCommits} 提交` },
    { label: "AI 协作", val: `${chronicle.totalSessions} 场`, sub: `${chronicle.totalTurns} 轮` },
    { label: "多 Agent 并行", val: `${chronicle.parallelDays} 天`, sub: `峰值 ${chronicle.peakConcurrency} 路` },
  ];
  stats.forEach((st, i) => {
    const sx = PAD + i * (sW + 12);
    ctx.fillStyle = p.cardBg;
    roundRect(ctx, sx, 368, sW, 140, 20);
    ctx.fill();
    ctx.strokeStyle = p.border;
    ctx.lineWidth = 2;
    ctx.stroke();

    ctx.fillStyle = p.muted;
    ctx.font = `500 20px ${FONT_SANS}`;
    ctx.fillText(st.label, sx + 22, 408);
    ctx.fillStyle = p.ink;
    ctx.font = `700 40px ${FONT_SANS}`;
    ctx.fillText(st.val, sx + 22, 460);
    ctx.fillStyle = p.muted;
    ctx.font = `500 18px ${FONT_MONO}`;
    ctx.fillText(st.sub, sx + 22, 492);
  });

  // Left Bottom Evolution Chart
  drawEvolutionChartOnCanvas(ctx, chronicle, PAD, 530, leftW, 380, p);

  // Right Top Cover Screenshot (or Swimlane if no cover)
  let ry = 56;
  if (coverImg) {
    drawRoundedImageCover(ctx, coverImg, rightX, ry, rightW, 390, 24, p.borderStrong);
    ry += 414;
  } else {
    drawSwimlaneOnCanvas(ctx, chronicle, rightX, ry, rightW, 236, p);
    ry += 260;
  }

  // Right Bottom Milestones
  const mCardH = 910 - ry;
  ctx.fillStyle = p.cardBg;
  roundRect(ctx, rightX, ry, rightW, mCardH, 24);
  ctx.fill();
  ctx.strokeStyle = p.border;
  ctx.lineWidth = 2;
  ctx.stroke();

  ctx.fillStyle = p.muted;
  ctx.font = `600 22px ${FONT_SANS}`;
  ctx.fillText("从 0 到 1 构建路径", rightX + 32, ry + 44);

  const maxRows = Math.max(4, Math.floor((mCardH - 76) / 62));
  opts.selectedMilestones.slice(0, maxRows).forEach((m, idx) => {
    const yRow = ry + 90 + idx * 60;
    const col = sourceColor(m.raw.sources[0] || "git", p);
    ctx.fillStyle = col;
    ctx.beginPath();
    ctx.arc(rightX + 38, yRow - 7, 6, 0, Math.PI * 2);
    ctx.fill();

    ctx.fillStyle = p.accent;
    ctx.font = `700 20px ${FONT_MONO}`;
    ctx.fillText(`D${m.raw.dayIndex}`, rightX + 56, yRow);

    ctx.fillStyle = p.ink;
    ctx.font = `600 22px ${FONT_SANS}`;
    const line = wrapCanvasText(
      ctx,
      maskText(m.title, privacyMasked, "阶段里程碑"),
      rightW - 190,
      1,
    )[0];
    ctx.fillText(line || "", rightX + 114, yRow);

    ctx.fillStyle = p.muted;
    ctx.font = `500 18px ${FONT_SANS}`;
    ctx.fillText(m.phaseTag, rightX + 114, yRow + 24);
  });

  // Footer
  ctx.fillStyle = p.muted;
  ctx.font = `500 21px ${FONT_SERIF}`;
  ctx.fillText("通代码之脉 · 续思维之流  |  知脉 · KeepFlow", PAD, H - 36);

  return canvas;
}
