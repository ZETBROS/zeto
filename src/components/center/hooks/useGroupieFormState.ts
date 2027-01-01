import { useState } from "react";
import type { MemoryFilterTier, MemoryTier } from "../types";

export function useGroupieFormState() {
  const [editingProjectDetails, setEditingProjectDetails] = useState(false);
  const [groupieMemFilter, setGroupieMemFilter] = useState<MemoryFilterTier>("all");
  const [newMemTier, setNewMemTier] = useState<MemoryTier>("preference");
  const [newMemTitle, setNewMemTitle] = useState("");
  const [newMemContent, setNewMemContent] = useState("");
  const [newFileName, setNewFileName] = useState("");
  const [newFilePath, setNewFilePath] = useState("");
  const [newFileSnippet, setNewFileSnippet] = useState("");
  const [activeFileId, setActiveFileId] = useState<string>("");

  return {
    editingProjectDetails,
    setEditingProjectDetails,
    groupieMemFilter,
    setGroupieMemFilter,
    newMemTier,
    setNewMemTier,
    newMemTitle,
    setNewMemTitle,
    newMemContent,
    setNewMemContent,
    newFileName,
    setNewFileName,
    newFilePath,
    setNewFilePath,
    newFileSnippet,
    setNewFileSnippet,
    activeFileId,
    setActiveFileId,
  };
}

export type GroupieFormState = ReturnType<typeof useGroupieFormState>;
