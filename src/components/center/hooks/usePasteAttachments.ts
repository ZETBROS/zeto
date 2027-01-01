import type { ClipboardEvent, Dispatch, SetStateAction } from "react";
import { api } from "../../../lib/api";

export function usePasteAttachments(
  setChatAttachments: Dispatch<SetStateAction<readonly string[]>>,
  setAssistantAttachments: Dispatch<SetStateAction<readonly string[]>>,
) {
  function handlePasteImages(
    e: ClipboardEvent<HTMLTextAreaElement>,
    target: "chat" | "assistant",
  ) {
    const items = Array.from(e.clipboardData?.items ?? []);
    const imgItems = items.filter((it) => it.type.startsWith("image/"));
    if (imgItems.length === 0) return;
    e.preventDefault();
    for (const item of imgItems) {
      const file = item.getAsFile();
      if (!file) continue;
      const reader = new FileReader();
      reader.onload = () => {
        const dataUrl = typeof reader.result === "string" ? reader.result : "";
        if (!dataUrl) return;
        void api.uploads
          .uploadImage(dataUrl, file.name || "screenshot.png")
          .then((res) => {
            const ref = res.url || dataUrl;
            if (target === "chat") {
              setChatAttachments((prev) => (prev.includes(ref) ? prev : [...prev, ref]));
            } else {
              setAssistantAttachments((prev) => (prev.includes(ref) ? prev : [...prev, ref]));
            }
          })
          .catch(() => {
            if (target === "chat") {
              setChatAttachments((prev) => [...prev, dataUrl]);
            } else {
              setAssistantAttachments((prev) => [...prev, dataUrl]);
            }
          });
      };
      reader.readAsDataURL(file);
    }
  }

  return handlePasteImages;
}
