import { useEffect, useState } from "react";

export function useStreamClock(active: boolean): number {
  const [streamNowMs, setStreamNowMs] = useState<number>(() => Date.now());

  useEffect(() => {
    if (!active) return;
    setStreamNowMs(Date.now());
    const id = window.setInterval(() => setStreamNowMs(Date.now()), 100);
    return () => window.clearInterval(id);
  }, [active]);

  return streamNowMs;
}
