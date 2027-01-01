import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import { BookOpen, FolderLock, Lock } from "lucide-react";
import { getOrgRulebook, type OrgRulebookResponse } from "../../lib/api/apiOrg";
import { TIER_LABELS, type OrgTier } from "./orgModel";

type RulebookBlock =
  | { readonly kind: "title"; readonly text: string }
  | { readonly kind: "heading"; readonly level: 2 | 3; readonly text: string }
  | { readonly kind: "list"; readonly items: readonly string[] }
  | { readonly kind: "paragraph"; readonly text: string };

function renderInlineMarkdown(text: string): ReactNode[] {
  const nodes: ReactNode[] = [];
  const tokenRe = /(\*\*[^*]+\*\*|`[^`]+`)/g;
  let last = 0;
  let match: RegExpExecArray | null;
  let key = 0;
  while ((match = tokenRe.exec(text)) !== null) {
    if (match.index > last) {
      nodes.push(text.slice(last, match.index));
    }
    const token = match[0];
    if (token.startsWith("**") && token.endsWith("**")) {
      nodes.push(<strong key={key++}>{token.slice(2, -2)}</strong>);
    } else if (token.startsWith("`") && token.endsWith("`")) {
      nodes.push(
        <code key={key++} className="zbOrgRuleCode">
          {token.slice(1, -1)}
        </code>,
      );
    }
    last = match.index + token.length;
  }
  if (last < text.length) {
    nodes.push(text.slice(last));
  }
  return nodes;
}

function parseRulebookBlocks(markdown: string): RulebookBlock[] {
  const blocks: RulebookBlock[] = [];
  let listBuf: string[] = [];

  const flushList = () => {
    if (listBuf.length > 0) {
      blocks.push({ kind: "list", items: listBuf });
      listBuf = [];
    }
  };

  for (const rawLine of markdown.replace(/\r\n/g, "\n").split("\n")) {
    const line = rawLine.trim();
    if (!line) {
      flushList();
      continue;
    }
    if (line.startsWith("### ")) {
      flushList();
      blocks.push({ kind: "heading", level: 3, text: line.slice(4).trim() });
    } else if (line.startsWith("## ")) {
      flushList();
      blocks.push({ kind: "heading", level: 2, text: line.slice(3).trim() });
    } else if (line.startsWith("# ")) {
      flushList();
      blocks.push({ kind: "title", text: line.slice(2).trim() });
    } else if (line.startsWith("- ") || line.startsWith("* ")) {
      listBuf.push(line.slice(2).trim());
    } else {
      flushList();
      blocks.push({ kind: "paragraph", text: line });
    }
  }
  flushList();
  return blocks;
}

export function OrgRulebookCard({
  backendOnline,
  refreshKey,
}: {
  readonly backendOnline: boolean;
  readonly refreshKey: number;
}) {
  const [data, setData] = useState<OrgRulebookResponse | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    if (!backendOnline) return;
    try {
      const res = await getOrgRulebook();
      if (res.ok) {
        setData(res);
        setError(null);
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load Rule Book.");
    }
  }, [backendOnline]);

  useEffect(() => {
    void load();
  }, [load, refreshKey]);

  const blocks = useMemo(
    () => (data?.content ? parseRulebookBlocks(data.content) : []),
    [data?.content],
  );

  return (
    <section className="zbOrgConnCard" aria-label="My Org Rule Book">
      <div className="zbOrgConnHead">
        <div>
          <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
            <h3 className="zbCardTitle" style={{ margin: 0, display: "flex", alignItems: "center", gap: 7 }}>
              <BookOpen size={14} style={{ color: "var(--accent)" }} />
              Rule Book &amp; Isolated Record Folders
            </h3>
            <span className="zbOrgModelChip" style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
              <Lock size={10} />
              Read-Only · Synced from Settings
            </span>
          </div>
          {data?.configured ? (
            <div className="zbMuted" style={{ fontSize: 12, marginTop: 3, fontFamily: "var(--font-mono)" }}>
              {data.rulebookPath}
            </div>
          ) : null}
        </div>
      </div>

      {error ? <div className="zbOrgBriefError">{error}</div> : null}

      <div className="zbOrgRuleDoc" role="region" aria-label="Rule Book document">
        {blocks.length === 0 ? (
          <div className="zbMuted" style={{ fontSize: 12.5 }}>
            {backendOnline ? "Loading Rule Book…" : "Connect to backend to view the Rule Book."}
          </div>
        ) : (
          blocks.map((block, idx) => {
            if (block.kind === "title") {
              return (
                <div key={idx} className="zbOrgRuleDocTitle">
                  {renderInlineMarkdown(block.text)}
                </div>
              );
            }
            if (block.kind === "heading") {
              return (
                <h4
                  key={idx}
                  className={
                    block.level === 2 ? "zbOrgRuleSectionTitle" : "zbOrgRuleSubTitle"
                  }
                >
                  {renderInlineMarkdown(block.text)}
                </h4>
              );
            }
            if (block.kind === "list") {
              return (
                <ul key={idx} className="zbOrgRuleList">
                  {block.items.map((item, j) => (
                    <li key={j} className="zbOrgRuleItem">
                      {renderInlineMarkdown(item)}
                    </li>
                  ))}
                </ul>
              );
            }
            return (
              <p key={idx} className="zbOrgRulePara">
                {renderInlineMarkdown(block.text)}
              </p>
            );
          })
        )}
      </div>

      {(data?.folders?.length ?? 0) > 0 ? (
        <div className="zbOrgPropSection" style={{ marginTop: 4 }}>
          <div className="zbOrgPropSectionLabel" style={{ display: "inline-flex", alignItems: "center", gap: 5 }}>
            <FolderLock size={12} style={{ color: "var(--accent)" }} />
            Employee Record Folders
          </div>
          <div className="zbOrgConnTreeList">
            {data!.folders.map((f) => {
              const scopeLabel =
                f.tier === "executive"
                  ? "Read All · Write Own"
                  : f.tier === "manager"
                    ? "Read Subtree · Write Own"
                    : "Own Folder Only";
              return (
                <div key={f.nodeId} className="zbOrgConnRow">
                  <div className="zbOrgConnRowInfo">
                    <span className={`zbOrgTierBadge zbOrgTierBadge--${f.tier}`}>
                      {TIER_LABELS[f.tier as OrgTier] ?? f.tier}
                    </span>
                    <strong style={{ fontSize: 12.5 }}>
                      {f.employeeName ? `${f.title} (${f.employeeName})` : f.title}
                    </strong>
                    <span className="zbOrgFolderScope">{scopeLabel}</span>
                  </div>
                  <span className="zbOrgModelChip">{f.fullPath || f.relativePath}</span>
                </div>
              );
            })}
          </div>
        </div>
      ) : null}
    </section>
  );
}
