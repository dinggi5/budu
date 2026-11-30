// AI 연결 화면 — 앱 안에서 AI 를 등록하고(Claude Code·Codex 대행), AI 마다 에이전트 키·AI 예산을 본다.
//
// 감지(설치·등록)는 3초 폴링 — 전부 로컬 파일 읽기라 싸고, 사용자가 터미널에서 등록하고 돌아오면
// 화면이 스스로 따라잡는다. 이 화면은 큰 창에만 있다(팝오버엔 들어오는 길이 없다 — `WalletScreen` 의 goPage).

import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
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
 *    - Claude 데스크톱은 확장 런처가 **설치본**의 budu-mcp 를 찾아 exec 하므로
 *      똑같이 영향을 받는데 그 카드에는 아예 안 그렸다.
 *  버전이 갈린다는 건 특정 클라이언트가 아니라 **이 맥의 상태**다 → 화면 위에 한 번. */
function StaleInstallNote({ installed, running }: { installed: string; running: string }) {
  return (
    <div
      className={cn(
        "px-4 py-3 rounded-[var(--radius-card)]",
        "bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-700)]",
      )}
    >
      <p className="text-sm leading-relaxed text-[var(--color-ink-700)] dark:text-[#B5AFA2]">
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

export function ConnectScreen() {
  const [status, setStatus] = useState<ConnectStatus | null>(null);
  // Claude Code: 등록 대행 결과.
  const [cliBusy, setCliBusy] = useState(false);
  const [cliError, setCliError] = useState<ConnectError | null>(null);
  const [codexBusy, setCodexBusy] = useState(false);
  const [codexError, setCodexError] = useState<ConnectError | null>(null);

  const refresh = useCallback(() => {
    invoke<ConnectStatus>("get_connect_status").then(setStatus).catch(() => {});
  }, []);

  useEffect(() => {
    refresh();
    const h = setInterval(refresh, 3000);
    return () => clearInterval(h);
  }, [refresh]);

  const connectCode = async () => {
    if (cliBusy) return; // 연타로 remove→add 가 엇갈려 돌지 않게.
    setCliBusy(true);
    setCliError(null);
    try {
      await invoke("connect_claude_code");
      refresh(); // 등록 직후 상태 태그가 바로 "등록됨"으로 바뀌게.
    } catch (e) {
      // 백엔드는 ConnectError 객체를 준다. 직렬화가 어긋나거나 invoke 자체가 던지면
      // 문자열일 수 있으니(그때 String(e) 는 "[object Object]" 가 아니라 진짜 메시지),
      // 모양을 보고 갈라 받는다 — 사용자에게 [object Object] 를 보여주지 않으려고.
      const err = e as Partial<ConnectError> | undefined;
      setCliError(
        typeof err?.message === "string"
          ? { message: err.message, restore_command: err.restore_command ?? null }
          : { message: String(e), restore_command: null },
      );
    } finally {
      setCliBusy(false);
    }
  };

  // Codex — Claude Code 와 같은 대행(`codex mcp add budu -- <경로>`, 백엔드 connect_codex).
  const connectCodex = async () => {
    if (codexBusy) return;
    setCodexBusy(true);
    setCodexError(null);
    try {
      await invoke("connect_codex");
      refresh();
    } catch (e) {
      const err = e as Partial<ConnectError> | undefined;
      setCodexError(
        typeof err?.message === "string"
          ? { message: err.message, restore_command: err.restore_command ?? null }
          : { message: String(e), restore_command: null },
      );
    } finally {
      setCodexBusy(false);
    }
  };

  // 수동 등록 명령에 쓰는 경로. mcp_path 는 이 빌드의 실제 사이드카 경로 — dev 에서도 맞는 걸 보여준다.
  // 셸 인용: 앱이 공백 든 경로에 있으면 인용 없는 복사 명령이 경로를
  // 여러 인자로 쪼개 command 가 반토막 난 채 등록된다. 작은따옴표로 감싸고 안의 '는 탈출.
  const mcpPath = status?.mcp_path ?? "/Applications/Budu.app/Contents/MacOS/budu-mcp";
  const shellQuoted = `'${mcpPath.replace(/'/g, `'\\''`)}'`;
  // 임시 위치(디스크 이미지·Translocation) 실행 + 설치본 없음 — 등록할 유효 경로 자체가
  // 없다. 이 상태에선 모든 클라이언트 카드가 경로 대신 "옮기기" 안내를 보여준다.
  const tempNoPath = !!status?.temp_location && !status.mcp_path;
  // 임시 실행이라 설치본 경로를 등록하는데, 그 설치본이 이 앱과 다른 버전인 경우
  //. 등록 자체는 막지 않는다 — 설치본 경로가 어차피 오래 갈
  // 유일한 경로다. 다만 지금 AI 에 붙을 바이너리가 이 화면과 다른 버전이라는 건 말한다.
  const staleInstall = status?.installed_version_mismatch ?? null;
  return (
    <AgentBoard
      status={status}
      cli={{ busy: cliBusy, error: cliError, connect: () => void connectCode() }}
      codex={{ busy: codexBusy, error: codexError, connect: () => void connectCodex() }}
      mcpPath={mcpPath}
      shellQuoted={shellQuoted}
      tempNoPath={tempNoPath}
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
        </>
      }
    />
  );
}
