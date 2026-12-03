import { memo } from "react";
import ReactMarkdown, { type Components } from "react-markdown";
import remarkBreaks from "remark-breaks";
import remarkGfm from "remark-gfm";
import { flowApi } from "../api";

const REMARK_PLUGINS = [remarkGfm, remarkBreaks];

const MARKDOWN_PATTERNS = [
  /^\s{0,3}#{1,6}\s+\S/m, // Headings
  /```|~~~/, // Fenced code blocks
  /`[^`\n]+`/, // Inline code
  /\*\*[^*\n]+\*\*|__[^_\n]+__|~~[^~\n]+~~/, // Bold / strikethrough
  /^\s{0,3}(?:[-*+]|\d+[.)])\s+\S/m, // Lists
  /^\s{0,3}>\s+\S/m, // Blockquotes
  /\[[^\]]+\]\((?:https?:\/\/|file:\/\/|\/|\.)[^)]+\)/, // Links
  /^\s*\|?[\s:-]+\|[\s|:-]+\s*$/m, // GFM tables
  /^\s{0,3}(?:---+|\*\*\*+|___+)\s*$/m, // Horizontal rules
];

export function hasMarkdownSyntax(text: string): boolean {
  for (const re of MARKDOWN_PATTERNS) {
    if (re.test(text)) return true;
  }
  return false;
}

function safeUrlTransform(url: string): string {
  const trimmed = url.trim();
  const lower = trimmed.toLowerCase();
  if (
    lower.startsWith("http://") ||
    lower.startsWith("https://") ||
    lower.startsWith("mailto:") ||
    lower.startsWith("file://") ||
    lower.startsWith("#") ||
    lower.startsWith("/")
  ) {
    return trimmed;
  }
  return "";
}

function fileUriToLocalPath(uri: string): string {
  let raw = uri.replace(/^file:\/+/i, "");
  // Strip line anchor like #L10-L20
  const hashIdx = raw.indexOf("#");
  if (hashIdx >= 0) {
    raw = raw.slice(0, hashIdx);
  }
  try {
    raw = decodeURIComponent(raw);
  } catch {
    // keep raw if malformed percent-encoding
  }
  // Normalize Windows drive paths (e.g. "/p:/foo" -> "p:/foo")
  if (/^\/[a-zA-Z]:\//.test(raw)) {
    raw = raw.slice(1);
  }
  return raw;
}

const markdownComponents: Components = {
  a({ href, children }) {
    const target = href ?? "";
    const lower = target.toLowerCase();
    if (lower.startsWith("http://") || lower.startsWith("https://") || lower.startsWith("mailto:")) {
      return (
        <a
          href={target}
          title={target}
          onClick={(e) => {
            e.preventDefault();
            void flowApi.openExternal(target);
          }}
        >
          {children}
        </a>
      );
    }
    if (lower.startsWith("file://")) {
      const localPath = fileUriToLocalPath(target);
      return (
        <a
          href={target}
          className="kf-md-file-link"
          title={`在编辑器中打开: ${localPath}`}
          onClick={(e) => {
            e.preventDefault();
            if (localPath) {
              void flowApi.openProjectEditor(localPath);
            }
          }}
        >
          {children}
        </a>
      );
    }
    return <span>{children}</span>;
  },
  table({ children }) {
    return (
      <div className="kf-md-table-wrap">
        <table>{children}</table>
      </div>
    );
  },
  pre({ children }) {
    return <pre className="kf-md-pre">{children}</pre>;
  },
};

export const MarkdownContent = memo(function MarkdownContent({
  content,
  forceMarkdown = false,
  className = "",
}: {
  content: string;
  forceMarkdown?: boolean;
  className?: string;
}) {
  const renderAsMarkdown = forceMarkdown || hasMarkdownSyntax(content);
  if (!renderAsMarkdown) {
    return <div className={`kf-msg-body ${className}`.trim()}>{content}</div>;
  }
  return (
    <div className={`kf-md-body ${className}`.trim()}>
      <ReactMarkdown
        remarkPlugins={REMARK_PLUGINS}
        urlTransform={safeUrlTransform}
        components={markdownComponents}
      >
        {content}
      </ReactMarkdown>
    </div>
  );
});
