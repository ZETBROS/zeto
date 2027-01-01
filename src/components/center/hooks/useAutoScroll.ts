import { useEffect, useRef } from "react";
import type { AssistantProfile, ChatItem, PrimarySection } from "../../../types";

export function useAutoScroll({
  section,
  activeChat,
  assistant,
  assistantSending,
  assistantActivityPhase,
}: {
  readonly section: PrimarySection;
  readonly activeChat: ChatItem | undefined;
  readonly assistant: AssistantProfile;
  readonly assistantSending: boolean;
  readonly assistantActivityPhase: string | undefined;
}) {
  const chatScrollRef = useRef<HTMLDivElement | null>(null);
  const chatStickToBottomRef = useRef(true);
  const assistantScrollRef = useRef<HTMLDivElement | null>(null);
  const assistantStickToBottomRef = useRef(true);

  const lastChatMsg =
    activeChat && activeChat.messages.length > 0
      ? activeChat.messages[activeChat.messages.length - 1]
      : undefined;

  useEffect(() => {
    if (section.kind !== "chat") return;
    chatStickToBottomRef.current = true;
    const raf = window.requestAnimationFrame(() => {
      const el = chatScrollRef.current;
      if (el) el.scrollTop = el.scrollHeight;
    });
    return () => window.cancelAnimationFrame(raf);
  }, [section.kind, activeChat?.id, activeChat?.messages.length]);

  useEffect(() => {
    if (section.kind !== "chat" || !chatStickToBottomRef.current) return;
    const raf = window.requestAnimationFrame(() => {
      const el = chatScrollRef.current;
      if (el && chatStickToBottomRef.current) el.scrollTop = el.scrollHeight;
    });
    return () => window.cancelAnimationFrame(raf);
  }, [
    section.kind,
    lastChatMsg?.text,
    lastChatMsg?.thoughtSummary,
    lastChatMsg?.steps?.length,
    lastChatMsg?.activeActivity?.label,
    lastChatMsg?.pendingBtw?.length,
    lastChatMsg?.btwEntries?.length,
    lastChatMsg?.userQuestions?.length,
    lastChatMsg?.subAgents?.length,
  ]);

  const lastAssistantMsg =
    assistant.messages.length > 0
      ? assistant.messages[assistant.messages.length - 1]
      : undefined;

  useEffect(() => {
    if (section.kind !== "assistant") return;
    assistantStickToBottomRef.current = true;
    const raf = window.requestAnimationFrame(() => {
      const el = assistantScrollRef.current;
      if (el) el.scrollTop = el.scrollHeight;
    });
    return () => window.cancelAnimationFrame(raf);
  }, [section.kind, assistant.messages.length]);

  useEffect(() => {
    if (section.kind !== "assistant" || !assistantStickToBottomRef.current) return;
    const raf = window.requestAnimationFrame(() => {
      const el = assistantScrollRef.current;
      if (el && assistantStickToBottomRef.current) el.scrollTop = el.scrollHeight;
    });
    return () => window.cancelAnimationFrame(raf);
  }, [
    section.kind,
    lastAssistantMsg?.text,
    lastAssistantMsg?.thoughtSummary,
    assistantSending,
    assistantActivityPhase,
  ]);

  return {
    chatScrollRef,
    chatStickToBottomRef,
    assistantScrollRef,
    assistantStickToBottomRef,
  };
}
