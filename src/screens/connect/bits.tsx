// AI 연결 화면 여러 곳이 같이 쓰는 이름·도구 목록·작은 조각.

import { cn } from "@/lib/cn";
import type { AgentId, ConnectError } from "@/lib/types";
import { muted } from "@/components/win";

export const NAME: Record<AgentId, string> = { "claude-code": "Claude Code", codex: "Codex", antigravity: "Antigravity" };

export type Runner = { busy: boolean; error: ConnectError | null; connect: () => void };

export function Mono({ text }: { text: string }) {
  return <p className={cn("mt-1.5 font-mono text-sm break-all select-text", muted)}>{text}</p>;
}

export const TOOLS: { name: string; ko: string; en: string }[] = [
  { name: "get_wallet_status", ko: "지갑 주소·네트워크·한도 읽기", en: "Read address, network and limits" },
  { name: "get_balances", ko: "USDC·SOL 잔액 읽기", en: "Read USDC and SOL balances" },
  { name: "get_history", ko: "결제 기록 읽기", en: "Read payment history" },
  { name: "x402_fetch", ko: "URL 을 부르고 402 면 결제 요청", en: "Call a URL and ask to pay on 402" },
];

export const day = (ts: number) => new Date(ts * 1000).toLocaleDateString();
export const none = (v: string) => v === "0" || v === "";
