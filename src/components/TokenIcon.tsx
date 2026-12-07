// 토큰 심볼별 24px 원형 아이콘 — 검증된 기본/공식 민트(`official`)만 공식 심볼을 쓰고, 사용자 민트는 모노그램으로 구분한다.

import { useId } from "react";
import { cn } from "@/lib/cn";

export function TokenIcon({
  symbol,
  official = false,
  className,
}: {
  symbol: string;
  /** 기본 토큰(SOL·USDC) 또는 메인넷 공식 프리셋 민트일 때만 true — 임의 민트의 공식 로고 사칭을 막는다. */
  official?: boolean;
  className?: string;
}) {
  const gradId = useId();
  const key = symbol.trim().toUpperCase();
  const base = cn("w-6 h-6 shrink-0 rounded-full overflow-hidden", className);

  if (official && key === "SOL") {
    return (
      <svg viewBox="0 0 24 24" className={base} aria-hidden>
        <circle cx="12" cy="12" r="12" fill="#18181B" />
        <defs>
          <linearGradient id={gradId} x1="5" y1="18" x2="19" y2="6" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#9945FF" />
            <stop offset="100%" stopColor="#14F195" />
          </linearGradient>
        </defs>
        <path
          d="M7.4 15.2a.5.5 0 0 1 .35-.15h9.5a.25.25 0 0 1 .18.43l-1.83 1.83a.5.5 0 0 1-.35.15H5.75a.25.25 0 0 1-.18-.43l1.83-1.83Z"
          fill={`url(#${gradId})`}
        />
        <path
          d="M7.4 6.69a.5.5 0 0 1 .35-.15h9.5a.25.25 0 0 1 .18.43L15.6 8.8a.5.5 0 0 1-.35.15H5.75a.25.25 0 0 1-.18-.43L7.4 6.69Z"
          fill={`url(#${gradId})`}
        />
        <path
          d="M15.6 10.92a.5.5 0 0 0-.35-.15H5.75a.25.25 0 0 0-.18.43l1.83 1.83a.5.5 0 0 0 .35.15h9.5a.25.25 0 0 0 .18-.43l-1.83-1.83Z"
          fill={`url(#${gradId})`}
        />
      </svg>
    );
  }

  if (official && key === "USDC") {
    return (
      <svg viewBox="0 0 24 24" className={base} aria-hidden>
        <circle cx="12" cy="12" r="12" fill="#2775CA" />
        <path
          d="M9.1 6.7a6 6 0 0 0 0 10.6M14.9 6.7a6 6 0 0 1 0 10.6"
          fill="none"
          stroke="#FFFFFF"
          strokeWidth="1.4"
          strokeLinecap="round"
        />
        <path
          d="M12 7.5v9M13.8 10.1c0-.9-.8-1.5-1.8-1.5s-1.8.6-1.8 1.5c0 2.1 3.7 1.3 3.7 3.6 0 1-.8 1.7-1.9 1.7s-1.9-.7-1.9-1.6"
          fill="none"
          stroke="#FFFFFF"
          strokeWidth="1.45"
          strokeLinecap="round"
        />
      </svg>
    );
  }

  if (official && key === "USDT") {
    return (
      <svg viewBox="0 0 24 24" className={base} aria-hidden>
        <circle cx="12" cy="12" r="12" fill="#26A17B" />
        <path
          d="M7.2 7.5h9.6v2.1h-3.65v2.05c2.25.12 3.95.62 3.95 1.22 0 .64-1.85 1.15-4.3 1.23v3.4h-1.6v-3.4c-2.45-.08-4.3-.59-4.3-1.23 0-.6 1.7-1.1 3.95-1.22V9.6H7.2V7.5Z"
          fill="#FFFFFF"
        />
      </svg>
    );
  }

  if (official && key === "PYUSD") {
    return (
      <svg viewBox="0 0 24 24" className={base} aria-hidden>
        <circle cx="12" cy="12" r="12" fill="#0070BA" />
        <path
          d="M9 17V7.5h3.7c1.8 0 3 1.05 3 2.75S14.5 13 12.7 13H10.9v4H9Zm1.9-5.6h1.65c.85 0 1.35-.45 1.35-1.15s-.5-1.15-1.35-1.15H10.9v2.3Z"
          fill="#FFFFFF"
        />
      </svg>
    );
  }

  if (official && key === "EURC") {
    return (
      <svg viewBox="0 0 24 24" className={base} aria-hidden>
        <circle cx="12" cy="12" r="12" fill="#2775CA" />
        <path
          d="M15.4 8.7a4.3 4.3 0 1 0 0 6.6M7.6 10.9h5.2M7.6 13.1h4.6"
          fill="none"
          stroke="#FFFFFF"
          strokeWidth="1.6"
          strokeLinecap="round"
        />
      </svg>
    );
  }

  if (official && key === "USDG") {
    return (
      <svg viewBox="0 0 24 24" className={base} aria-hidden>
        <circle cx="12" cy="12" r="12" fill="#1A1A19" />
        <path
          d="M15.6 9.1a4.4 4.4 0 1 0 .6 4.7H12.4v-1.6h5.3"
          fill="none"
          stroke="#FFFFFF"
          strokeWidth="1.6"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      </svg>
    );
  }

  const label = key.slice(0, 2) || "?";
  return (
    <span
      aria-hidden
      className={cn(
        base,
        "inline-grid place-items-center text-sm font-semibold",
        "bg-[var(--color-ivory-200)] text-[var(--color-ink-700)]",
        "dark:bg-[var(--color-night-700)] dark:text-[var(--color-night-ink-soft)]",
      )}
    >
      {label}
    </span>
  );
}
