// AI 연결 화면 오른쪽 상세 — 연결 상태·등록·위임장·최근 결제·키 회수·MCP 도구.

import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { withUnlock } from "@/lib/sealUnlock";
import { Check, Copy, Loader2 } from "lucide-react";
import { cn } from "@/lib/cn";
import { useCopy } from "@/lib/useCopy";
import { t } from "@/lib/i18n";
import type { AgentId, AgentView, ConnectStatus } from "@/lib/types";
import { Eyebrow, GhostButton, PageTitle, Skel, Tag, hairline, ink, inkSoft, muted } from "@/components/win";
import { Mandate } from "./Mandate";
import { Mono, NAME, type Runner, TOOLS } from "./bits";

const isWindows =
  typeof navigator !== "undefined" &&
  (/windows/i.test(navigator.userAgent) || /^win/i.test(navigator.platform));

/** PowerShell 작은따옴표 인용 — ASCII `'` 와 유니코드 굽은 작은따옴표(`‘` `’` `‚` `‛`)를 모두 이중 이스케이프. */
const psSingleQuote = (s: string) => `'${s.replace(/['\u2018\u2019\u201A\u201B]/g, "$&$&")}'`;

export function PathCopy({ path }: { path: string }) {
  const [copied, copy] = useCopy();
  return (
    <div className="mt-6">
      <GhostButton onClick={() => copy(path)}>
        {copied ? <Check size={13} /> : <Copy size={13} />}
        {t("경로 복사", "Copy path")}
      </GhostButton>
      <Mono text={path} />
    </div>
  );
}

export function AgentDetail({
  id,
  view,
  reg,
  status,
  runner,
  shellQuoted,
  mcpPath,
  tempNoPath,
  onChanged,
  loading,
  late,
}: {
  id: AgentId;
  view: AgentView | null;
  reg: { on: boolean; other: boolean; keyed: boolean };
  status: ConnectStatus | null;
  runner: Runner;
  shellQuoted: string;
  mcpPath: string;
  tempNoPath: boolean;
  onChanged: () => void;
  /** 등록 상태를 아직 못 읽었다 — 상태 줄 대신 (늦으면) 회색 자리표시. */
  loading: boolean;
  late: boolean;
}) {
  const name = NAME[id];
  // 대행할 길이 있나 — Claude Code·Codex 는 CLI, Antigravity 는 설정 폴더.
  const cliPath = id === "claude-code" ? status?.cli_path : id === "codex" ? status?.codex_path : status?.ag_installed ? "ok" : null;
  const [copied, copy] = useCopy();
  // 손으로 등록하는 명령 — 에이전트 이름을 싣는다. 복사하기 전에 키를 만들어 둔다(없으면 사이드카가 키 없이 요청한다).
  // Antigravity 는 명령이 아니라 ~/.gemini/config/mcp_config.json 의 mcpServers 에 넣을 항목.
  const agJson = JSON.stringify({ budu: { command: mcpPath, args: [], env: { BUDU_AGENT: "antigravity" } } }, null, 2);
  // 수동 명령 머리 — Windows 는 백엔드가 찾은 CLI 절대경로를 그대로 실행해 WindowsApps 별칭 충돌·내장본 누락을 막고,
  // macOS 는 데스크톱 내장 CLI(ChatGPT Codex · Claude 데스크톱)만 절대경로로 감싼다(백엔드 platform.rs 와 일치).
  const isMacBundled = (path: string) =>
    path.endsWith("/ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex") ||
    path.includes("/Library/Application Support/Claude/claude-code/");
  const head = (path: string | null | undefined, name: string) => {
    if (!path) return name;
    if (isWindows) return `& ${psSingleQuote(path)}`;
    return isMacBundled(path) ? `'${path.replace(/'/g, `'\\''`)}'` : name;
  };
  const claude = head(status?.cli_path, "claude");
  const codex = head(status?.codex_path, "codex");
  const addCmd =
    id === "claude-code"
      ? `${claude} mcp add --scope user budu -e BUDU_AGENT=claude-code -- ${shellQuoted}`
      : `${codex} mcp add budu --env BUDU_AGENT=codex -- ${shellQuoted}`;
  const manualCmd =
    id === "antigravity" ? agJson : id === "claude-code" ? `${claude} mcp remove --scope user budu; ${addCmd}` : `${codex} mcp remove budu; ${addCmd}`;
  const copyCmd = async () => {
    if (tempNoPath || !mcpPath) return;
    try {
      await withUnlock(() => invoke("prepare_agent_key", { id }));
      copy(manualCmd);
    } catch (e) {
      setMsg({ ok: false, text: String(e) });
    }
  };

  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const keyless = reg.on && (!reg.keyed || !view?.registered);
  const tone: "ok" | "bad" | "idle" = reg.other || keyless ? "bad" : reg.on ? "ok" : "idle";
  const label = reg.other
    ? t("옛 경로로 등록됨", "Registered to an old path")
    : keyless
      ? t("키 없는 연결", "Connected without a key")
      : reg.on
        ? view?.alive
          ? t("사용 중", "In use")
          : t("연결됨", "Connected")
        : t("꺼짐", "Off");
  const sub = reg.other
    ? t("등록이 다른 경로(옛 설치 등)를 가리킵니다. 다시 등록 버튼을 눌러야 합니다.", "The entry points somewhere else (an older install). Press Re-register.")
    : keyless
      ? t(
          "AI 에이전트 키 없이 등록된 옛 연결입니다. 에이전트 키가 없는 AI는 승인 하에만 결제할 수 있습니다. 다시 등록하십시오.",
          "An older registration without an agent key. An AI without an agent key can only pay with your approval. Register again.",
        )
      : reg.on
        ? view?.alive && !view.alive_keyed
          ? t("실행 중인 AI가 에이전트 키를 읽지 못했습니다. AI를 다시 시작하십시오.", "The running AI couldn't read its agent key. Restart the AI.")
          : t(`이 AI의 키(…${view?.key_tail ?? ""})로 서명한 요청만 해당 AI의 결제로 취급합니다.`, `Only requests signed with this AI's key (…${view?.key_tail ?? ""}) count as this AI's payments.`)
        : id === "antigravity" && status != null && !status.ag_installed
          ? isWindows
            ? t(
                "이 PC에서 Antigravity를 찾지 못했습니다. 설치한 뒤 아래 항목을 %USERPROFILE%\\.gemini\\config\\mcp_config.json 의 mcpServers 에 넣어도 됩니다.",
                "Antigravity isn't on this PC. After installing, you can also add the entry below under mcpServers in %USERPROFILE%\\.gemini\\config\\mcp_config.json.",
              )
            : t(
                "이 맥에서 Antigravity를 찾지 못했습니다. 설치한 뒤 아래 항목을 ~/.gemini/config/mcp_config.json 의 mcpServers 에 넣어도 됩니다.",
                "Antigravity isn't on this Mac. After installing, you can also add the entry below under mcpServers in ~/.gemini/config/mcp_config.json.",
              )
          : t("AI를 연결하면 해당 AI에게 전용 AI 에이전트 키를 부여합니다.", "Connecting an AI gives it an AI agent key of its own.");

  const blocked = (view?.recent ?? []).filter((e) => e.status === "blocked" && !!e.mandate).length;

  return (
    <>
      <Eyebrow className="mb-1">{t("AI 연결", "Connect AI")}</Eyebrow>
      <PageTitle title={name} sub={id === "antigravity" ? "Google · Gemini" : undefined} />
      {loading ? (
        <div className="mt-3 flex flex-col gap-3" aria-hidden>
          {late && (
            <>
              <Skel className="h-6 w-20 rounded-full" />
              <Skel className="h-3.5 w-3/5" />
            </>
          )}
        </div>
      ) : (
        <>
          <div className="mt-3 flex flex-wrap items-center gap-1.5">
            <Tag tone={tone}>{label}</Tag>
            {blocked > 0 && <Tag tone="bad">{t(`AI 예산 밖이라 막음 ${blocked}`, `Blocked outside mandate ${blocked}`)}</Tag>}
          </div>
          <p className={cn("mt-3 text-md leading-relaxed max-w-[640px]", muted)}>{sub}</p>
        </>
      )}

      {status != null && !tempNoPath && (
        <div className="mt-5 flex flex-wrap items-center gap-2">
          {cliPath ? (
            <GhostButton onClick={runner.connect} disabled={runner.busy}>
              {runner.busy ? <Loader2 size={13} className="animate-spin" /> : null}
              {reg.on || reg.other ? t("다시 등록", "Re-register") : t("연결", "Connect")}
            </GhostButton>
          ) : (
            <GhostButton onClick={() => void copyCmd()}>
              {copied ? <Check size={13} /> : <Copy size={13} />}
              {id === "antigravity" ? t("항목 복사", "Copy entry") : t("명령 복사", "Copy command")}
            </GhostButton>
          )}
        </div>
      )}
      {status != null && !tempNoPath && (!cliPath || runner.error) && (
        <>
          {!cliPath && id !== "antigravity" && (
            <p className={cn("mt-3 text-sm", muted)}>
              {isWindows
                ? t("PowerShell에 이 명령을 붙여 넣으면 이 AI의 키로 등록됩니다.", "Paste this into PowerShell to register with this AI's key.")
                : t("터미널에 이 명령을 붙여 넣으면 이 AI의 키로 등록됩니다.", "Paste this into Terminal to register with this AI's key.")}
            </p>
          )}
          <Mono text={manualCmd} />
        </>
      )}
      {runner.error && (
        <div role="alert" className="mt-2 space-y-2 max-w-[640px]">
          <p className="text-sm text-[var(--color-danger)] break-words">{runner.error.message}</p>
          {!tempNoPath && cliPath && id !== "antigravity" && (
            <button type="button" onClick={() => void copyCmd()} className={cn("text-sm underline underline-offset-2", inkSoft)}>
              {copied ? t("복사됨", "Copied") : t("직접 등록 명령 복사", "Copy the manual command")}
            </button>
          )}
          {runner.error.restore_command && (
            <>
              <p className={cn("pt-1 text-sm", inkSoft)}>
                {t("위 명령의 remove 는 되돌려 둔 기존 등록도 지웁니다. add 가 또 실패하면 아래 명령으로 되돌릴 수 있습니다.", "The remove above also deletes the entry we put back. If the add fails again, this restores it.")}
              </p>
              <Mono text={runner.error.restore_command} />
            </>
          )}
        </div>
      )}

      <Mandate id={id} view={view} onChanged={onChanged} />

      {msg && <p className={cn("mt-3 text-sm", msg.ok ? muted : "text-[var(--color-danger)]")}>{msg.text}</p>}

      <Eyebrow className="mt-10 mb-1">{t("이 AI가 쓰는 도구", "Tools this AI uses")}</Eyebrow>
      <ul>
        {TOOLS.map((x) => (
          <li key={x.name} className={cn("grid grid-cols-[minmax(0,180px)_1fr] gap-x-4 py-2.5 border-b last:border-b-0 text-md", hairline)}>
            <span className={cn("text-sm truncate", ink)}>{x.name}</span>
            <span className={muted}>{t(x.ko, x.en)}</span>
          </li>
        ))}
      </ul>
    </>
  );
}
