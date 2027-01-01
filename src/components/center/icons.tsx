import {
  Bot,
  Brain,
  Clock,
  Database,
  FileCode2,
  FileText,
  FolderSearch,
  Globe,
  HelpCircle,
  Laptop,
  ListChecks,
  Minimize2,
  PenLine,
  ScrollText,
  Target,
  Terminal,
  Wrench,
  Zap,
} from "lucide-react";
import type { ExecutionMode, StepTrace } from "../../types";
import type { MaActivityPhase } from "../../lib/maOrb";

export function renderModeIcon(mode: ExecutionMode | string, size = 14, color?: string) {
  const style = { ...(color ? { color } : {}), flexShrink: 0 };
  if (mode === "goal") return <Target size={size} style={style} />;
  if (mode === "plan") return <ListChecks size={size} style={style} />;
  if (mode === "compact") return <Minimize2 size={size} style={style} />;
  if (mode === "task") return <Zap size={size} style={style} />;
  if (mode === "canvas") return <PenLine size={size} style={style} />;
  if (mode === "schedule") return <Clock size={size} style={{ color: "var(--orange, #f97316)", flexShrink: 0 }} />;
  return <Zap size={size} style={style} />;
}

export function renderStepIcon(step: StepTrace) {
  if (step.kind === "thought") {
    return <Brain size={13} style={{ color: "var(--ink-muted)", flexShrink: 0 }} />;
  }
  if (step.kind === "command") {
    return <Terminal size={13} style={{ color: "var(--accent)", flexShrink: 0 }} />;
  }
  if (step.kind === "browser") {
    return <Globe size={13} style={{ color: "var(--ok)", flexShrink: 0 }} />;
  }
  if (step.kind === "edit") {
    return <FileCode2 size={13} style={{ color: "var(--accent)", flexShrink: 0 }} />;
  }
  const lbl = step.label;
  const lower = lbl.toLowerCase();
  if (lbl.startsWith("Asked user") || lbl.startsWith("User answer delivered")) {
    return <HelpCircle size={13} style={{ color: "var(--orange, #f97316)", flexShrink: 0 }} />;
  }
  if (
    lbl.startsWith("Set timer") ||
    lbl.startsWith("Added schedule") ||
    lbl.startsWith("Updated schedule") ||
    lbl.startsWith("Deleted schedule")
  ) {
    return <Clock size={13} style={{ color: "var(--orange, #f97316)", flexShrink: 0 }} />;
  }
  if (
    lbl.startsWith("Saved memory") ||
    lbl.startsWith("Memory already stored") ||
    lbl.startsWith("Listed memories") ||
    lbl.startsWith("Deleted memory")
  ) {
    return <Database size={13} style={{ color: "var(--ok, #22c55e)", flexShrink: 0 }} />;
  }
  if (
    lbl.startsWith("Spawned sub-agent") ||
    lbl.startsWith("Stopped sub-agent") ||
    lbl.startsWith("Stopped all sub-agents") ||
    lbl.startsWith("Deleted agent chat") ||
    lbl.startsWith("Deleted all agent chats") ||
    lbl.startsWith("Asked agent") ||
    lbl.startsWith("Checked sub-agent") ||
    lbl.startsWith("Listed active agents") ||
    lbl.startsWith("Listed available models")
  ) {
    return <Bot size={13} style={{ color: "#a855f7", flexShrink: 0 }} />;
  }
  if (lbl.startsWith("Compacted earlier context")) {
    return <Minimize2 size={13} style={{ color: "var(--accent)", flexShrink: 0 }} />;
  }
  if (lbl.startsWith("Listed files")) {
    return <FolderSearch size={13} style={{ color: "var(--accent)", flexShrink: 0 }} />;
  }
  if (lbl.startsWith("Read ")) {
    return <FileText size={13} style={{ color: "var(--ink-secondary)", flexShrink: 0 }} />;
  }
  if (lower.includes("desktop") || lower.includes("window") || lower.includes("computer")) {
    return <Laptop size={13} style={{ color: "var(--ok)", flexShrink: 0 }} />;
  }
  if (lbl.startsWith("Created ")) {
    return <ScrollText size={13} style={{ color: "var(--accent)", flexShrink: 0 }} />;
  }
  return <Wrench size={13} style={{ color: "var(--ink-secondary)", flexShrink: 0 }} />;
}

export function renderLiveActivityIcon(actKind?: string) {
  if (actKind === "command") {
    return <Terminal size={12.5} style={{ color: "var(--ink-secondary)", flexShrink: 0 }} />;
  }
  if (actKind === "edit") {
    return <FileCode2 size={12.5} style={{ color: "var(--ink-secondary)", flexShrink: 0 }} />;
  }
  if (actKind === "browser") {
    return <Globe size={12.5} style={{ color: "var(--ink-secondary)", flexShrink: 0 }} />;
  }
  if (actKind === "question") {
    return <HelpCircle size={12.5} style={{ color: "var(--orange, #f97316)", flexShrink: 0 }} />;
  }
  if (actKind === "compact") {
    return <Minimize2 size={12.5} style={{ color: "var(--accent)", flexShrink: 0 }} />;
  }
  if (actKind === "subagent") {
    return <Bot size={12.5} style={{ color: "#a855f7", flexShrink: 0 }} />;
  }
  if (actKind === "schedule") {
    return <Clock size={12.5} style={{ color: "var(--orange, #f97316)", flexShrink: 0 }} />;
  }
  if (actKind === "memory") {
    return <Database size={12.5} style={{ color: "var(--ok, #22c55e)", flexShrink: 0 }} />;
  }
  return null;
}

export function renderMaActivityIcon(phase: MaActivityPhase, isTaskTool: boolean) {
  if (phase === "typing") {
    return (
      <span className="zbMaTypingDots">
        <span className="zbMaTypingDot" />
        <span className="zbMaTypingDot" />
        <span className="zbMaTypingDot" />
      </span>
    );
  }
  if (phase === "browser") return <Globe size={15} className="zbMaSymSpin" />;
  if (phase === "agent") return <Bot size={15} className="zbMaSymBob" />;
  if (phase === "schedule") return <Clock size={15} className="zbMaSymTick" />;
  if (phase === "memory") return <Brain size={15} className="zbMaSymPulse" />;
  if (phase === "question") return <HelpCircle size={15} className="zbMaSymBob" />;
  if (phase === "tool") {
    return isTaskTool ? (
      <ListChecks size={15} className="zbMaSymPulse" />
    ) : (
      <Wrench size={14} className="zbMaSymTilt" />
    );
  }
  return <span className="zbThinkPulse zbThinkPulse--sm" aria-hidden="true" />;
}
