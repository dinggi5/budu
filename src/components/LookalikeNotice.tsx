// 유사 주소 경고 — 아는 주소와 앞뒤 글자만 닮은 **다른** 주소일 때의 경고와 글자 비교(주소 포이즈닝 대비).
// 세 곳이 같이 쓴다: 결제 승인 창(`approval/RiskWarnings.tsx` — 판정을 이미 받았으므로 `LookalikeBanner` 만),
// 보내기 시트와 화이트리스트 등록(`LookalikeNotice` — 주소를 적는 동안 백엔드 `check_lookalike` 에 묻는다).
// 판정은 백엔드(`lookalike.rs`)가 한다. 이 파일은 그리기만 한다.

import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ShieldAlert } from "lucide-react";
import { cn } from "@/lib/cn";
import { t } from "@/lib/i18n";
import type { Lookalike, LookalikeSource } from "@/lib/types";

/** `a` 의 글자마다 `b` 와 다른가. 길이가 같으면 자리마다 비교하고, 다르면 앞에서 같은 만큼·뒤에서 같은 만큼만 같은 글자로 본다. */
export function diffMarks(a: string, b: string): boolean[] {
  if (a.length === b.length) return [...a].map((c, i) => c !== b[i]);
  const min = Math.min(a.length, b.length);
  let head = 0;
  while (head < min && a[head] === b[head]) head++;
  let tail = 0;
  while (tail < min - head && a[a.length - 1 - tail] === b[b.length - 1 - tail]) tail++;
  return [...a].map((_, i) => i >= head && i < a.length - tail);
}

function sourceLabel(source: LookalikeSource): string {
  switch (source) {
    case "own":
      return t("내 계정 주소", "One of your own accounts");
    case "trusted":
      return t("화이트리스트에 있는 주소", "An address on your whitelist");
    case "sent":
      return t("전에 보낸 주소", "An address you sent to before");
    default:
      return t("전에 결제한 주소", "An address you paid before");
  }
}

/** 주소 한 줄 — 상대 주소와 다른 글자를 굵은 빨간 글자로. */
function AddrLine({ label, addr, other }: { label: string; addr: string; other: string }) {
  const marks = diffMarks(addr, other);
  return (
    <div>
      <p className="text-[var(--color-ink-500)]">{label}</p>
      <p className="font-mono break-all text-[var(--color-ink-500)]" aria-label={addr}>
        {[...addr].map((c, i) => (
          <span key={i} aria-hidden className={marks[i] ? "font-semibold text-[var(--color-danger)]" : undefined}>
            {c}
          </span>
        ))}
      </p>
    </div>
  );
}

/** 경고 문장 + 두 주소의 글자 비교. */
export function LookalikeBanner({
  addr,
  known,
  source,
  className,
}: {
  addr: string;
  known: string;
  source: LookalikeSource;
  className?: string;
}) {
  return (
    <div role="alert" className={cn("flex items-start gap-1.5 text-sm leading-snug text-[var(--color-danger)]", className)}>
      <ShieldAlert size={12} className="shrink-0 mt-px" />
      <div className="min-w-0 flex flex-col gap-1">
        <p>
          {t(
            "아는 주소와 앞뒤 글자가 비슷하지만 다른 주소입니다. 빨간 글자가 서로 다른 부분입니다. 맞는 주소인지 끝까지 비교하십시오.",
            "This address looks like one you know at the start and end, but it is a different address. Red characters differ — compare the whole address.",
          )}
        </p>
        <AddrLine label={t("이 주소", "This address")} addr={addr} other={known} />
        <AddrLine label={sourceLabel(source)} addr={known} other={addr} />
      </div>
    </div>
  );
}

/** 주소를 적는 곳에 붙이는 경고 — 닮은 아는 주소가 있을 때만 보인다. `scope` 가 바뀌면(네트워크 등) 다시 묻는다. */
export function LookalikeNotice({ addr, scope, className }: { addr: string; scope?: string | number; className?: string }) {
  const a = addr.trim();
  const [hit, setHit] = useState<{ addr: string; found: Lookalike } | null>(null);
  useEffect(() => {
    // 주소 모양이 될 때부터 묻는다(솔라나 주소는 32~44자).
    if (a.length < 32) return;
    let live = true;
    const id = setTimeout(() => {
      invoke<Lookalike | null>("check_lookalike", { to: a })
        .then((found) => live && setHit(found ? { addr: a, found } : null))
        .catch(() => {});
    }, 250);
    return () => {
      live = false;
      clearTimeout(id);
    };
  }, [a, scope]);
  if (!hit || hit.addr !== a) return null;
  return <LookalikeBanner addr={a} known={hit.found.known} source={hit.found.source} className={className} />;
}
