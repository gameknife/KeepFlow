import { useEffect, useMemo, useState } from "react";
import { Download, FolderOpen, Moon, Sun, X } from "lucide-react";
import { flowApi } from "../api";
import type { ProjectChronicle } from "../types";
import {
  renderChroniclePosterCanvas,
  type PosterLayout,
  type PosterTheme,
  type ResolvedMilestone,
} from "../utils/chroniclePoster";

interface Props {
  open: boolean;
  chronicle: ProjectChronicle;
  title: string;
  subtitle: string;
  summary: string;
  coverImageUrl: string | null;
  selectedMilestones: ResolvedMilestone[];
  milestoneImages: Record<string, string>;
  privacyMasked: boolean;
  defaultTheme: PosterTheme;
  onClose: () => void;
  onToast: (msg: string, isError?: boolean) => void;
}

export function ChroniclePosterModal({
  open,
  chronicle,
  title,
  subtitle,
  summary,
  coverImageUrl,
  selectedMilestones,
  milestoneImages,
  privacyMasked,
  defaultTheme,
  onClose,
  onToast,
}: Props) {
  const [layout, setLayout] = useState<PosterLayout>("long");
  const [theme, setTheme] = useState<PosterTheme>(defaultTheme);
  const [showPrompts, setShowPrompts] = useState(true);
  const [showCharts, setShowCharts] = useState(true);
  const [showTokens, setShowTokens] = useState(false);
  const [previewUrl, setPreviewUrl] = useState<string | null>(null);
  const [dimensions, setDimensions] = useState<{ w: number; h: number } | null>(null);
  const [rendering, setRendering] = useState(false);
  const [saving, setSaving] = useState(false);
  const [lastSavedPath, setLastSavedPath] = useState<string | null>(null);

  useEffect(() => {
    if (open) setTheme(defaultTheme);
  }, [open, defaultTheme]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  const renderKey = useMemo(
    () =>
      JSON.stringify({
        pid: chronicle.projectId,
        scope: chronicle.scopeKeyword,
        title,
        subtitle,
        summary,
        cover: Boolean(coverImageUrl),
        mIds: selectedMilestones.map((m) => `${m.raw.id}:${m.title}:${m.imageId ?? ""}`),
        layout,
        theme,
        showPrompts,
        showCharts,
        showTokens,
        privacyMasked,
      }),
    [
      chronicle.projectId,
      chronicle.scopeKeyword,
      title,
      subtitle,
      summary,
      coverImageUrl,
      selectedMilestones,
      layout,
      theme,
      showPrompts,
      showCharts,
      showTokens,
      privacyMasked,
    ],
  );

  useEffect(() => {
    if (!open) return;
    let alive = true;
    setRendering(true);
    renderChroniclePosterCanvas({
      chronicle,
      title,
      subtitle,
      summary,
      coverImageUrl,
      selectedMilestones,
      milestoneImages,
      layout,
      theme,
      showPrompts,
      showCharts,
      showTokens,
      privacyMasked,
    })
      .then((canvas) => {
        if (!alive) return;
        setDimensions({ w: canvas.width, h: canvas.height });
        setPreviewUrl(canvas.toDataURL("image/png"));
      })
      .catch((e) => {
        if (alive) onToast(`生成海报预览失败: ${String(e)}`, true);
      })
      .finally(() => {
        if (alive) setRendering(false);
      });
    return () => {
      alive = false;
    };
  }, [open, renderKey]); // eslint-disable-line react-hooks/exhaustive-deps

  if (!open) return null;

  const handleExport = async () => {
    if (!previewUrl) return;
    setSaving(true);
    try {
      const slugBase = (chronicle.scopeKeyword || chronicle.projectName || "project")
        .replace(/[^a-zA-Z0-9_-]+/g, "-")
        .replace(/^-+|-+$/g, "")
        .slice(0, 32) || "project";
      const dateStr = chronicle.lastDate || new Date().toISOString().slice(0, 10);
      const filename = `KeepFlow-chronicle-${slugBase}-${dateStr}-${layout}-${theme}.png`;
      const savedPath = await flowApi.savePosterPng(filename, previewUrl);
      setLastSavedPath(savedPath);
      onToast(`高清演进海报已保存至 ${savedPath}`);
    } catch (e) {
      onToast(`导出海报失败: ${String(e)}`, true);
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="kf-poster-backdrop" role="dialog" aria-modal="true" aria-label="演进海报预览与导出">
      <div className="kf-poster-modal">
        <header className="kf-poster-head">
          <div>
            <h2 className="kf-card-title">演进海报预览与导出</h2>
            <p className="kf-card-sub">
              {dimensions
                ? `输出分辨率 ${dimensions.w} × ${dimensions.h} px · 已入选 ${selectedMilestones.length} 个里程碑`
                : "正在排版渲染高清画布…"}
            </p>
          </div>
          <div className="flow-actions">
            <button
              type="button"
              className="kf-btn is-sm"
              onClick={() => void flowApi.openShareFolder()}
              title="打开本地「分享图片」文件夹"
            >
              <FolderOpen size={14} /> 打开分享目录
            </button>
            <button
              type="button"
              className="kf-btn is-primary is-sm"
              disabled={saving || rendering || !previewUrl}
              onClick={() => void handleExport()}
            >
              <Download size={14} /> {saving ? "保存中…" : "保存高清 PNG"}
            </button>
            <button type="button" className="kf-btn is-ghost is-sm" onClick={onClose} aria-label="关闭">
              <X size={16} />
            </button>
          </div>
        </header>

        <div className="kf-poster-toolbar">
          <div className="kf-segmented" role="group" aria-label="海报版式">
            {(
              [
                ["long", "长图叙事海报"],
                ["card", "一图速览竖卡"],
                ["wide", "横版展示封面"],
              ] as const
            ).map(([k, lbl]) => (
              <button
                key={k}
                type="button"
                className={`kf-seg-btn ${layout === k ? "is-active" : ""}`}
                onClick={() => setLayout(k)}
              >
                {lbl}
              </button>
            ))}
          </div>

          <div className="kf-segmented" role="group" aria-label="海报质感">
            <button
              type="button"
              className={`kf-seg-btn ${theme === "light" ? "is-active" : ""}`}
              onClick={() => setTheme("light")}
            >
              <Sun size={13} style={{ marginRight: 4, verticalAlign: -2 }} />
              纸本浅色
            </button>
            <button
              type="button"
              className={`kf-seg-btn ${theme === "dark" ? "is-active" : ""}`}
              onClick={() => setTheme("dark")}
            >
              <Moon size={13} style={{ marginRight: 4, verticalAlign: -2 }} />
              暖夜深色
            </button>
          </div>

          {layout === "long" && (
            <div className="kf-poster-toggles">
              <label className="kf-check-label">
                <input
                  type="checkbox"
                  checked={showCharts}
                  onChange={(e) => setShowCharts(e.target.checked)}
                />
                <span>演进曲线与泳道</span>
              </label>
              <label className="kf-check-label">
                <input
                  type="checkbox"
                  checked={showPrompts}
                  onChange={(e) => setShowPrompts(e.target.checked)}
                />
                <span>原始 Prompt 引用</span>
              </label>
              <label className="kf-check-label">
                <input
                  type="checkbox"
                  checked={showTokens}
                  onChange={(e) => setShowTokens(e.target.checked)}
                />
                <span>展示 Token 吞吐</span>
              </label>
            </div>
          )}
        </div>

        <div className="kf-poster-stage">
          {rendering && !previewUrl ? (
            <div className="kf-empty">正在绘制高清长图…</div>
          ) : previewUrl ? (
            <div className={`kf-poster-frame is-${layout}`}>
              <img src={previewUrl} alt="演进分享海报预览" />
            </div>
          ) : (
            <div className="kf-empty">暂无可渲染内容</div>
          )}
        </div>

        {lastSavedPath && (
          <footer className="kf-poster-foot ks-mono">
            已保存：{lastSavedPath}
          </footer>
        )}
      </div>
    </div>
  );
}
