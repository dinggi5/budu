// 큰 창의 AI 연결 = 위임장 화면. 왼쪽 목록(AI 마다 연결 점) / 오른쪽 상세.
//
// AI 마다 등록할 때 다른 에이전트 키를 준다(`BUDU_AGENT=<이름>` 을 MCP 등록에 싣는다) — 그래서 어느 AI 가 결제를
// 요청했는지 서명으로 안다. 상세는 연결 상태 · 등록 · 이 AI 의 몫(위임장: 예산·하루 한도·판매자·기간) · 최근 결제 ·
// 키 회수 · MCP 도구 목록이다. 위임장은 상한만이다 — 밖이면 창 없이 거절하고 알림과 기록을 남긴다.
// 다른 MCP 서버는 설치하지도 지우지도 않는다.

import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Check, Copy, Loader2, PanelLeft } from "lucide-react";
import { cn } from "@/lib/cn";
import { useCopy } from "@/lib/useCopy";
import { t } from "@/lib/i18n";
import type { AgentView, ConnectError, ConnectStatus, HistoryEntry } from "@/lib/types";
import { PwInput, inputBase } from "@/components/ui";
import { Eyebrow, GhostButton, IconButton, PageTitle, Selectable, Tag, hairline, ink, inkSoft, muted, faint, usePref, useWidth } from "@/components/win";
import { Fact, Library, PaymentList } from "../ledger/parts";

type Pick = "claude-code" | "codex" | "desktop" | "other";

type Runner = { busy: boolean; error: ConnectError | null; connect: () => void };

function Mono({ text }: { text: string }) {
  return <p className={cn("mt-1.5 font-mono text-sm break-all select-text", muted)}>{text}</p>;
}

/** 목록 한 줄 — 점(연결) · 이름 · 한 줄 상태. */
function Row({ on, onPick, name, meta, dot }: { on: boolean; onPick: () => void; name: string; meta: string; dot: "live" | "set" | "bad" | "off" }) {
  return (
    <li>
      <Selectable on={on} onClick={onPick} className="px-3 py-2">
        <span className="flex items-center gap-2 min-w-0">
          <span
            aria-hidden
            className={cn(
              "w-1.5 h-1.5 shrink-0 rounded-full",
              dot === "live" && "bg-[var(--color-ok)]",
              dot === "set" && "bg-[var(--color-ink-500)]",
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

const TOOLS: { name: string; ko: string; en: string }[] = [
  { name: "get_wallet_status", ko: "지갑 주소·네트워크·한도 읽기", en: "Read address, network and limits" },
  { name: "get_balances", ko: "USDC·SOL 잔액 읽기", en: "Read USDC and SOL balances" },
  { name: "get_history", ko: "결제 기록 읽기", en: "Read payment history" },
  { name: "x402_fetch", ko: "URL 을 부르고 402 면 결제 요청", en: "Call a URL and ask to pay on 402" },
];

const day = (ts: number) => new Date(ts * 1000).toLocaleDateString();
const none = (v: string) => v === "0" || v === "";

export function AgentBoard({
  status,
  cli,
  codex,
  mcpPath,
  shellQuoted,
  tempNoPath,
  notice,
}: {
  status: ConnectStatus | null;
  cli: Runner;
  codex: Runner;
  mcpPath: string;
  shellQuoted: string;
  tempNoPath: boolean;
  notice: React.ReactNode;
}) {
  const [page, pageW] = useWidth<HTMLDivElement>();
  const wide = pageW >= 690;
  const [lib, setLib] = usePref<"open" | "closed">("agents.lib", "open");
  const showLib = wide && lib === "open";
  const [pick, setPick] = useState<Pick>("claude-code");
  const [agents, setAgents] = useState<AgentView[] | null>(null);

  const refresh = useCallback(() => {
    invoke<AgentView[]>("get_agents").then(setAgents).catch(() => {});
  }, []);
  useEffect(() => {
    refresh();
    const h = setInterval(refresh, 3000);
    return () => clearInterval(h);
  }, [refresh]);
  // 등록 상태(status)가 바뀌면 키 목록도 바로 — 안 그러면 막 등록한 AI 가 다음 3초 폴링까지 «키 없는 연결» 로 보였다.
  const regSig = [status?.cli_registered, status?.cli_keyed, status?.codex_registered, status?.codex_keyed].join();
  useEffect(() => {
    refresh();
  }, [regSig, refresh]);

  const view = (id: "claude-code" | "codex") => agents?.find((a) => a.id === id) ?? null;
  const reg = (id: "claude-code" | "codex") =>
    id === "claude-code"
      ? { on: !!status?.cli_registered, other: !!status?.cli_registered_other, keyed: !!status?.cli_keyed }
      : { on: !!status?.codex_registered, other: !!status?.codex_registered_other, keyed: !!status?.codex_keyed };

  const dotOf = (id: "claude-code" | "codex"): "live" | "set" | "bad" | "off" => {
    const r = reg(id);
    const v = view(id);
    if (r.other || (r.on && (!r.keyed || !v?.registered))) return "bad";
    if (v?.alive) return v.alive_keyed ? "live" : "bad";
    return r.on ? "set" : "off";
  };
  const metaOf = (id: "claude-code" | "codex") => {
    const d = dotOf(id);
    const m = view(id)?.mandate;
    if (d === "bad") return t("다시 등록 필요", "Re-register");
    if (d === "off") return t("꺼짐", "Off");
    const state = d === "live" ? t("쓰는 중", "In use") : t("연결됨", "Connected");
    return m && !m.expired ? t(`${state} · AI 예산`, `${state} · mandate`) : state;
  };

  const library = (
    <Library onCollapse={() => setLib("closed")}>
      <Eyebrow className="px-3 mb-1">{t("AI", "AIs")}</Eyebrow>
      <ul className="flex flex-col gap-0.5">
        <Row on={pick === "claude-code"} onPick={() => setPick("claude-code")} name="Claude Code" meta={metaOf("claude-code")} dot={dotOf("claude-code")} />
        <Row on={pick === "codex"} onPick={() => setPick("codex")} name="Codex" meta={metaOf("codex")} dot={dotOf("codex")} />
        <Row on={pick === "desktop"} onPick={() => setPick("desktop")} name={t("Claude 데스크톱", "Claude desktop")} meta={t("준비 중", "Coming soon")} dot="off" />
        <Row on={pick === "other"} onPick={() => setPick("other")} name={t("기타 AI", "Other AIs")} meta={t("직접 추가 · 키 없음", "Manual · no key")} dot="off" />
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
        <option value="claude-code">Claude Code</option>
        <option value="codex">Codex</option>
        <option value="desktop">{t("Claude 데스크톱", "Claude desktop")}</option>
        <option value="other">{t("기타 AI", "Other AIs")}</option>
      </select>
    </div>
  );

  let head: React.ReactNode;
  let rows: HistoryEntry[] | null = null;
  let footer: React.ReactNode = null;
  if (pick === "claude-code" || pick === "codex") {
    const v = view(pick);
    rows = agents == null ? null : (v?.recent ?? []);
    head = (
      <>
        {switcher}
        {notice}
        <AgentDetail
          key={pick}
          id={pick}
          view={v}
          reg={reg(pick)}
          status={status}
          runner={pick === "claude-code" ? cli : codex}
          shellQuoted={shellQuoted}
          tempNoPath={tempNoPath}
          onChanged={refresh}
        />
        <Eyebrow className="mt-10">{t("이 AI 의 최근 결제", "Recent payments by this AI")}</Eyebrow>
      </>
    );
    // 키 회수는 되돌리기 어려운 일이라 맨 밑에 둔다(최근 결제 아래).
    if (v?.registered) footer = <Revoke id={pick} name={pick === "claude-code" ? "Claude Code" : "Codex"} onChanged={refresh} />;
  } else {
    head = (
      <>
        {switcher}
        {notice}
        {pick === "desktop" ? (
          <>
            <PageTitle title={t("Claude 데스크톱", "Claude desktop")} sub={t("데스크톱 확장 기능은 추가 예정입니다.", "The desktop extension is coming.")} />
          </>
        ) : (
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
        )}
      </>
    );
  }

  return (
    <div ref={page} className="flex h-screen min-w-0 flex-1 bg-[var(--color-ivory-100)] dark:bg-[var(--color-night-900)]">
      {showLib && library}
      {rows === null && pick !== "claude-code" && pick !== "codex" ? (
        <section className="flex-1 min-w-0 h-full overflow-y-auto px-6 min-[1100px]:px-10 pt-14 pb-10">
          <div className="mx-auto max-w-[760px]">{head}</div>
        </section>
      ) : (
        <PaymentList key={pick} head={head} entries={rows} footer={footer} />
      )}
    </div>
  );
}

function PathCopy({ path }: { path: string }) {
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

function AgentDetail({
  id,
  view,
  reg,
  status,
  runner,
  shellQuoted,
  tempNoPath,
  onChanged,
}: {
  id: "claude-code" | "codex";
  view: AgentView | null;
  reg: { on: boolean; other: boolean; keyed: boolean };
  status: ConnectStatus | null;
  runner: Runner;
  shellQuoted: string;
  tempNoPath: boolean;
  onChanged: () => void;
}) {
  const name = id === "claude-code" ? "Claude Code" : "Codex";
  const cliPath = id === "claude-code" ? status?.cli_path : status?.codex_path;
  const [copied, copy] = useCopy();
  // 손으로 등록하는 명령 — 에이전트 이름을 싣는다. 복사하기 전에 키를 만들어 둔다(없으면 사이드카가 키 없이 요청한다).
  const addCmd =
    id === "claude-code"
      ? `claude mcp add --scope user budu -e BUDU_AGENT=claude-code -- ${shellQuoted}`
      : `codex mcp add budu --env BUDU_AGENT=codex -- ${shellQuoted}`;
  const manualCmd = id === "claude-code" ? `claude mcp remove --scope user budu; ${addCmd}` : `codex mcp remove budu; ${addCmd}`;
  const copyCmd = async () => {
    try {
      await invoke("prepare_agent_key", { id });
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
          ? t("쓰는 중", "In use")
          : t("연결됨", "Connected")
        : t("꺼짐", "Off");
  const sub = reg.other
    ? t("등록이 다른 경로(옛 설치 등)를 가리킵니다. 다시 등록 버튼을 눌러야 합니다.", "The entry points somewhere else (an older install). Press Re-register.")
    : keyless
      ? t(
          "AI 에이전트 키 없이 등록된 옛 연결입니다. 이 AI 의 결제는 늘 승인 창으로 가고 AI 예산이 쓰이지 않습니다 — 다시 등록하십시오.",
          "An older registration without an agent key. Its payments always go to the approval window and no mandate applies — register again.",
        )
      : reg.on
        ? view?.alive && !view.alive_keyed
          ? t("떠 있는 연결이 키를 못 읽었습니다. AI 를 다시 시작하십시오.", "The running connection couldn't read its key. Restart the AI.")
          : t(`이 AI 의 키 …${view?.key_tail ?? ""} 로 서명한 요청만 이 AI 의 것으로 봅니다.`, `Only requests signed with this AI's key …${view?.key_tail ?? ""} count as this AI's.`)
        : t("AI를 연결하면 해당 AI에게 전용 AI 에이전트 키를 부여합니다.", "Connecting an AI gives it an AI agent key of its own.");

  const blocked = (view?.recent ?? []).filter((e) => e.status === "blocked" && !!e.mandate).length;

  return (
    <>
      <Eyebrow className="mb-1">{t("AI", "AI")}</Eyebrow>
      <PageTitle title={name} />
      <div className="mt-3 flex flex-wrap items-center gap-1.5">
        <Tag tone={tone}>{label}</Tag>
        {blocked > 0 && <Tag tone="bad">{t(`AI 예산 밖이라 막음 ${blocked}`, `Blocked outside mandate ${blocked}`)}</Tag>}
      </div>
      <p className={cn("mt-3 text-md leading-relaxed max-w-[640px]", muted)}>{sub}</p>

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
              {t("명령 복사", "Copy command")}
            </GhostButton>
          )}
        </div>
      )}
      {status != null && !tempNoPath && (!cliPath || runner.error) && (
        <>
          {!cliPath && <p className={cn("mt-3 text-sm", muted)}>{t("터미널에 이 명령을 붙여 넣으면 이 AI 의 키로 등록됩니다.", "Paste this into Terminal to register with this AI's key.")}</p>}
          <Mono text={manualCmd} />
        </>
      )}
      {runner.error && (
        <div role="alert" className="mt-2 space-y-2 max-w-[640px]">
          <p className="text-sm text-[var(--color-danger)] break-words">{runner.error.message}</p>
          {cliPath && (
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

      <Eyebrow className="mt-10 mb-1">{t("이 AI 가 쓰는 도구", "Tools this AI uses")}</Eyebrow>
      <ul>
        {TOOLS.map((x) => (
          <li key={x.name} className={cn("grid grid-cols-[minmax(0,180px)_1fr] gap-x-4 py-2.5 border-b last:border-b-0 text-md", hairline)}>
            <span className={cn("font-mono text-sm truncate", ink)}>{x.name}</span>
            <span className={muted}>{t(x.ko, x.en)}</span>
          </li>
        ))}
      </ul>
    </>
  );
}

/** 이 AI 의 몫 — 위임장. 지갑 키로 서명하니 암호가 든다. */
function Mandate({ id, view, onChanged }: { id: "claude-code" | "codex"; view: AgentView | null; onChanged: () => void }) {
  const m = view?.mandate ?? null;
  const [editing, setEditing] = useState(false);
  const [ending, setEnding] = useState(false);
  const [budget, setBudget] = useState("");
  const [daily, setDaily] = useState("");
  const [sellers, setSellers] = useState("");
  const [days, setDays] = useState("30");
  const [pw, setPw] = useState("");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  const open = () => {
    setBudget(m && !none(m.budget) ? m.budget : "");
    setDaily(m && !none(m.daily) ? m.daily : "");
    setSellers(m ? m.sellers.join("\n") : "");
    // 기간은 지금 판의 남은 날로 — 고치기만 해도 «끝 없음» 이 30일로 바뀌면 안 된다.
    setDays(!m || m.expired ? "30" : m.expires_at === 0 ? "0" : String(Math.max(1, Math.ceil((m.expires_at - Date.now() / 1000) / 86400))));
    setPw("");
    setErr(null);
    setEnding(false);
    setEditing(true);
  };
  const close = () => {
    setEditing(false);
    setEnding(false);
    setPw("");
    setErr(null);
  };

  const sign = async () => {
    if (busy) return;
    if (!pw) {
      setErr(t("지갑 암호를 넣으십시오.", "Enter your wallet password."));
      return;
    }
    const d = Number(days.trim() || "0");
    if (!Number.isInteger(d) || d < 0) {
      setErr(t("기간은 0 이상의 정수(일)입니다. 0 = 끝 없음.", "Days must be a whole number, 0 = no end."));
      return;
    }
    setBusy(true);
    setErr(null);
    try {
      if (ending) {
        await invoke("end_mandate", { agent: id, password: pw });
      } else {
        const list = sellers
          .split(/[\s,]+/)
          .map((s) => s.trim())
          .filter(Boolean);
        await invoke("set_mandate", { agent: id, password: pw, budget, daily, sellers: list, expiresDays: d });
      }
      close();
      onChanged();
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
      setPw("");
    }
  };

  return (
    <>
      <Eyebrow className="mt-10 mb-1">{t("AI 예산", "Mandate")}</Eyebrow>
      {view?.mandate_error && <p className="mb-3 text-sm text-[var(--color-danger)] break-words">{t(`AI 예산 파일을 못 읽어 이 AI 의 결제를 막고 있습니다 — ${view.mandate_error}`, `The mandate file can't be read, so this AI's payments are blocked — ${view.mandate_error}`)}</p>}
      {!view?.registered ? (
        <p className={cn("text-md leading-relaxed", muted)}>{t("먼저 AI를 연결하십시오. AI 예산은 AI 에이전트 키 안에 묶여 부여됩니다.", "Connect the AI first. The mandate is given bound to the AI's agent key.")}</p>
      ) : editing ? (
        <div className="max-w-[480px] space-y-4">
          {!ending && (
            <>
              <Field label={t("예산 (USDC, 비우면 없음)", "Budget (USDC, blank = none)")}>
                <input value={budget} onChange={(e) => setBudget(e.target.value)} inputMode="decimal" placeholder="1.00" className={cn(inputBase, "text-md num")} />
              </Field>
              <Field label={t("하루 한도 (USDC, 비우면 없음)", "Daily limit (USDC, blank = none)")}>
                <input value={daily} onChange={(e) => setDaily(e.target.value)} inputMode="decimal" placeholder="0.20" className={cn(inputBase, "text-md num")} />
              </Field>
              <Field label={t("허용 판매자 (받는 주소, 줄마다 하나 · 16곳까지 · 비우면 아무 판매자)", "Allowed sellers (pay-to address, one per line · up to 16 · blank = any)")}>
                <textarea value={sellers} onChange={(e) => setSellers(e.target.value)} rows={3} className={cn(inputBase, "h-auto py-2 text-sm font-mono")} />
              </Field>
              <Field label={t("기간 (일, 0 = 끝 없음)", "Period (days, 0 = no end)")}>
                <input value={days} onChange={(e) => setDays(e.target.value)} inputMode="numeric" className={cn(inputBase, "text-md num")} />
              </Field>
            </>
          )}
          {ending && (
            <p className={cn("text-md leading-relaxed", inkSoft)}>
              {t("AI 예산을 끝내면 이 AI 는 AI 예산 없이 지갑 한도만 받습니다. 끝낸 기록도 서명해 남깁니다.", "Ending it leaves this AI with only the wallet limits. The end is signed and kept too.")}
            </p>
          )}
          <Field label={t("지갑 암호 — AI 예산에 지갑 키로 서명합니다", "Wallet password — signs the mandate with the wallet key")}>
            <PwInput value={pw} onChange={setPw} placeholder={t("암호", "Password")} onEnter={() => void sign()} autoFocus />
          </Field>
          {err && <p className="text-sm text-[var(--color-danger)] break-words">{err}</p>}
          <div className="flex items-center gap-2">
            <GhostButton onClick={() => void sign()} disabled={busy}>
              {busy ? <Loader2 size={13} className="animate-spin" /> : null}
              {ending ? t("끝내기 서명", "Sign the end") : t("AI 예산 서명", "Sign mandate")}
            </GhostButton>
            <button type="button" onClick={close} className={cn("h-9 px-3 text-md", muted)}>
              {t("취소", "Cancel")}
            </button>
          </div>
        </div>
      ) : m ? (
        <>
          <div className="grid grid-cols-2 min-[900px]:grid-cols-4 gap-6">
            <Fact title={t("예산", "Budget")} value={none(m.budget) ? t("없음", "None") : `${m.used} / ${m.budget}`} />
            <Fact title={t("오늘", "Today")} value={none(m.daily) ? t("없음", "None") : `${m.used_today} / ${m.daily}`} />
            <Fact title={t("판매자", "Sellers")} value={m.sellers.length === 0 ? t("아무나", "Any") : t(`${m.sellers.length}곳`, `${m.sellers.length}`)} />
            <Fact title={t("기간", "Until")} value={m.expires_at === 0 ? t("끝 없음", "No end") : day(m.expires_at)} />
          </div>
          {m.stale && (
            <p className="mt-3 text-sm text-[var(--color-danger)]">
              {t("다시 등록해 키가 바뀌었습니다. 이 AI 예산은 예전 키에 묶여 있어 이 AI 의 결제를 모두 막고 있습니다 — «고치기» 로 다시 서명하십시오.", "The key changed when you re-registered. This mandate is bound to the old key, so every payment from this AI is blocked — use Edit to re-sign it.")}
            </p>
          )}
          {!m.usage_ok && (
            <p className="mt-3 text-sm text-[var(--color-danger)]">
              {m.usage_archive
                ? t(
                    `보관 파일(${m.usage_archive})에 깨진 줄이 있습니다. 그 줄을 고치거나 지우면 다시 셉니다 — 그때까지 이 AI 의 결제를 막습니다.`,
                    `The history archive (${m.usage_archive}) has a damaged line. Fix or delete that line to count again — until then this AI's payments are blocked.`,
                  )
                : t("내역을 못 읽어 사용액을 셀 수 없어 이 AI 의 결제를 막고 있습니다. AI 예산을 끝내고 새로 주면 다시 셉니다.", "The history can't be read, so spending can't be counted and this AI's payments are blocked. End the mandate and give a new one to start over.")}
            </p>
          )}
          {m.expired && <p className="mt-3 text-sm text-[var(--color-danger)]">{t("기간이 끝났습니다 — 이 AI 의 결제는 지금 모두 막힙니다.", "It has expired — every payment from this AI is blocked now.")}</p>}
          {m.sellers.length > 0 && (
            <ul className="mt-4">
              {m.sellers.map((s) => (
                <li key={s} className={cn("font-mono text-sm break-all py-1", muted)}>
                  {s}
                </li>
              ))}
            </ul>
          )}
          <p className={cn("mt-4 text-sm", faint)}>
            {t(`${m.id} · ${day(m.issued_at)} 서명 · 고쳐도 쓴 돈은 이어서 셉니다 · AI 예산 밖은 창 없이 막고 알립니다`, `${m.id} · signed ${day(m.issued_at)} · edits keep the amount spent · outside it, payments are blocked with a notice`)}
          </p>
          <div className="mt-4 flex items-center gap-2">
            <GhostButton onClick={open}>{t("고치기", "Edit")}</GhostButton>
            <GhostButton
              onClick={() => {
                open();
                setEnding(true);
              }}
            >
              {t("끝내기", "End")}
            </GhostButton>
          </div>
        </>
      ) : (
        <>
          <p className={cn("text-md leading-relaxed max-w-[640px]", muted)}>
            {t(
              "AI 예산이 없습니다. 필요에 따라 예산을 설정하십시오.",
              "No mandate. Set a budget if you need one.",
            )}
          </p>
          <div className="mt-4">
            <GhostButton onClick={open}>{t("AI 예산 주기", "Give a mandate")}</GhostButton>
          </div>
        </>
      )}
    </>
  );
}

function Field({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <label className="block">
      <span className={cn("block mb-1.5 text-sm", muted)}>{label}</span>
      {children}
    </label>
  );
}

/** 키 회수 — 키 파일과 등록부에서 지운다. 떠 있는 연결도 다음 요청부터 키 없는 연결이 된다. */
function Revoke({ id, name, onChanged }: { id: "claude-code" | "codex"; name: string; onChanged: () => void }) {
  const [ask, setAsk] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const go = async () => {
    try {
      await invoke("revoke_agent_key", { id });
      setAsk(false);
      onChanged();
    } catch (e) {
      setErr(String(e));
    }
  };
  return (
    <div className="mt-10">
      <Eyebrow className="mb-1">{t("AI 에이전트 키", "AI agent key")}</Eyebrow>
      {ask ? (
        <>
          <p className={cn("text-md leading-relaxed max-w-[640px]", inkSoft)}>
            {t(
              `${name} 의 AI 에이전트 키를 지우시겠습니까? 이 AI 의 결제는 다음 요청부터 키 없는 연결로 승인 창에 가고, AI 예산과 그 키로 연 프로젝트 예산이 더는 쓰이지 않습니다. 다시 등록하면 새 키를 만듭니다.`,
              `Delete ${name}'s AI agent key? From the next request its payments go to the approval window as keyless, and its mandate and project budgets stop applying. Registering again makes a new key.`,
            )}
          </p>
          <div className="mt-3 flex items-center gap-2">
            <button type="button" onClick={() => void go()} className="h-9 px-3.5 rounded-[10px] text-md font-medium text-[var(--color-danger)] shadow-[inset_0_0_0_1px_var(--color-ivory-300)] dark:shadow-[inset_0_0_0_1px_var(--color-night-600)]">
              {t("키 회수", "Revoke key")}
            </button>
            <button type="button" onClick={() => setAsk(false)} className={cn("h-9 px-3 text-md", muted)}>
              {t("취소", "Cancel")}
            </button>
          </div>
        </>
      ) : (
        <GhostButton onClick={() => setAsk(true)}>{t("키 회수", "Revoke key")}</GhostButton>
      )}
      {err && <p className="mt-2 text-sm text-[var(--color-danger)] break-words">{err}</p>}
    </div>
  );
}
