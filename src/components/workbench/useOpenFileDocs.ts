import { useCallback, useEffect, type Dispatch, type MutableRefObject, type SetStateAction } from "react";
import { api, ApiError } from "../../lib/api";
import type { DiffFile, FsEntry, PermissionLevel } from "../../types";
import { matchDiffFileByPath } from "./DiffCodeViewer";
import type { WorkbenchFileDoc, WorkbenchFsCacheEntry } from "./WorkbenchCoreTabs";
import type { WorkbenchTab } from "./useBrowserTabController";

export function useOpenFileDocs({
  workspacePath,
  activePermissionLevel,
  tabsRef,
  changedFiles,
  onRefreshGit,
  setFsCache,
  fileDocs,
  setFileDocs,
}: {
  readonly workspacePath: string;
  readonly activePermissionLevel: PermissionLevel;
  readonly tabsRef: MutableRefObject<readonly WorkbenchTab[]>;
  readonly changedFiles: readonly DiffFile[];
  readonly onRefreshGit: () => void;
  readonly setFsCache: Dispatch<SetStateAction<Readonly<Record<string, WorkbenchFsCacheEntry>>>>;
  readonly fileDocs: Readonly<Record<string, WorkbenchFileDoc>>;
  readonly setFileDocs: Dispatch<SetStateAction<Readonly<Record<string, WorkbenchFileDoc>>>>;
}) {
  const loadDirectory = useCallback(
    async (dirPath: string) => {
      setFsCache((prev) => ({
        ...prev,
        [dirPath]: {
          path: dirPath,
          parentPath: prev[dirPath]?.parentPath ?? null,
          entries: (prev[dirPath]?.entries ?? []) as readonly FsEntry[],
          loading: true,
        },
      }));
      try {
        const res = await api.fs.list(dirPath, workspacePath);
        setFsCache((prev) => ({
          ...prev,
          [dirPath]: {
            path: res.path,
            parentPath: res.parentPath,
            entries: res.entries,
            loading: false,
          },
        }));
      } catch (err) {
        setFsCache((prev) => ({
          ...prev,
          [dirPath]: {
            path: dirPath,
            parentPath: null,
            entries: [],
            loading: false,
            error: err instanceof Error ? err.message : "Failed to list directory.",
          },
        }));
      }
    },
    [workspacePath, setFsCache],
  );

  const loadFile = useCallback(
    async (filePath: string) => {
      setFileDocs((prev) => ({
        ...prev,
        [filePath]: {
          ...prev[filePath],
          content: prev[filePath]?.content ?? "",
          original: prev[filePath]?.original ?? "",
          loading: true,
          error: undefined,
          conflict: undefined,
        },
      }));
      try {
        const res = await api.fs.read(filePath, workspacePath);
        setFileDocs((prev) => ({
          ...prev,
          [filePath]: {
            content: res.content,
            original: res.content,
            version: res.version,
            loading: false,
          },
        }));
      } catch (err) {
        setFileDocs((prev) => ({
          ...prev,
          [filePath]: {
            content: "",
            original: "",
            loading: false,
            error: err instanceof Error ? err.message : "Failed to read file.",
          },
        }));
      }
    },
    [workspacePath, setFileDocs],
  );

  const syncOpenFile = useCallback(
    async (filePath: string, forceReload = false) => {
      if (forceReload) {
        await loadFile(filePath);
        return;
      }
      try {
        const res = await api.fs.read(filePath, workspacePath);
        setFileDocs((prev) => {
          const cur = prev[filePath];
          if (!cur || cur.loading || cur.saving) return prev;
          if (cur.version && res.version && cur.version === res.version) return prev;
          const isDirty = cur.content !== cur.original;
          if (!isDirty) {
            if (cur.content === res.content && cur.version === res.version && !cur.conflict) {
              return prev;
            }
            return {
              ...prev,
              [filePath]: {
                content: res.content,
                original: res.content,
                version: res.version,
                loading: false,
                notice: "Updated from disk",
              },
            };
          }
          return {
            ...prev,
            [filePath]: {
              ...cur,
              conflict: {
                message:
                  "This file changed on disk while you have unsaved edits. Reload latest or overwrite intentionally.",
                diskContent: res.content,
                diskVersion: res.version,
                deletedOnDisk: false,
              },
            },
          };
        });
      } catch (err) {
        if (err instanceof ApiError && err.status === 404) {
          setFileDocs((prev) => {
            const cur = prev[filePath];
            if (!cur || cur.loading || cur.saving) return prev;
            return {
              ...prev,
              [filePath]: {
                ...cur,
                conflict: {
                  message: "This file was deleted on disk since you opened it.",
                  deletedOnDisk: true,
                },
              },
            };
          });
        }
      }
    },
    [workspacePath, loadFile, setFileDocs],
  );

  useEffect(() => {
    const syncAllOpenFiles = () => {
      const openPaths = tabsRef.current
        .filter((t): t is Extract<WorkbenchTab, { kind: "file" }> => t.kind === "file")
        .map((t) => t.filePath);
      for (const fp of openPaths) {
        void syncOpenFile(fp, false);
      }
    };
    window.addEventListener("zeto:fs-changed", syncAllOpenFiles);
    window.addEventListener("focus", syncAllOpenFiles);
    return () => {
      window.removeEventListener("zeto:fs-changed", syncAllOpenFiles);
      window.removeEventListener("focus", syncAllOpenFiles);
    };
  }, [tabsRef, syncOpenFile]);

  useEffect(() => {
    if (changedFiles.length === 0) return;
    const openPaths = tabsRef.current
      .filter((t): t is Extract<WorkbenchTab, { kind: "file" }> => t.kind === "file")
      .map((t) => t.filePath);
    for (const fp of openPaths) {
      if (matchDiffFileByPath(fp, changedFiles)) {
        void syncOpenFile(fp, false);
      }
    }
  }, [changedFiles, tabsRef, syncOpenFile]);

  const saveActiveFile = useCallback(
    async (filePath: string, force = false) => {
      const doc = fileDocs[filePath];
      if (!doc) return;
      setFileDocs((prev) => ({
        ...prev,
        [filePath]: { ...doc, saving: true, error: undefined, notice: undefined },
      }));
      try {
        const res = await api.fs.write({
          path: filePath,
          content: doc.content,
          permissionLevel: activePermissionLevel,
          workspacePath,
          ...(force ? { force: true } : doc.version ? { expectedVersion: doc.version } : {}),
        });
        setFileDocs((prev) => ({
          ...prev,
          [filePath]: {
            content: doc.content,
            original: doc.content,
            version: res.version ?? doc.version,
            saving: false,
            notice: force ? "Overwrote disk" : "Saved",
            conflict: undefined,
          },
        }));
        onRefreshGit();
      } catch (err) {
        if (err instanceof ApiError && (err.status === 409 || err.code === "FILE_CONFLICT")) {
          const details = err.details as
            | {
                readonly currentContent?: string;
                readonly currentVersion?: string;
                readonly deletedOnDisk?: boolean;
              }
            | undefined;
          setFileDocs((prev) => ({
            ...prev,
            [filePath]: {
              ...doc,
              saving: false,
              error: undefined,
              conflict: {
                message: err.message,
                diskContent: details?.currentContent,
                diskVersion: details?.currentVersion,
                deletedOnDisk: Boolean(details?.deletedOnDisk),
              },
            },
          }));
          return;
        }
        setFileDocs((prev) => ({
          ...prev,
          [filePath]: {
            ...doc,
            saving: false,
            error: err instanceof Error ? err.message : "Failed to save file.",
          },
        }));
      }
    },
    [fileDocs, activePermissionLevel, workspacePath, setFileDocs, onRefreshGit],
  );

  return { loadDirectory, loadFile, syncOpenFile, saveActiveFile };
}
