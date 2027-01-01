import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { ArrowUp, Loader2, ShieldAlert, Square } from "lucide-react";
import { api } from "../../lib/api";
import {
  briefCeo,
  getOrgCeoChat,
  type OrgProposalItem,
  type OrgSettings,
} from "../../lib/api/apiOrg";
import type { ChatItem } from "../../types";
import { ChatContentRenderer } from "../ChatContentRenderer";
import { clampOrgPermission, type OrgNode } from "./orgModel";
import { OrgProposalModal, PROPOSAL_CATEGORY_LABELS } from "./OrgProposalModal";

function formatCleanUserText(raw: string): string {
  const marker = "Operator's Objective:\n";
  const idx = raw.indexOf(marker);
  if (idx !== -1 && raw.startsWith("You are the CEO of this organization.")) {
    const after = raw.slice(idx + marker.length);
    const endIdx = after.indexOf("\n\nExecutive Mandate:");
    return (endIdx !== -1 ? after.slice(0, endIdx) : after).trim();
  }
  return raw;
}

export function OrgCeoChatTab({
  backendOnline,
  ceoLabel,
  ceoModelId,
  ceoReasoning,
  orgSettings,
  nodes,
  proposals,
  decidingProposalId,
  proposalError,
  onDecideProposal,
  onEnsureOrgSaved,
  onRefreshThreads,
}: {
  readonly backendOnline: boolean;
  readonly ceoLabel: string;
  readonly ceoModelId: string;
  readonly ceoReasoning: string;
  readonly orgSettings: OrgSettings;
  readonly nodes: readonly OrgNode[];
  readonly proposals: readonly OrgProposalItem[];
  readonly decidingProposalId: string | null;
  readonly proposalError: string | null;
  readonly onDecideProposal: (id: string, decision: "approve" | "reject", note?: string) => Promise<boolean>;
  readonly onEnsureOrgSaved: () => Promise<void>;
  readonly onRefreshThreads: () => Promise<void>;
}) {
  const [chatId, setChatId] = useState<string | null>(null);
  const [chatData, setChatData] = useState<ChatItem | null>(null);
  const [loadingChat, setLoadingChat] = useState<boolean>(true);
  const [draft, setDraft] = useState<string>("");
  const [sending, setSending] = useState<boolean>(false);
  const [streamText, setStreamText] = useState<string>("");
  const [error, setError] = useState<string | null>(null);
  const [activeProposalId, setActiveProposalId] = useState<string | null>(null);

  const visibleProposals = useMemo(
    () =>
      proposals.filter(
        (p) => p.status === "pending" || (chatId !== null && p.chatId === chatId),
      ),
    [proposals, chatId],
  );
  const activeProposal = useMemo(
    () => proposals.find((p) => p.id === activeProposalId) ?? null,
    [proposals, activeProposalId],
  );

  const abortRef = useRef<AbortController | null>(null);
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const inputRef = useRef<HTMLTextAreaElement | null>(null);

  const loadCanonicalChat = useCallback(
    async (silent = false) => {
      if (!backendOnline) {
        if (!silent) setLoadingChat(false);
        return;
      }
      if (!silent) setLoadingChat(true);
      try {
        const res = await getOrgCeoChat();
        if (res.ok) {
          setChatId(res.chatId ?? null);
          setChatData(res.chat ?? null);
        }
      } catch {
        // ignore transient fetch errors
      } finally {
        if (!silent) setLoadingChat(false);
      }
    },
    [backendOnline],
  );

  useEffect(() => {
    void loadCanonicalChat(false);
  }, [loadCanonicalChat]);

  useEffect(() => {
    if (!chatId || sending) return;
    if (chatData?.status !== "running") return;
    const id = window.setInterval(() => {
      void loadCanonicalChat(true);
      void onRefreshThreads();
    }, 1800);
    return () => window.clearInterval(id);
  }, [chatId, chatData?.status, sending, loadCanonicalChat, onRefreshThreads]);

  useEffect(() => {
    const el = scrollRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [chatData?.messages.length, streamText]);

  useLayoutEffect(() => {
    const el = inputRef.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 160)}px`;
  }, [draft]);

  useEffect(() => {
    return () => {
      abortRef.current?.abort();
    };
  }, []);

  async function handleSend() {
    const text = draft.trim();
    if (!text || sending) return;
    if (!backendOnline) {
      setError("Backend is offline.");
      return;
    }
    setError(null);
    setSending(true);
    setDraft("");

    if (!chatId) {
      try {
        await onEnsureOrgSaved();
        const res = await briefCeo(text);
        setChatId(res.chatId);
        await Promise.all([loadCanonicalChat(false), onRefreshThreads()]);
      } catch (err) {
        setDraft(text);
        setError(err instanceof Error ? err.message : "Failed to message CEO.");
      } finally {
        setSending(false);
      }
      return;
    }

    const ctrl = new AbortController();
    abortRef.current = ctrl;
    setStreamText("");
    const optimisticUserId = `u-local-${Date.now()}`;
    setChatData((prev) =>
      prev
        ? {
            ...prev,
            status: "running",
            messages: [
              ...prev.messages,
              {
                id: optimisticUserId,
                role: "user",
                author: "You",
                text,
                timestamp: new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }),
              },
            ],
          }
        : prev,
    );

    try {
      const updated = await api.chats.sendMessageStream(
        chatId,
        {
          text,
          modelId: ceoModelId || undefined,
          reasoningEffort: ceoReasoning || undefined,
          permissionLevel: clampOrgPermission(orgSettings.defaultPermissionLevel),
          mode: "task",
          maxSubAgents: orgSettings.allowSubAgents ? orgSettings.maxSubAgents : 0,
          compactSizeTokens: orgSettings.compactSizeTokens,
          agentCharacter: orgSettings.defaultCharacter,
          memorySharing: {
            profile: orgSettings.defaultMemoryProfile,
            preference: orgSettings.defaultMemoryPreference,
            episodic: false,
          },
        },
        {
          onToken: (delta) => setStreamText((cur) => cur + delta),
          onDone: (c) => setChatData(c),
        },
        ctrl.signal,
      );
      if (updated) setChatData(updated);
      await onRefreshThreads();
    } catch (err) {
      if (!ctrl.signal.aborted) {
        setError(err instanceof Error ? err.message : "Failed to send message.");
      }
    } finally {
      if (abortRef.current === ctrl) abortRef.current = null;
      setStreamText("");
      setSending(false);
    }
  }

  const isRunning = sending || chatData?.status === "running";
  const messages = chatData?.messages ?? [];

  return (
    <div className="zbOrgChatShell zbOrgChatShell--single">
      <div className="zbOrgChatMain">
        <div ref={scrollRef} className="zbOrgChatMessages">
          {loadingChat && messages.length === 0 ? (
            <div className="zbOrgChatEmpty">
              <Loader2 size={16} className="zbOrgSpin" />
              <span>Loading…</span>
            </div>
          ) : messages.length === 0 && !isRunning ? (
            <div className="zbOrgChatEmpty">
              <strong style={{ fontSize: 15, color: "var(--ink)" }}>
                {ceoLabel}
              </strong>
            </div>
          ) : (
            <>
              {messages.map((msg) => {
                const isUser = msg.role === "user";
                const text = isUser ? formatCleanUserText(msg.text) : msg.text;
                return (
                  <div
                    key={msg.id}
                    className={`zbOrgChatMsg ${isUser ? "zbOrgChatMsg--user" : "zbOrgChatMsg--ceo"}`}
                  >
                    <span className="zbOrgChatMsgAuthor">
                      {isUser ? "You" : ceoLabel}
                    </span>
                    {isUser ? (
                      <div className="zbOrgChatMsgText">{text}</div>
                    ) : (
                      <ChatContentRenderer text={text} />
                    )}
                  </div>
                );
              })}

              {streamText ? (
                <div className="zbOrgChatMsg zbOrgChatMsg--ceo">
                  <span className="zbOrgChatMsgAuthor">{ceoLabel}</span>
                  <ChatContentRenderer text={streamText} />
                </div>
              ) : isRunning ? (
                <div className="zbOrgChatMsg zbOrgChatMsg--ceo">
                  <span className="zbOrgChatMsgAuthor">{ceoLabel}</span>
                  <span className="zbMuted" style={{ display: "inline-flex", alignItems: "center", gap: 6, fontSize: 12.5 }}>
                    <Loader2 size={13} className="zbOrgSpin" />
                    Thinking…
                  </span>
                </div>
              ) : null}

              {visibleProposals.length > 0 ? (
                <div className="zbOrgChatPropWrap" aria-label="Approval requests">
                  {visibleProposals.map((prop) => {
                    const pending = prop.status === "pending";
                    const p =
                      prop.payload && typeof prop.payload === "object"
                        ? (prop.payload as Record<string, unknown>)
                        : {};
                    const nodeObj =
                      p.node && typeof p.node === "object"
                        ? (p.node as Record<string, unknown>)
                        : p;
                    const empName = typeof nodeObj.employeeName === "string" ? nodeObj.employeeName.trim() : "";
                    const nodeTitle = typeof nodeObj.title === "string" ? nodeObj.title.trim() : "";
                    const model = typeof nodeObj.modelId === "string" ? nodeObj.modelId.trim() : "";
                    const summaryBits = [
                      empName && nodeTitle ? `${empName} · ${nodeTitle}` : nodeTitle || empName,
                      model ? `Model: ${model}` : "",
                      prop.estimatedCost ? `Cost: ${prop.estimatedCost}` : "",
                    ].filter(Boolean);
                    return (
                      <button
                        key={prop.id}
                        type="button"
                        className={`zbOrgChatPropCard${pending ? "" : " zbOrgChatPropCard--decided"}`}
                        onClick={() => setActiveProposalId(prop.id)}
                      >
                        <div className="zbOrgChatPropHead">
                          <div className="zbOrgPropBadges">
                            <ShieldAlert size={13} style={{ color: pending ? "var(--accent)" : "var(--ink-muted)" }} />
                            <span className={`zbWgoCatBadge zbWgoCatBadge--${prop.category}`}>
                              {PROPOSAL_CATEGORY_LABELS[prop.category] ?? prop.category}
                            </span>
                            <strong style={{ fontSize: 13 }}>{prop.title}</strong>
                          </div>
                          <span className={`zbBadge${prop.status === "approved" ? " zbBadge--ok" : ""}`}>
                            {prop.status}
                          </span>
                        </div>
                        <div className="zbOrgChatPropSub">
                          {summaryBits.length > 0 ? summaryBits.join(" · ") : (pending ? "Pending approval" : prop.status)}
                        </div>
                      </button>
                    );
                  })}
                </div>
              ) : null}
            </>
          )}
        </div>

        <OrgProposalModal
          proposal={activeProposal}
          nodes={nodes}
          busy={activeProposal !== null && decidingProposalId === activeProposal.id}
          error={proposalError}
          onClose={() => setActiveProposalId(null)}
          onDecide={async (id, decision, note) => {
            const ok = await onDecideProposal(id, decision, note);
            if (ok) setActiveProposalId(null);
          }}
        />

        <div className="zbOrgChatComposerWrap">
          {error ? (
            <div className="zbOrgBriefError" style={{ maxWidth: 780, margin: "0 auto 6px" }}>
              {error}
            </div>
          ) : null}
          <div className="zbOrgChatComposer">
            <textarea
              ref={inputRef}
              className="zbOrgChatTextarea"
              rows={1}
              value={draft}
              onChange={(e) => {
                setDraft(e.target.value);
                if (error) setError(null);
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !e.shiftKey) {
                  e.preventDefault();
                  void handleSend();
                }
              }}
              placeholder={`Message ${ceoLabel}…`}
            />
            {sending ? (
              <button
                type="button"
                className="zbSendCircle"
                aria-label="Stop response"
                onClick={() => abortRef.current?.abort()}
              >
                <Square size={12} fill="currentColor" />
              </button>
            ) : (
              <button
                type="button"
                className="zbSendCircle"
                aria-label="Send message"
                disabled={!draft.trim() || !backendOnline}
                onClick={() => void handleSend()}
              >
                <ArrowUp size={15} />
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
