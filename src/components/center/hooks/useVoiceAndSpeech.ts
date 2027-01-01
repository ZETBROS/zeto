import { useEffect, useRef, useState, type Dispatch, type RefObject, type SetStateAction } from "react";
import { api } from "../../../lib/api";
import { cleanTextForSpeech } from "../helpers";
import type { BrowserSpeechRecognitionLike } from "../types";

export function useVoiceAndSpeech({
  chatInputRef,
  assistantInputRef,
  setPrompt,
  setAssistantPrompt,
  assistantVoiceId,
  onAssistantVoiceListeningChange,
}: {
  readonly chatInputRef: RefObject<HTMLTextAreaElement | null>;
  readonly assistantInputRef: RefObject<HTMLTextAreaElement | null>;
  readonly setPrompt: Dispatch<SetStateAction<string>>;
  readonly setAssistantPrompt: Dispatch<SetStateAction<string>>;
  readonly assistantVoiceId?: string;
  readonly onAssistantVoiceListeningChange?: (listening: boolean) => void;
}) {
  const [voiceListeningTarget, setVoiceListeningTarget] = useState<"chat" | "assistant" | null>(
    null,
  );
  const [speakingMsgId, setSpeakingMsgId] = useState<string | null>(null);
  const speechRecRef = useRef<BrowserSpeechRecognitionLike | null>(null);
  const voiceTimerRef = useRef<number | null>(null);
  const voiceModeRef = useRef<"os" | "web" | null>(null);
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const audioUrlRef = useRef<string | null>(null);
  const speakSeqRef = useRef(0);
  const assistantVoiceIdRef = useRef(assistantVoiceId);
  const [callSpeaking, setCallSpeaking] = useState(false);
  const callBufRef = useRef("");
  const callQueueRef = useRef<{ spoken: string; audioPromise: Promise<Blob | null> }[]>([]);
  const callDrainingRef = useRef(false);
  const callEpochRef = useRef(0);
  const callRecRef = useRef<BrowserSpeechRecognitionLike | null>(null);
  const callSilenceTimerRef = useRef<number | null>(null);
  const callFinalTextRef = useRef("");
  const callInterimTextRef = useRef("");
  const callKeepAliveRef = useRef(false);
  const callEchoStreamRef = useRef<MediaStream | null>(null);
  const callLastSpokenRef = useRef("");
  const callPlaybackEndedAtRef = useRef(0);
  const callSpeakingRef = useRef(false);
  const callPausedForPlaybackRef = useRef(false);
  const callResumeTimerRef = useRef<number | null>(null);
  const callRespawnTimerRef = useRef<number | null>(null);
  const callOnUtteranceRef = useRef<((text: string) => void) | null>(null);
  const callLastCommittedRef = useRef<{ norm: string; at: number }>({ norm: "", at: 0 });
  const [callLiveCaption, setCallLiveCaption] = useState("");
  useEffect(() => {
    assistantVoiceIdRef.current = assistantVoiceId;
  }, [assistantVoiceId]);

  function abortActiveCallRec() {
    if (callSilenceTimerRef.current !== null) {
      window.clearTimeout(callSilenceTimerRef.current);
      callSilenceTimerRef.current = null;
    }
    if (callRespawnTimerRef.current !== null) {
      window.clearTimeout(callRespawnTimerRef.current);
      callRespawnTimerRef.current = null;
    }
    if (callRecRef.current) {
      try {
        callRecRef.current.onresult = null;
        callRecRef.current.onend = null;
        callRecRef.current.onerror = null;
        callRecRef.current.abort?.();
        callRecRef.current.stop();
      } catch {
        // ignore
      }
      callRecRef.current = null;
    }
    callFinalTextRef.current = "";
    callInterimTextRef.current = "";
    setCallLiveCaption("");
  }

  function stopCallListening() {
    callKeepAliveRef.current = false;
    callPausedForPlaybackRef.current = false;
    callLastCommittedRef.current = { norm: "", at: 0 };
    if (callResumeTimerRef.current !== null) {
      window.clearTimeout(callResumeTimerRef.current);
      callResumeTimerRef.current = null;
    }
    abortActiveCallRec();
    if (callEchoStreamRef.current) {
      try {
        callEchoStreamRef.current.getTracks().forEach((t) => t.stop());
      } catch {
        // ignore
      }
      callEchoStreamRef.current = null;
    }
  }

  function spawnCallRec(Ctor: new () => BrowserSpeechRecognitionLike) {
    if (!callKeepAliveRef.current || callSpeakingRef.current || callPausedForPlaybackRef.current) {
      return;
    }
    if (callRecRef.current) return;
    try {
      const rec = new Ctor();
      rec.continuous = true;
      rec.interimResults = true;
      rec.lang = navigator.language || "en-US";
      const commitUtterance = () => {
        if (callSilenceTimerRef.current !== null) {
          window.clearTimeout(callSilenceTimerRef.current);
          callSilenceTimerRef.current = null;
        }
        // Never commit buffered audio captured during playback or tail reverb.
        if (callSpeakingRef.current || Date.now() - callPlaybackEndedAtRef.current < 500) {
          callFinalTextRef.current = "";
          callInterimTextRef.current = "";
          setCallLiveCaption("");
          return;
        }
        const combined = `${callFinalTextRef.current} ${callInterimTextRef.current}`.trim();
        abortActiveCallRec();
        if (!combined) return;
        const norm = combined.toLowerCase().replace(/[^\p{L}\p{N}\s]/gu, "").replace(/\s+/g, " ").trim();
        const now = Date.now();
        // Drop WebView2 duplicate interim -> isFinal refinement for the same utterance.
        if (norm && norm === callLastCommittedRef.current.norm && now - callLastCommittedRef.current.at < 2000) {
          return;
        }
        callLastCommittedRef.current = { norm, at: now };
        callOnUtteranceRef.current?.(combined);
      };
      rec.onresult = (ev) => {
        if (callSpeakingRef.current || callPausedForPlaybackRef.current) {
          callFinalTextRef.current = "";
          callInterimTextRef.current = "";
          setCallLiveCaption("");
          return;
        }
        if (Date.now() - callPlaybackEndedAtRef.current < 500) {
          callFinalTextRef.current = "";
          callInterimTextRef.current = "";
          return;
        }
        let interim = "";
        for (let i = ev.resultIndex; i < ev.results.length; i++) {
          const item = ev.results[i];
          const chunk = item?.[0]?.transcript?.trim() ?? "";
          if (!chunk) continue;
          if (item.isFinal) {
            callFinalTextRef.current = callFinalTextRef.current
              ? `${callFinalTextRef.current} ${chunk}`
              : chunk;
          } else {
            interim = interim ? `${interim} ${chunk}` : chunk;
          }
        }
        callInterimTextRef.current = interim;
        const preview = `${callFinalTextRef.current} ${interim}`.trim();
        if (!preview) return;
        setCallLiveCaption(preview);
        if (callSilenceTimerRef.current !== null) {
          window.clearTimeout(callSilenceTimerRef.current);
        }
        callSilenceTimerRef.current = window.setTimeout(commitUtterance, 1150);
      };
      rec.onerror = () => {
        if (callRecRef.current === rec) callRecRef.current = null;
        if (callKeepAliveRef.current && !callSpeakingRef.current && !callPausedForPlaybackRef.current) {
          if (callRespawnTimerRef.current !== null) window.clearTimeout(callRespawnTimerRef.current);
          callRespawnTimerRef.current = window.setTimeout(() => {
            callRespawnTimerRef.current = null;
            spawnCallRec(Ctor);
          }, 250);
        } else if (!callKeepAliveRef.current) {
          setVoiceListeningTarget((cur) => (cur === "assistant" ? null : cur));
        }
      };
      rec.onend = () => {
        if (callRecRef.current === rec) callRecRef.current = null;
        const leftover = `${callFinalTextRef.current} ${callInterimTextRef.current}`.trim();
        if (
          leftover &&
          callKeepAliveRef.current &&
          !callSpeakingRef.current &&
          !callPausedForPlaybackRef.current &&
          Date.now() - callPlaybackEndedAtRef.current >= 500
        ) {
          commitUtterance();
        } else {
          callFinalTextRef.current = "";
          callInterimTextRef.current = "";
          setCallLiveCaption("");
        }
        if (callKeepAliveRef.current && !callSpeakingRef.current && !callPausedForPlaybackRef.current) {
          if (callRespawnTimerRef.current !== null) window.clearTimeout(callRespawnTimerRef.current);
          callRespawnTimerRef.current = window.setTimeout(() => {
            callRespawnTimerRef.current = null;
            spawnCallRec(Ctor);
          }, 140);
        } else if (!callKeepAliveRef.current) {
          setVoiceListeningTarget((cur) => (cur === "assistant" ? null : cur));
        }
      };
      callRecRef.current = rec;
      voiceModeRef.current = "web";
      setVoiceListeningTarget("assistant");
      rec.start();
    } catch {
      callRecRef.current = null;
      if (callKeepAliveRef.current && !callSpeakingRef.current && !callPausedForPlaybackRef.current) {
        if (callRespawnTimerRef.current !== null) window.clearTimeout(callRespawnTimerRef.current);
        callRespawnTimerRef.current = window.setTimeout(() => {
          callRespawnTimerRef.current = null;
          spawnCallRec(Ctor);
        }, 500);
      }
    }
  }

  function getSpeechCtor(): (new () => BrowserSpeechRecognitionLike) | undefined {
    const win = window as unknown as {
      SpeechRecognition?: new () => BrowserSpeechRecognitionLike;
      webkitSpeechRecognition?: new () => BrowserSpeechRecognitionLike;
    };
    return win.SpeechRecognition || win.webkitSpeechRecognition;
  }

  function pauseRecForPlayback() {
    if (callResumeTimerRef.current !== null) {
      window.clearTimeout(callResumeTimerRef.current);
      callResumeTimerRef.current = null;
    }
    callPausedForPlaybackRef.current = true;
    abortActiveCallRec();
  }

  function resumeRecAfterPlayback() {
    callPlaybackEndedAtRef.current = Date.now();
    callPausedForPlaybackRef.current = false;
    if (callResumeTimerRef.current !== null) {
      window.clearTimeout(callResumeTimerRef.current);
    }
    callResumeTimerRef.current = window.setTimeout(() => {
      callResumeTimerRef.current = null;
      if (!callKeepAliveRef.current || callSpeakingRef.current || callPausedForPlaybackRef.current) {
        return;
      }
      const Ctor = getSpeechCtor();
      if (Ctor) spawnCallRec(Ctor);
    }, 520);
  }

  function startCallListening(
    onUtterance: (text: string) => void,
    _onBargeIn?: () => void,
  ) {
    stopCallListening();
    callOnUtteranceRef.current = onUtterance;
    callKeepAliveRef.current = true;
    callPausedForPlaybackRef.current = callSpeakingRef.current;

    const Ctor = getSpeechCtor();
    if (!Ctor) {
      callKeepAliveRef.current = false;
      handleToggleVoiceTyping("assistant");
      return;
    }
    if (!callSpeakingRef.current) {
      spawnCallRec(Ctor);
    }
  }

  function stopCallSpeech() {
    callEpochRef.current += 1;
    callBufRef.current = "";
    callQueueRef.current = [];
    callDrainingRef.current = false;
    callSpeakingRef.current = false;
    stopPhononAudio();
    try {
      window.speechSynthesis?.cancel();
    } catch {
      // ignore
    }
    setCallSpeaking(false);
    setSpeakingMsgId((cur) => (cur === "__call__" ? null : cur));
    resumeRecAfterPlayback();
  }

  function enqueueCallSentence(raw: string) {
    const spoken = cleanTextForSpeech(raw);
    if (!spoken) return;
    // Immediately abort SpeechRecognition before audio starts playing so zero self-echo leaks.
    pauseRecForPlayback();
    const audioPromise = api.tts
      .speak(spoken, assistantVoiceIdRef.current)
      .catch(() => null);
    callQueueRef.current.push({ spoken, audioPromise });
    if (!callDrainingRef.current) {
      void drainCallSpeechQueue(callEpochRef.current);
    }
  }

  async function drainCallSpeechQueue(epoch: number) {
    if (callDrainingRef.current) return;
    callDrainingRef.current = true;
    callSpeakingRef.current = true;
    pauseRecForPlayback();
    setCallSpeaking(true);
    setSpeakingMsgId("__call__");
    try {
      while (callQueueRef.current.length > 0 && callEpochRef.current === epoch) {
        const next = callQueueRef.current.shift()!;
        callLastSpokenRef.current = next.spoken;
        const blob = await next.audioPromise;
        if (callEpochRef.current !== epoch) break;
        if (blob) {
          await new Promise<void>((resolve) => {
            const url = URL.createObjectURL(blob);
            audioUrlRef.current = url;
            const audio = new Audio(url);
            audioRef.current = audio;
            const finish = () => {
              if (audioRef.current === audio) stopPhononAudio();
              resolve();
            };
            audio.onended = finish;
            audio.onerror = () => {
              if (audioRef.current === audio) stopPhononAudio();
              const synth = typeof window !== "undefined" ? window.speechSynthesis : undefined;
              if (!synth || typeof SpeechSynthesisUtterance === "undefined") {
                resolve();
                return;
              }
              const utt = new SpeechSynthesisUtterance(next.spoken);
              utt.onend = () => resolve();
              utt.onerror = () => resolve();
              synth.speak(utt);
            };
            audio.play().catch(() => {
              finish();
            });
          });
        } else {
          await new Promise<void>((resolve) => {
            const synth = typeof window !== "undefined" ? window.speechSynthesis : undefined;
            if (!synth || typeof SpeechSynthesisUtterance === "undefined") {
              resolve();
              return;
            }
            const utt = new SpeechSynthesisUtterance(next.spoken);
            utt.onend = () => resolve();
            utt.onerror = () => resolve();
            synth.speak(utt);
          });
        }
      }
    } finally {
      if (callEpochRef.current === epoch) {
        callDrainingRef.current = false;
        callSpeakingRef.current = false;
        setCallSpeaking(false);
        setSpeakingMsgId((cur) => (cur === "__call__" ? null : cur));
        resumeRecAfterPlayback();
      }
    }
  }

  function pushCallSpeechDelta(delta: string) {
    if (!delta) return;
    callBufRef.current += delta;
    while (callBufRef.current.length > 0) {
      const buf = callBufRef.current;
      const boundary = /^(.*?[.!?])(?:\s+|$)|^([^\n]+)\n+/.exec(buf);
      if (boundary) {
        const matchText = boundary[0];
        const candidate = (boundary[1] ?? boundary[2] ?? "").trim();
        // Avoid splitting on common abbreviations or decimals.
        if (boundary[1] && /(?:e\.g|i\.e|mr|mrs|ms|dr|st|vs)\.$|\d\.$/i.test(candidate)) {
          break;
        }
        callBufRef.current = buf.slice(matchText.length);
        if (candidate) enqueueCallSentence(candidate);
        continue;
      }
      if (buf.length >= 160) {
        const cut = Math.max(buf.lastIndexOf(", ", 150), buf.lastIndexOf(" ", 150));
        if (cut > 40) {
          const piece = buf.slice(0, cut + 1).trim();
          callBufRef.current = buf.slice(cut + 1);
          if (piece) enqueueCallSentence(piece);
          continue;
        }
      }
      break;
    }
  }

  function flushCallSpeech() {
    const rest = callBufRef.current.trim();
    callBufRef.current = "";
    if (rest) enqueueCallSentence(rest);
  }

  function stopPhononAudio() {
    if (audioRef.current) {
      try {
        audioRef.current.pause();
      } catch {
        // ignore
      }
      audioRef.current = null;
    }
    if (audioUrlRef.current) {
      try {
        URL.revokeObjectURL(audioUrlRef.current);
      } catch {
        // ignore
      }
      audioUrlRef.current = null;
    }
  }

  useEffect(() => {
    onAssistantVoiceListeningChange?.(voiceListeningTarget === "assistant");
    return () => {
      if (voiceListeningTarget === "assistant") {
        onAssistantVoiceListeningChange?.(false);
      }
    };
  }, [voiceListeningTarget, onAssistantVoiceListeningChange]);

  useEffect(() => {
    return () => {
      if (voiceTimerRef.current !== null) {
        window.clearTimeout(voiceTimerRef.current);
        voiceTimerRef.current = null;
      }
      try {
        speechRecRef.current?.abort?.();
        speechRecRef.current?.stop();
      } catch {
        // ignore
      }
      speechRecRef.current = null;
      stopCallListening();
      stopCallSpeech();
      stopPhononAudio();
      try {
        window.speechSynthesis?.cancel();
      } catch {
        // ignore
      }
    };
  }, []);

  function stopVoiceListening(sendOsToggle = false) {
    if (voiceTimerRef.current !== null) {
      window.clearTimeout(voiceTimerRef.current);
      voiceTimerRef.current = null;
    }
    if (speechRecRef.current) {
      try {
        speechRecRef.current.onend = null;
        speechRecRef.current.onerror = null;
        speechRecRef.current.stop();
      } catch {
        // ignore
      }
      speechRecRef.current = null;
    }
    if (sendOsToggle && voiceModeRef.current === "os") {
      void api.system.voiceTyping().catch(() => {});
    }
    voiceModeRef.current = null;
    setVoiceListeningTarget(null);
  }

  function startWebSpeechFallback(target: "chat" | "assistant") {
    const win = window as unknown as {
      SpeechRecognition?: new () => BrowserSpeechRecognitionLike;
      webkitSpeechRecognition?: new () => BrowserSpeechRecognitionLike;
    };
    const Ctor = win.SpeechRecognition || win.webkitSpeechRecognition;
    if (!Ctor) {
      voiceModeRef.current = null;
      setVoiceListeningTarget(null);
      return;
    }
    try {
      const rec = new Ctor();
      rec.continuous = true;
      rec.interimResults = false;
      rec.lang = navigator.language || "en-US";
      rec.onresult = (ev) => {
        let added = "";
        for (let i = ev.resultIndex; i < ev.results.length; i++) {
          const item = ev.results[i];
          if (item?.isFinal) {
            const chunk = item[0]?.transcript?.trim() ?? "";
            if (chunk) added += (added ? " " : "") + chunk;
          }
        }
        if (!added) return;
        const append = (prev: string) => {
          const trimmedEnd = prev.trimEnd();
          return trimmedEnd ? `${trimmedEnd} ${added}` : added;
        };
        if (target === "assistant") {
          setAssistantPrompt(append);
        } else {
          setPrompt(append);
        }
      };
      rec.onerror = () => {
        speechRecRef.current = null;
        voiceModeRef.current = null;
        setVoiceListeningTarget(null);
      };
      rec.onend = () => {
        speechRecRef.current = null;
        voiceModeRef.current = null;
        setVoiceListeningTarget(null);
      };
      speechRecRef.current = rec;
      voiceModeRef.current = "web";
      rec.start();
    } catch {
      speechRecRef.current = null;
      voiceModeRef.current = null;
      setVoiceListeningTarget(null);
    }
  }

  function handleToggleVoiceTyping(target: "chat" | "assistant") {
    if (voiceListeningTarget === target) {
      stopVoiceListening(true);
      return;
    }
    if (voiceListeningTarget !== null) {
      stopVoiceListening(false);
    }
    const el = target === "assistant" ? assistantInputRef.current : chatInputRef.current;
    if (el) {
      el.focus();
      const end = el.value.length;
      try {
        el.setSelectionRange(end, end);
      } catch {
        // ignore
      }
    }
    setVoiceListeningTarget(target);
    voiceTimerRef.current = window.setTimeout(() => {
      voiceTimerRef.current = null;
      const inputEl = target === "assistant" ? assistantInputRef.current : chatInputRef.current;
      inputEl?.focus();
      void api.system
        .voiceTyping()
        .then((res) => {
          if (res?.ok && res.triggered !== false) {
            voiceModeRef.current = "os";
          } else {
            startWebSpeechFallback(target);
          }
        })
        .catch(() => {
          startWebSpeechFallback(target);
        });
    }, 70);
  }

  function speakWithBrowserFallback(msgId: string, spoken: string) {
    const synth = typeof window !== "undefined" ? window.speechSynthesis : undefined;
    if (!synth || typeof SpeechSynthesisUtterance === "undefined") {
      setSpeakingMsgId((cur) => (cur === msgId ? null : cur));
      return;
    }
    synth.cancel();
    const utt = new SpeechSynthesisUtterance(spoken);
    utt.onend = () => setSpeakingMsgId((cur) => (cur === msgId ? null : cur));
    utt.onerror = () => setSpeakingMsgId((cur) => (cur === msgId ? null : cur));
    setSpeakingMsgId(msgId);
    synth.speak(utt);
  }

  function handleToggleSpeak(msgId: string, rawText: string, useAssistantPhonon = true) {
    const synth = typeof window !== "undefined" ? window.speechSynthesis : undefined;
    if (speakingMsgId === msgId) {
      speakSeqRef.current += 1;
      stopPhononAudio();
      synth?.cancel();
      setSpeakingMsgId(null);
      return;
    }
    const seq = ++speakSeqRef.current;
    stopPhononAudio();
    synth?.cancel();
    const spoken = cleanTextForSpeech(rawText);
    if (!spoken) {
      setSpeakingMsgId(null);
      return;
    }
    if (useAssistantPhonon) {
      setSpeakingMsgId(msgId);
      void api.tts
        .speak(spoken, assistantVoiceIdRef.current)
        .then(async (blob) => {
          if (speakSeqRef.current !== seq) return;
          const url = URL.createObjectURL(blob);
          audioUrlRef.current = url;
          const audio = new Audio(url);
          audioRef.current = audio;
          audio.onended = () => {
            if (speakSeqRef.current === seq) {
              stopPhononAudio();
              setSpeakingMsgId((cur) => (cur === msgId ? null : cur));
            }
          };
          audio.onerror = () => {
            if (speakSeqRef.current === seq) {
              stopPhononAudio();
              speakWithBrowserFallback(msgId, spoken);
            }
          };
          await audio.play();
        })
        .catch(() => {
          if (speakSeqRef.current === seq) {
            speakWithBrowserFallback(msgId, spoken);
          }
        });
      return;
    }
    speakWithBrowserFallback(msgId, spoken);
  }

  return {
    voiceListeningTarget,
    speakingMsgId,
    callSpeaking,
    callLiveCaption,
    stopVoiceListening,
    handleToggleVoiceTyping,
    handleToggleSpeak,
    startCallListening,
    stopCallListening,
    pushCallSpeechDelta,
    flushCallSpeech,
    stopCallSpeech,
  };
}
