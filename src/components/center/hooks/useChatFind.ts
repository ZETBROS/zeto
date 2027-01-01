import { useEffect, useRef, useState, type RefObject } from "react";
import type { ChatItem, PrimarySection } from "../../../types";
import {
  applyChatFindHighlights,
  clearChatFindHighlights,
  collectChatFindRanges,
  scrollChatFindMatchIntoView,
} from "../../../lib/chatFind";

export function useChatFind({
  section,
  chats,
  assistantMessagesLength,
  sendingChatId,
  assistantSending,
  chatScrollRef,
  assistantScrollRef,
}: {
  readonly section: PrimarySection;
  readonly chats: readonly ChatItem[];
  readonly assistantMessagesLength: number;
  readonly sendingChatId: string | null;
  readonly assistantSending: boolean;
  readonly chatScrollRef: RefObject<HTMLDivElement | null>;
  readonly assistantScrollRef: RefObject<HTMLDivElement | null>;
}) {
  const [chatFindOpen, setChatFindOpen] = useState(false);
  const [chatFindQuery, setChatFindQuery] = useState("");
  const [chatFindMatchCount, setChatFindMatchCount] = useState(0);
  const [chatFindIndex, setChatFindIndex] = useState(0);
  const chatFindInputRef = useRef<HTMLInputElement | null>(null);
  const chatFindRangesRef = useRef<Range[]>([]);
  const chatFindLastQueryRef = useRef<string>("");

  const isSearchableChatView = section.kind === "chat" || section.kind === "assistant";
  const activeFindThreadId =
    section.kind === "chat" ? section.chatId : section.kind === "assistant" ? "__assistant__" : "";
  const activeFindMsgCount =
    section.kind === "assistant"
      ? assistantMessagesLength
      : section.kind === "chat"
        ? (chats.find((c) => c.id === section.chatId)?.messages.length ?? 0)
        : 0;

  function closeChatFind() {
    setChatFindOpen(false);
    chatFindRangesRef.current = [];
    chatFindLastQueryRef.current = "";
    setChatFindMatchCount(0);
    setChatFindIndex(0);
    clearChatFindHighlights();
  }

  function jumpChatFind(delta: 1 | -1) {
    const ranges = chatFindRangesRef.current;
    if (ranges.length === 0) return;
    const nextIdx = (chatFindIndex + delta + ranges.length) % ranges.length;
    setChatFindIndex(nextIdx);
    applyChatFindHighlights(ranges, nextIdx);
    const scrollEl =
      section.kind === "assistant" ? assistantScrollRef.current : chatScrollRef.current;
    scrollChatFindMatchIntoView(scrollEl, ranges[nextIdx], section.kind === "assistant" ? 96 : 16);
  }

  useEffect(() => {
    function openFind() {
      if (document.querySelector(".zbModalBackdrop")) return;
      if (!isSearchableChatView) return;
      setChatFindOpen(true);
      requestAnimationFrame(() => {
        const input = chatFindInputRef.current;
        if (input) {
          input.focus();
          input.select();
        }
      });
    }
    function onKeyDown(e: KeyboardEvent) {
      if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === "f") {
        if (document.querySelector(".zbModalBackdrop")) return;
        if (!isSearchableChatView) return;
        e.preventDefault();
        e.stopPropagation();
        openFind();
      } else if (e.key === "Escape" && chatFindOpen) {
        e.preventDefault();
        closeChatFind();
      }
    }
    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("zeto:open-chat-find", openFind);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("zeto:open-chat-find", openFind);
    };
  }, [isSearchableChatView, chatFindOpen]);

  useEffect(() => {
    closeChatFind();
    setChatFindQuery("");
  }, [activeFindThreadId]);

  useEffect(() => {
    if (!chatFindOpen || !isSearchableChatView) {
      chatFindRangesRef.current = [];
      clearChatFindHighlights();
      return;
    }
    const scrollEl =
      section.kind === "assistant" ? assistantScrollRef.current : chatScrollRef.current;
    const streamEl = scrollEl?.querySelector<HTMLElement>(".zbThreadStream") ?? null;
    const ranges = collectChatFindRanges(streamEl, chatFindQuery);
    chatFindRangesRef.current = ranges;
    setChatFindMatchCount(ranges.length);
    const queryChanged = chatFindLastQueryRef.current !== chatFindQuery;
    chatFindLastQueryRef.current = chatFindQuery;
    if (ranges.length === 0) {
      setChatFindIndex(0);
      clearChatFindHighlights();
      return;
    }
    const nextIdx = queryChanged ? 0 : Math.min(chatFindIndex, ranges.length - 1);
    if (nextIdx !== chatFindIndex) setChatFindIndex(nextIdx);
    applyChatFindHighlights(ranges, nextIdx);
    if (queryChanged) {
      scrollChatFindMatchIntoView(
        scrollEl,
        ranges[nextIdx],
        section.kind === "assistant" ? 96 : 16,
      );
    }
  }, [
    chatFindOpen,
    chatFindQuery,
    isSearchableChatView,
    section.kind,
    activeFindMsgCount,
    assistantSending,
    sendingChatId,
  ]);

  useEffect(() => () => clearChatFindHighlights(), []);

  return {
    chatFindOpen,
    chatFindQuery,
    setChatFindQuery,
    chatFindMatchCount,
    chatFindIndex,
    chatFindInputRef,
    isSearchableChatView,
    closeChatFind,
    jumpChatFind,
  };
}
