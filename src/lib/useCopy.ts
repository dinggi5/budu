import { useCallback, useEffect, useRef, useState } from "react";

/** 클립보드 복사 + 잠깐 "복사됨" 표시. 복사한 문자열과 요청 세대를 묶어 대상이 바뀌거나 언마운트된 뒤 잘못 표시되지 않게 한다. */
export function useCopy(): [boolean, (text: string) => Promise<boolean>, string | null] {
  const [copiedText, setCopiedText] = useState<string | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const seq = useRef(0);
  const mounted = useRef(true);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      clearTimeout(timer.current);
    };
  }, []);

  const copy = useCallback(async (text: string): Promise<boolean> => {
    const mySeq = ++seq.current;
    clearTimeout(timer.current);
    setCopiedText(null);
    if (!navigator.clipboard?.writeText) return false;
    try {
      await navigator.clipboard.writeText(text);
      if (!mounted.current || seq.current !== mySeq) return true;
      setCopiedText(text);
      timer.current = setTimeout(() => {
        if (mounted.current && seq.current === mySeq) setCopiedText(null);
      }, 1400);
      return true;
    } catch {
      return false;
    }
  }, []);

  return [copiedText !== null, copy, copiedText];
}
