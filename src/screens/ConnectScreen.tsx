// AI 연결 화면 — 앱 안에서 AI를 등록하고(Antigravity·Claude Code·Codex 대행), AI마다 에이전트 키·AI 예산을 본다.
//
// 감지(설치·등록)는 3초 폴링 — 전부 로컬 파일 읽기라 싸고, 사용자가 터미널에서 등록하고 돌아오면
// 화면이 스스로 따라잡는다. 이 화면은 큰 창에만 있다(팝오버엔 들어오는 길이 없다 — `WalletScreen` 의 goPage).

import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { withUnlock } from "@/lib/sealUnlock";
import { cn } from "@/lib/cn";
import type { ConnectError, ConnectStatus } from "@/lib/types";
import { inkSoft } from "@/components/win";
import { t } from "@/lib/i18n";
import { AgentBoard } from "./connect/AgentBoard";

/** 임시 실행(디스크 이미지 등) + 설치본이 다른 버전일 때의 경고
 * .
 *
 *  🔴 클라이언트 카드 **안**에 두면 안 된다. 처음엔 "등록 안 된 Claude Code" 와
 *  "다른 AI 앱" 두 갈래에만 넣었는데, 정작 흔한 경우들이 다 빠졌다:
 *    - 이미 등록돼 있으면(cli_registered) 그 카드는 "등록돼 있어요" 한 줄로 끝난다.
 *  버전이 갈린다는 건 특정 클라이언트가 아니라 **이 맥의 상태**다 → 화면 위에 한 번. */
function StaleInstallNote({ installed, running }: { installed: string; running: string }) {
  return (
    <div
      className={cn(
        "px-4 py-3 rounded-[var(--radius-card)]",
        "bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-700)]",
      )}
    >
      <p className="text-sm leading-relaxed text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)]">
        {t(
          <>
            지금 이 앱은 <b>{running}</b> 버전인데, 이 맥에 설치된 Budu는 <b>{installed}</b> 버전입니다.
            어느 쪽으로 연결하든 AI는 <b>설치본</b>의 MCP를 실행합니다 — 이 앱을{" "}
            <b>응용 프로그램</b> 폴더에 덮어써서 두 버전을 맞춘 뒤 쓰는 게 좋습니다.
          </>,
          <>
            This app is <b>{running}</b>, but the Budu installed on this Mac is <b>{installed}</b>.
            However you connect, the AI runs the MCP from the <b>installed</b> copy — copy this app
            over the one in <b>Applications</b> so the two match, then connect.
          </>,
        )}
      </p>
    </div>
  );
}

/** 등록 대행 한 갈래 — 버튼 연타 막기 · 실패 모양 정리. */
function useRunner(cmd: string, refresh: () => void) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ConnectError | null>(null);
  const connect = async () => {
    if (busy) return; // 연타로 remove→add 가 엇갈려 돌지 않게.
    setBusy(true);
    setError(null);
    try {
      await withUnlock(() => invoke(cmd));
      refresh(); // 등록 직후 상태 태그가 바로 바뀌게.
    } catch (e) {
      // 백엔드는 ConnectError 객체를 준다. invoke 자체가 던지면 문자열일 수 있어 모양을 보고 갈라 받는다.
      const err = e as Partial<ConnectError> | undefined;
      setError(
        typeof err?.message === "string"
          ? { message: err.message, restore_command: err.restore_command ?? null }
          : { message: String(e), restore_command: null },
      );
    } finally {
      setBusy(false);
    }
  };
  return { busy, error, connect: () => void connect() };
}

const isWindows =
  typeof navigator !== "undefined" &&
  (/windows/i.test(navigator.userAgent) || /^win/i.test(navigator.platform));

/** PowerShell 작은따옴표 인용 — ASCII `'` 와 유니코드 굽은 작은따옴표(`‘` `’` `‚` `‛`)를 모두 이중 이스케이프. */
const psSingleQuote = (s: string) => `'${s.replace(/['\u2018\u2019\u201A\u201B]/g, "$&$&")}'`;

export function ConnectScreen() {
  const [status, setStatus] = useState<ConnectStatus | null>(null);
  const statusSeq = useRef(0);

  const refresh = useCallback(() => {
    const seq = ++statusSeq.current;
    invoke<ConnectStatus>("get_connect_status")
      .then((next) => {
        if (statusSeq.current === seq) setStatus(next);
      })
      .catch(() => {});
  }, []);

  useEffect(() => {
    refresh();
    const h = setInterval(refresh, 3000);
    return () => {
      statusSeq.current += 1;
      clearInterval(h);
    };
  }, [refresh]);

  // Antigravity 는 설정 파일을 직접 고치고(connect_antigravity), Claude Code·Codex 는 CLI 대행.
  const ag = useRunner("connect_antigravity", refresh);
  const cli = useRunner("connect_claude_code", refresh);
  const codex = useRunner("connect_codex", refresh);

  // 수동 등록 명령에 쓰는 경로. 백엔드가 실제 사이드카 경로를 주지 못하면(임시 실행 또는 파일 누락)
  // 깨진 가짜 경로가 등록·복사되지 않도록 연결·복사 UI 를 숨기고 안내만 띄운다.
  const mcpPath = status?.mcp_path ?? (isWindows ? "" : "/Applications/Budu.app/Contents/MacOS/budu-mcp");
  const shellQuoted = isWindows ? psSingleQuote(mcpPath) : `'${mcpPath.replace(/'/g, `'\\''`)}'`;
  const tempNoPath = !!status?.temp_location && !status.mcp_path;
  const missingMcp = status != null && !status.mcp_path;
  // 임시 실행이라 설치본 경로를 등록하는데, 그 설치본이 이 앱과 다른 버전인 경우.
  const staleInstall = status?.installed_version_mismatch ?? null;
  return (
    <AgentBoard
      status={status}
      runners={{ antigravity: ag, "claude-code": cli, codex }}
      mcpPath={mcpPath}
      shellQuoted={shellQuoted}
      tempNoPath={missingMcp}
      notice={
        <>
          {staleInstall && status && (
            <div className="mb-6 max-w-[640px]">
              <StaleInstallNote installed={staleInstall} running={status.app_version} />
            </div>
          )}
          {tempNoPath && (
            <p className={cn("mb-6 text-md", inkSoft)}>
              {t("디스크 이미지에서 실행 중입니다. Budu 를 응용 프로그램 폴더로 옮긴 뒤 연결하십시오.", "Running from a disk image. Move Budu to Applications first, then connect.")}
            </p>
          )}
          {!tempNoPath && missingMcp && (
            <p className={cn("mb-6 text-md", inkSoft)}>
              {isWindows
                ? t("이 설치본에 budu-mcp.exe가 없습니다. Budu를 다시 설치한 뒤 연결하십시오.", "This installation is missing budu-mcp.exe. Reinstall Budu, then connect.")
                : t("이 설치본에 budu-mcp가 없습니다. Budu를 다시 설치한 뒤 연결하십시오.", "This installation is missing budu-mcp. Reinstall Budu, then connect.")}
            </p>
          )}
        </>
      }
    />
  );
}
