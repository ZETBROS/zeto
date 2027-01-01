import { useState } from "react";
import { ChevronDown, ChevronUp, FileDiff } from "lucide-react";

export interface EditedFileSummary {
  readonly file: string;
  readonly added: number;
  readonly removed: number;
}

function splitDirAndName(filePath: string): { readonly dir: string; readonly name: string } {
  const norm = filePath.replace(/\\/g, "/");
  const idx = norm.lastIndexOf("/");
  if (idx === -1) return { dir: "", name: norm };
  return {
    dir: norm.slice(0, idx + 1),
    name: norm.slice(idx + 1) || norm,
  };
}

export function EditedFilesCard({
  files,
  onViewChanges,
  onOpenFileDiff,
}: {
  readonly files: readonly EditedFileSummary[];
  readonly onViewChanges: () => void;
  readonly onOpenFileDiff: (file: string) => void;
}) {
  const [collapsed, setCollapsed] = useState(false);
  if (files.length === 0) return null;

  const totalAdd = files.reduce((sum, f) => sum + f.added, 0);
  const totalDel = files.reduce((sum, f) => sum + f.removed, 0);

  return (
    <div className="zbEditedCard" aria-label={`Edited ${files.length} files`}>
      <div className={`zbEditedCardHead${collapsed ? " zbEditedCardHead--collapsed" : ""}`}>
        <div className="zbEditedCardLeft">
          <span className="zbEditedCardIconBox" aria-hidden="true">
            <FileDiff size={16} />
          </span>
          <div className="zbEditedCardMeta">
            <span className="zbEditedCardTitle">
              Edited {files.length} {files.length === 1 ? "file" : "files"}
            </span>
            <span className="zbEditedCardTotals">
              <span className="zbDiffAdd">+{totalAdd}</span>
              <span className="zbDiffDel">-{totalDel}</span>
            </span>
          </div>
        </div>

        <div className="zbEditedCardActions">
          <button
            type="button"
            className="zbEditedViewBtn"
            onClick={onViewChanges}
          >
            View changes
          </button>
          <button
            type="button"
            className="zbEditedCollapseBtn"
            aria-expanded={!collapsed}
            aria-label={collapsed ? "Expand edited files" : "Collapse edited files"}
            title={collapsed ? "Expand edited files" : "Collapse edited files"}
            onClick={() => setCollapsed((v) => !v)}
          >
            {collapsed ? <ChevronDown size={15} /> : <ChevronUp size={15} />}
          </button>
        </div>
      </div>

      {!collapsed ? (
        <div className="zbEditedCardList" role="list">
          {files.map((item) => {
            const { dir, name } = splitDirAndName(item.file);
            return (
              <button
                key={item.file}
                type="button"
                role="listitem"
                className="zbEditedCardRow"
                title={`View diff for ${item.file}`}
                onClick={() => onOpenFileDiff(item.file)}
              >
                <span className="zbEditedCardPath">
                  {dir ? <span className="zbEditedCardDir">{dir}</span> : null}
                  <span className="zbEditedCardFileName">{name}</span>
                </span>
                <span className="zbEditedCardRowStats">
                  <span className="zbDiffAdd">+{item.added}</span>
                  <span className="zbDiffDel">-{item.removed}</span>
                </span>
              </button>
            );
          })}
        </div>
      ) : null}
    </div>
  );
}
