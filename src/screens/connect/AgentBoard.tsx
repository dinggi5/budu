// 큰 창의 AI 연결 = 위임장 화면. 왼쪽 목록(AI마다 연결 점) / 오른쪽 상세.
//
// AI마다 등록할 때 다른 에이전트 키를 준다(`BUDU_AGENT=<이름>` 을 MCP 등록에 싣는다) — 그래서 어느 AI가 결제를
// 요청했는지 서명으로 안다. 상세는 연결 상태 · 등록 · 이 AI의 몫(위임장: 예산·하루 한도·판매자·기간) · 최근 결제 ·
// 키 회수 · MCP 도구 목록이다. 위임장은 상한만이다 — 밖이면 창 없이 거절하고 알림과 기록을 남긴다.
// 다른 MCP 서버는 설치하지도 지우지도 않는다.

import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { PanelLeft } from "lucide-react";
import { cn } from "@/lib/cn";
import { t } from "@/lib/i18n";
import type { AgentId, AgentView, ConnectStatus, HistoryEntry } from "@/lib/types";
import { Eyebrow, IconButton, PageTitle, Selectable, Skel, ink, inkSoft, muted, useDelayed, usePref, useWidth } from "@/components/win";
import { Library, PaymentList } from "../ledger/parts";
import { Revoke } from "./Revoke";
import { AgentDetail, PathCopy } from "./AgentDetail";
import { NAME, type Runner } from "./bits";

type Pick = AgentId | "other";

/** 목록 순서 = 이 순서. */
const IDS: AgentId[] = ["antigravity", "claude-code", "codex"];
const isAgent = (p: Pick): p is AgentId => p !== "other";

/** 목록 한 줄 — 점(연결) · 이름 · 한 줄 상태. */
function Row({ on, onPick, name, meta, dot }: { on: boolean; onPick: () => void; name: string; meta: React.ReactNode; dot: "live" | "set" | "bad" | "off" }) {
  return (
    <li>
      <Selectable on={on} onClick={onPick} className="px-3 py-2">
        <span className="flex items-center gap-2 min-w-0">
          <span
            aria-hidden
            className={cn(
              "w-1.5 h-1.5 shrink-0 rounded-full",
              dot === "live" && "bg-[var(--color-ok)] ring-[3px] ring-[var(--color-ok)]/25",
              dot === "set" && "bg-[var(--color-ok)]",
              dot === "bad" && "bg-[var(--color-danger)]",
              dot === "off" && "bg-[var(--color-ink-300)]/50",
            )}
          />
          <span className={cn("truncate text-md", on ? cn(ink, "font-semibold") : inkSoft)}>{name}</span>
        </span>
        <span className={cn("block pl-3.5 text-sm truncate", muted)}>{meta}</span>
      </Selectable>
    </li>
  );
}

export function AgentBoard({
  status,
  runners,
  mcpPath,
  shellQuoted,
  tempNoPath,
  notice,
}: {
  status: ConnectStatus | null;
  runners: Record<AgentId, Runner>;
  mcpPath: string;
  shellQuoted: string;
  tempNoPath: boolean;
  notice: React.ReactNode;
}) {
  const [page, pageW] = useWidth<HTMLDivElement>();
  const wide = pageW >= 690;
  const [lib, setLib] = usePref<"open" | "closed">("agents.lib", "open");
  const showLib = wide && lib === "open";
  const [pick, setPick] = useState<Pick>("antigravity");
  const [agents, setAgents] = useState<AgentView[] | null>(null);
  const [agentsError, setAgentsError] = useState<string | null>(null);
  const agentsSeq = useRef(0);

  const refresh = useCallback(() => {
    const seq = ++agentsSeq.current;
    invoke<AgentView[]>("get_agents")
      .then((list) => {
        if (agentsSeq.current !== seq) return;
        setAgents(list);
        setAgentsError(null);
      })
      .catch((e) => {
        if (agentsSeq.current !== seq) return;
        // 읽기 실패를 빈 목록으로 숨겨 등록된 AI 를 «키 없는 연결» 로 오표시하지 않는다.
        setAgentsError(String(e));
      });
  }, []);
  useEffect(() => {
    refresh();
    const h = setInterval(refresh, 3000);
    return () => {
      agentsSeq.current += 1;
      clearInterval(h);
    };
  }, [refresh]);
  // 등록 상태(status)가 바뀌면 키 목록도 바로 — 안 그러면 막 등록한 AI가 다음 3초 폴링까지 «키 없는 연결» 로 보였다.
  const regSig = [status?.cli_registered, status?.cli_keyed, status?.codex_registered, status?.codex_keyed, status?.ag_registered, status?.ag_keyed].join();
  useEffect(() => {
    refresh();
  }, [regSig, refresh]);

  const view = (id: AgentId) => agents?.find((a) => a.id === id) ?? null;
  // 처음 읽는 동안엔 «꺼짐» 이라고 말하지 않는다 — 아직 모른다. 150ms 넘게 걸리면 회색 자리표시.
  const loading = status == null || agents == null;
  const late = useDelayed(loading);
  const reg = (id: AgentId) =>
    id === "claude-code"
      ? { on: !!status?.cli_registered, other: !!status?.cli_registered_other, keyed: !!status?.cli_keyed }
      : id === "codex"
        ? { on: !!status?.codex_registered, other: !!status?.codex_registered_other, keyed: !!status?.codex_keyed }
        : { on: !!status?.ag_registered, other: !!status?.ag_registered_other, keyed: !!status?.ag_keyed };

  const dotOf = (id: AgentId): "live" | "set" | "bad" | "off" => {
    const r = reg(id);
    const v = view(id);
    if (r.other || (r.on && (!r.keyed || !v?.registered))) return "bad";
    if (v?.alive) return v.alive_keyed ? "live" : "bad";
    return r.on ? "set" : "off";
  };
  const metaOf = (id: AgentId) => {
    const d = dotOf(id);
    const m = view(id)?.mandate;
    if (d === "bad") return t("다시 등록 필요", "Re-register");
    if (d === "off") return t("꺼짐", "Off");
    const state = d === "live" ? t("사용 중", "In use") : t("연결됨", "Connected");
    return m && !m.expired ? t(`${state} · AI 예산`, `${state} · mandate`) : state;
  };

  const library = (
    <Library onCollapse={() => setLib("closed")}>
      <Eyebrow className="px-3 mb-1">{t("AI 연결", "Connect AI")}</Eyebrow>
      <ul className="flex flex-col gap-0.5">
        {IDS.map((id) => (
          <Row
            key={id}
            on={pick === id}
            onPick={() => setPick(id)}
            name={NAME[id]}
            meta={loading ? late ? <Skel className="mt-1.5 h-3 w-14" /> : "\u00a0" : metaOf(id)}
            dot={loading ? "off" : dotOf(id)}
          />
        ))}
        <Row on={pick === "other"} onPick={() => setPick("other")} name={t("기타 AI", "Other AIs")} meta={t("직접 추가", "Manual")} dot="off" />
      </ul>
    </Library>
  );

  const switcher = !showLib && (
    <div className="mb-5 flex items-center gap-2">
      {wide && lib === "closed" && (
        <IconButton label={t("목록 펼치기", "Show list")} onClick={() => setLib("open")}>
          <PanelLeft size={15} />
        </IconButton>
      )}
      <select
        value={pick}
        onChange={(e) => setPick(e.target.value as Pick)}
        aria-label="AI"
        className={cn("h-8 max-w-full rounded-full px-3 text-md outline-none bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-700)]", ink)}
      >
        {IDS.map((id) => (
          <option key={id} value={id}>
            {NAME[id]}
          </option>
        ))}
        <option value="other">{t("기타 AI", "Other AIs")}</option>
      </select>
    </div>
  );

  let head: React.ReactNode;
  let rows: HistoryEntry[] | null = null;
  let footer: React.ReactNode = null;
  if (isAgent(pick)) {
    const v = view(pick);
    rows = agents == null ? null : (v?.recent ?? []);
    head = (
      <>
        {switcher}
        {notice}
        {agentsError && (
          <p role="alert" className="mb-4 text-sm text-[var(--color-danger)] break-words">
            {t("에이전트 키 상태를 읽지 못했습니다: ", "Couldn't read agent key status: ")}
            {agentsError}
          </p>
        )}
        <AgentDetail
          key={pick}
          id={pick}
          view={v}
          reg={reg(pick)}
          status={status}
          runner={runners[pick]}
          shellQuoted={shellQuoted}
          mcpPath={mcpPath}
          tempNoPath={tempNoPath}
          onChanged={refresh}
          loading={loading}
          late={late}
        />
        <Eyebrow className="mt-10">{t("이 AI의 최근 결제", "Recent payments by this AI")}</Eyebrow>
      </>
    );
    // 키 회수는 되돌리기 어려운 일이라 맨 밑에 둔다(최근 결제 아래).
    if (v?.registered) footer = <Revoke id={pick} name={NAME[pick]} onChanged={refresh} />;
  } else {
    head = (
      <>
        {switcher}
        {notice}
        {
          <>
            <PageTitle
              title={t("기타 AI", "Other AIs")}
              sub={t(
                "MCP를 지원하는 프로그램에 아래 경로를 직접 서버로 등록합니다. AI 에이전트 키가 따로 없어 자동 결제와 AI 예산 기능을 쓸 수 없습니다.",
                "Register this path yourself as a server in any app that supports MCP. There's no AI agent key of its own, so autopay and mandates can't be used.",
              )}
            />
            {status != null && !tempNoPath && <PathCopy path={mcpPath} />}
          </>
        }
      </>
    );
  }

  return (
    <div ref={page} className="flex h-screen min-w-0 flex-1 bg-[var(--color-ivory-100)] dark:bg-[var(--color-night-900)]">
      {showLib && library}
      {rows === null && !isAgent(pick) ? (
        <section className="flex-1 min-w-0 h-full overflow-y-auto px-6 min-[1100px]:px-10 pt-14 pb-10">
          <div className="mx-auto max-w-[760px]">{head}</div>
        </section>
      ) : (
        <PaymentList key={pick} head={head} entries={rows} footer={footer} />
      )}
    </div>
  );
}
