import { useCallback, useEffect, useState } from "react";
import { Check, GraduationCap, Loader2, Settings, Trash2, X } from "lucide-react";
import type { AssistantProfile } from "../../types";
import { api } from "../../lib/api";
import { CustomSelect } from "../CustomSelect";
import { PERMISSION_LEVELS } from "./constants";
import { AssistantVoiceSection } from "./AssistantVoiceSection";
import type { ModelOption, ReasoningCapInfo } from "./types";

interface LearnReviewItem {
  readonly id: string;
  readonly name: string;
  readonly description: string;
  readonly skillPath: string;
  readonly content: string;
  readonly status: "pending_review" | "approved" | "rejected";
  readonly createdAt: string;
}

export function AssistantSettingsModal({
  assistant,
  modelOptions,
  assistantReasoningCap,
  onUpdateAssistant,
  onOpenSettings,
  onClose,
}: {
  readonly assistant: AssistantProfile;
  readonly modelOptions: readonly ModelOption[];
  readonly assistantReasoningCap: ReasoningCapInfo;
  readonly onUpdateAssistant: (patch: Partial<Omit<AssistantProfile, "messages">>) => void;
  readonly onOpenSettings?: (tab?: "api-keys" | "oauth") => void;
  readonly onClose: () => void;
}) {
  const [learnEnabled, setLearnEnabled] = useState(false);
  const [idleMinutes, setIdleMinutes] = useState(10);
  const [minMessages, setMinMessages] = useState(4);
  const [reviews, setReviews] = useState<readonly LearnReviewItem[]>([]);
  const [learnBusy, setLearnBusy] = useState(false);
  const [learnMsg, setLearnMsg] = useState("");
  const [expandedId, setExpandedId] = useState<string | null>(null);
  const [draftContent, setDraftContent] = useState<Record<string, string>>({});

  const refreshLearn = useCallback(async () => {
    try {
      const res = await api.learnMode.getOverview();
      setLearnEnabled(res.settings.enabled);
      setIdleMinutes(res.settings.idleMinutes);
      setMinMessages(res.settings.minMessages);
      setReviews(res.reviews);
    } catch {
      // Backend offline or unavailable
    }
  }, []);

  useEffect(() => {
    void refreshLearn();
  }, [refreshLearn]);

  const updateLearnSettings = async (patch: {
    enabled?: boolean;
    idleMinutes?: number;
    minMessages?: number;
  }) => {
    try {
      const res = await api.learnMode.saveSettings(patch);
      setLearnEnabled(res.settings.enabled);
      setIdleMinutes(res.settings.idleMinutes);
      setMinMessages(res.settings.minMessages);
    } catch (e) {
      setLearnMsg(e instanceof Error ? e.message : "Failed to save Learn Mode settings.");
    }
  };

  const handleRunLearnNow = async () => {
    setLearnBusy(true);
    setLearnMsg("");
    try {
      const res = await api.learnMode.runNow();
      setLearnMsg(
        res.created && res.created > 0
          ? `Created ${res.created} new skill — review below.`
          : res.message || res.reason || "No new skill created.",
      );
      await refreshLearn();
    } catch (e) {
      setLearnMsg(e instanceof Error ? e.message : "Learn pass failed.");
    } finally {
      setLearnBusy(false);
    }
  };

  const handleApprove = async (item: LearnReviewItem) => {
    try {
      await api.learnMode.approveReview(item.id, {
        content: draftContent[item.id] ?? item.content,
      });
      await refreshLearn();
    } catch (e) {
      setLearnMsg(e instanceof Error ? e.message : "Failed to approve skill.");
    }
  };

  const handleReject = async (item: LearnReviewItem) => {
    try {
      await api.learnMode.rejectReview(item.id);
      await refreshLearn();
    } catch (e) {
      setLearnMsg(e instanceof Error ? e.message : "Failed to remove skill.");
    }
  };

  const pendingReviews = reviews.filter((r) => r.status === "pending_review");
  return (
    <div
      className="zbModalBackdrop zbModalBackdrop--blur"
      role="dialog"
      aria-modal="true"
      aria-label="Assistant settings"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="zbEditGroupieModal zbAssistantSettingsModal">
        <header className="zbEditGroupieHeader">
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <Settings size={16} style={{ color: "var(--accent)" }} />
            <h2 className="zbEditGroupieTitle">Assistant settings</h2>
          </div>
          <button
            type="button"
            className="zbRowActionBtn"
            style={{ width: 30, height: 30 }}
            aria-label="Close assistant settings"
            onClick={onClose}
          >
            <X size={16} />
          </button>
        </header>

        <div className="zbEditGroupieBody">
          <div className="zbEditGroupieSection">
            <label className="zbEditGroupieLabel" htmlFor="asst-name-input">
              Name
            </label>
            <input
              id="asst-name-input"
              className="zbInput"
              value={assistant.name}
              onChange={(e) => onUpdateAssistant({ name: e.target.value })}
              placeholder="ZetBros Head Agent"
            />
          </div>

          <div className="zbEditGroupieSection">
            <label className="zbEditGroupieLabel">Model</label>
            {modelOptions.length > 0 ? (
              <CustomSelect
                ariaLabel="Assistant model"
                block
                value={assistant.modelId}
                options={modelOptions}
                onChange={(modelId) => onUpdateAssistant({ modelId })}
              />
            ) : (
              <div className="zbNoModelInline">
                <span>Add an API key and fetch models in Settings to choose a model.</span>
                <div className="zbNoModelActions">
                  <button
                    type="button"
                    className="zbBtn zbBtn--primary"
                    style={{ padding: "4px 10px", fontSize: 12 }}
                    onClick={() => onOpenSettings?.("api-keys")}
                  >
                    Models
                  </button>
                </div>
              </div>
            )}
          </div>

          {assistantReasoningCap.levels.length > 0 ? (
            <div className="zbEditGroupieSection">
              <label className="zbEditGroupieLabel">Reasoning Effort</label>
              <div className="zbSegmentBar" role="group" aria-label="Reasoning effort">
                {assistantReasoningCap.levels.map((lvl) => (
                  <button
                    key={lvl.id}
                    type="button"
                    className={`zbSegmentBtn${assistant.reasoning === lvl.id ? " zbSegmentBtn--active" : ""}`}
                    onClick={() => onUpdateAssistant({ reasoning: lvl.id })}
                  >
                    {lvl.label}
                  </button>
                ))}
              </div>
            </div>
          ) : null}

          <div className="zbEditGroupieSection">
            <label className="zbEditGroupieLabel">Permission Level</label>
            <div className="zbSegmentBar" role="group" aria-label="Assistant permission level">
              {PERMISSION_LEVELS.map((p) => (
                <button
                  key={p.id}
                  type="button"
                  title={p.description}
                  className={`zbSegmentBtn${(assistant.permissionLevel ?? "full") === p.id ? " zbSegmentBtn--active" : ""}`}
                  onClick={() => onUpdateAssistant({ permissionLevel: p.id })}
                >
                  {p.label}
                </button>
              ))}
            </div>
          </div>

          <div className="zbEditGroupieSection">
            <label className="zbEditGroupieLabel" htmlFor="asst-instructions-input">
              Instructions
            </label>
            <textarea
              id="asst-instructions-input"
              className="zbEditGroupieTextarea"
              value={assistant.instructions}
              onChange={(e) => onUpdateAssistant({ instructions: e.target.value })}
              placeholder="System directive for your assistant…"
            />
          </div>

          <AssistantVoiceSection
            activeVoiceId={assistant.voiceId}
            onSelectVoice={(voiceId) => onUpdateAssistant({ voiceId })}
          />

          <div
            className="zbEditGroupieSection"
            style={{ borderTop: "1px solid var(--border)", paddingTop: 14, marginTop: 6 }}
          >
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
              <label
                className="zbEditGroupieLabel"
                style={{ display: "flex", alignItems: "center", gap: 6, margin: 0 }}
              >
                <GraduationCap size={14} style={{ color: "var(--accent)" }} />
                Learn Mode (Idle Skill Creator)
              </label>
              <button
                type="button"
                className={`zbSegmentBtn${learnEnabled ? " zbSegmentBtn--active" : ""}`}
                style={{ minWidth: 64, padding: "4px 10px" }}
                onClick={() => void updateLearnSettings({ enabled: !learnEnabled })}
              >
                {learnEnabled ? "On" : "Off"}
              </button>
            </div>
            <p className="zbMuted" style={{ fontSize: 12, margin: "6px 0 10px", lineHeight: 1.45 }}>
              When Zeto is idle, your Main Assistant reviews recent chats and saves reusable skills usable by any agent.
            </p>
            <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
              <label style={{ fontSize: 12, display: "flex", alignItems: "center", gap: 6 }}>
                <span className="zbMuted">Idle delay (min)</span>
                <input
                  type="number"
                  min={1}
                  max={240}
                  className="zbInput"
                  style={{ width: 68, padding: "4px 8px", fontSize: 12 }}
                  value={idleMinutes}
                  onChange={(e) => {
                    const v = Math.max(1, Math.min(240, Number(e.target.value) || 10));
                    setIdleMinutes(v);
                  }}
                  onBlur={() => void updateLearnSettings({ idleMinutes })}
                />
              </label>
              <label style={{ fontSize: 12, display: "flex", alignItems: "center", gap: 6 }}>
                <span className="zbMuted">Min messages</span>
                <input
                  type="number"
                  min={2}
                  max={100}
                  className="zbInput"
                  style={{ width: 62, padding: "4px 8px", fontSize: 12 }}
                  value={minMessages}
                  onChange={(e) => {
                    const v = Math.max(2, Math.min(100, Number(e.target.value) || 4));
                    setMinMessages(v);
                  }}
                  onBlur={() => void updateLearnSettings({ minMessages })}
                />
              </label>
              <button
                type="button"
                className="zbBtn zbBtn--primary"
                style={{ padding: "5px 10px", fontSize: 12, marginLeft: "auto", display: "inline-flex", alignItems: "center", gap: 6 }}
                disabled={learnBusy}
                onClick={() => void handleRunLearnNow()}
              >
                {learnBusy ? <Loader2 size={12} className="zbSpin" /> : <GraduationCap size={12} />}
                {learnBusy ? "Learning…" : "Learn now"}
              </button>
            </div>
            {learnMsg ? (
              <div className="zbMuted" style={{ fontSize: 12, marginTop: 8 }}>
                {learnMsg}
              </div>
            ) : null}

            {pendingReviews.length > 0 ? (
              <div style={{ marginTop: 12, display: "flex", flexDirection: "column", gap: 8 }}>
                <div className="zbEditGroupieLabel" style={{ margin: 0 }}>
                  Pending review ({pendingReviews.length})
                </div>
                {pendingReviews.map((item) => {
                  const isOpen = expandedId === item.id;
                  return (
                    <div
                      key={item.id}
                      style={{
                        border: "1px solid var(--border)",
                        borderRadius: 10,
                        padding: "9px 10px",
                        background: "var(--bg-subtle, rgba(255,255,255,0.03))",
                      }}
                    >
                      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                        <button
                          type="button"
                          onClick={() => setExpandedId(isOpen ? null : item.id)}
                          style={{
                            background: "transparent",
                            border: "none",
                            padding: 0,
                            textAlign: "left",
                            cursor: "pointer",
                            color: "var(--ink)",
                            flex: 1,
                            minWidth: 0,
                          }}
                        >
                          <div style={{ fontWeight: 600, fontSize: 12.5 }}>{item.name}</div>
                          <div className="zbMuted" style={{ fontSize: 11.5 }}>{item.description}</div>
                        </button>
                        <button
                          type="button"
                          className="zbBtn"
                          style={{ padding: "4px 8px", fontSize: 11.5, display: "inline-flex", alignItems: "center", gap: 4 }}
                          title="Approve skill"
                          onClick={() => void handleApprove(item)}
                        >
                          <Check size={12} /> Approve
                        </button>
                        <button
                          type="button"
                          className="zbRowActionBtn"
                          style={{ width: 26, height: 26 }}
                          title="Remove learned skill"
                          aria-label={`Remove ${item.name}`}
                          onClick={() => void handleReject(item)}
                        >
                          <Trash2 size={13} />
                        </button>
                      </div>
                      {isOpen ? (
                        <textarea
                          className="zbEditGroupieTextarea"
                          style={{ marginTop: 8, minHeight: 110, fontSize: 12, fontFamily: "var(--font-mono, monospace)" }}
                          value={draftContent[item.id] ?? item.content}
                          onChange={(e) =>
                            setDraftContent((prev) => ({ ...prev, [item.id]: e.target.value }))
                          }
                        />
                      ) : null}
                    </div>
                  );
                })}
              </div>
            ) : null}
          </div>
        </div>
      </div>
    </div>
  );
}
