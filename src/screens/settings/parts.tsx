// 설정 화면의 조각 — 묶음 틀(Section)·줄(ToggleRow·UnitInput)·한도 묶음·언어·정보·화이트리스트(옛 «신뢰 주소») 목록.

import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { motion } from "framer-motion";
import { Briefcase, ChevronDown, ExternalLink, Globe, Info, Trash2 } from "lucide-react";
import { cn } from "@/lib/cn";
import { shortenAddress } from "@/lib/format";
import { GITHUB_URL } from "@/lib/helpContent";
import { cardBase, enter, inputBase, Switch } from "@/components/ui";
import { isWindow } from "@/lib/win";
import { Addr, PageTitle, usePref } from "@/components/win";
import { chooseLang, lang, t, type Lang } from "@/lib/i18n";
import { useCopy } from "@/lib/useCopy";

/** 큰 창에서 왼쪽 목록이 고른 묶음 이름(팝오버는 null = 전부). */
export const NavCtx = createContext<string | null>(null);

/** 설정 화면의 그룹 섹션 — 아이콘+제목 헤더를 단 카드. 길게 쌓이던 설정을 도메인별로 끊어 준다.
 *  delay = 카드별 미세 스태거(코다와리 — 위에서부터 차례로 떠오르게). */
export function Section({
  icon,
  title,
  group,
  delay = 0,
  children,
}: {
  icon: ReactNode;
  title: string;
  /** 큰 창 왼쪽 목록에서 이 섹션이 속한 묶음 — 없으면 제목. 한 묶음에 섹션 둘을 둘 때(«비즈니스 모드» 안의 «회사 신원») 쓴다. */
  group?: string;
  delay?: number;
  children: ReactNode;
}) {
  const sel = useContext(NavCtx);
  // 큰 창 — 카드 없이 제목과 여백만. 왼쪽 목록에서 고른 묶음만 그린다.
  if (isWindow) {
    if (sel && sel !== (group ?? title)) return null;
    return (
      // 넓으면 fieldset 이 두 단으로 흐른다 — 묶음 하나가 두 단에 걸쳐 쪼개지지 않게.
      <motion.section {...enter} transition={{ ...enter.transition, delay: 0 }} className="w-full mb-8">
        <PageTitle title={title} />
        <div className="pt-5">{children}</div>
      </motion.section>
    );
  }
  return (
    <motion.section
      {...enter}
      transition={{ ...enter.transition, delay }}
      className={cn(cardBase, "px-6 py-5")}
    >
      <div className="flex items-center gap-1.5">
        {icon}
        <span className="text-md">{title}</span>
      </div>
      <div className="mt-3">{children}</div>
    </motion.section>
  );
}

/** 정보 섹션 — 버전 + "직접 감사할 수 있다"는 신뢰 프레이밍 + 소스 링크.
 *  키를 맡기는 앱이라 "믿어달라"가 아니라 "직접 읽어보라"가 유일하게 정직한 근거 —
 *  그래서 묻힌 링크가 아니라 설정 하단의 제 카드로 둔다. */
export function AboutSection() {
  // 버전은 tauri.conf.json(=설치된 앱 번들)이 진실 원천. 실패해도 섹션 자체는 뜬다.
  const [version, setVersion] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    getVersion()
      .then((v) => alive && setVersion(v))
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, []);

  return (
    <Section icon={<Info size={13} className="text-[var(--color-ok)]" />} title={t("정보", "About")} delay={0.2}>
      <p className="text-md">Budu</p>
      <p className="mt-0.5 num text-sm text-[var(--color-ink-300)]">{version ? `v${version}` : "—"}</p>

      {/* 저장소가 공개라 쓸 수 있는 문장이다 — 다시 비공개로 돌리면 이 문장부터 고친다. */}
      <p className="mt-3 text-md leading-relaxed text-[var(--color-ink-500)]">
        {t("Budu는 코드가 오픈 소스로 공개되어 있습니다.", "Budu's code is open source.")}
      </p>

      <div className="mt-4 flex flex-col items-start gap-1.5 text-sm">
        <button
          type="button"
          onClick={() => openUrl(GITHUB_URL).catch(() => {})}
          className="inline-flex items-center gap-1.5 text-[var(--color-ink-700)] dark:text-[var(--color-night-ink)] hover:underline"
        >
          <ExternalLink size={12} />
          {t("소스 코드 보기", "View source code")}
        </button>
        {/* 앱에 Pretendard 를 함께 담아 배포하므로 OFL 1.1 이 고지를 요구한다. */}
        <span className="text-[var(--color-ink-300)]">
          {t("글꼴 Pretendard — SIL Open Font License 1.1", "Font Pretendard — SIL Open Font License 1.1")}
        </span>
        <span className="text-[var(--color-ink-300)]">{t("MIT 라이선스", "MIT License")}</span>
      </div>
    </Section>
  );
}

/** 비즈니스 모드 — 한 번 전환하면 되돌리지 않는다. 전환 전엔 부두는 로컬 일반 지갑이고, 전환하면 회사 신원(도메인 확인)이 열린다.
 *  되돌리기가 없으니 «꺼 뒀는데 검증 링크엔 회사가 뜬다» 같은 어긋남이 없다. 나중에 회사 금고(스마트 계정)를 만드는 자리도 이 전환이다.
 *  전환 표시는 이 컴퓨터의 브라우저 저장소에 둔다. 회사 신원을 이미 저장해 둔 사람(1.3.2 까지)은 전환한 것으로 본다 —
 *  저장소가 지워져도 신원이 있으면 그대로 열린다. */
export function BusinessSection() {
  const group = t("비즈니스 모드", "Business mode");
  const [pref, setPref] = usePref<"" | "on">("businessMode", "");
  // null = 아직 모름. "fail" = 못 읽음 → 이번엔 열어 둔다(신원을 저장해 둔 사람의 칸이 말없이 사라지지 않게), 전환으로 적지는 않는다.
  const [hasIdentity, setHasIdentity] = useState<boolean | "fail" | null>(null);
  const [asking, setAsking] = useState(false);
  useEffect(() => {
    let alive = true;
    invoke<IdentityView>("get_identity")
      .then((v) => alive && setHasIdentity(!!v.domain))
      .catch(() => alive && setHasIdentity("fail"));
    return () => {
      alive = false;
    };
  }, []);
  // 신원이 있으면 전환한 것으로 **적어 둔다** — 나중에 신원을 비워도 «전환 전» 으로 돌아가지 않게.
  useEffect(() => {
    if (hasIdentity === true && pref !== "on") setPref("on");
  }, [hasIdentity, pref, setPref]);
  const on = pref === "on" || hasIdentity === true || hasIdentity === "fail";
  // 모르는 동안은 그리지 않는다 — «전환 전» 으로 그렸다가 바뀌며 깜빡이지 않게.
  if (!on && hasIdentity === null) return null;
  const pill = "h-9 px-4 rounded-full text-md font-semibold shrink-0";
  return (
    <>
      <Section icon={<Briefcase size={13} className="text-[var(--color-ok)]" />} title={group} delay={0.16}>
        <RowGroup first>
          <div className="flex items-center justify-between gap-3 px-4 py-3.5">
            <div className="min-w-0">
              <p className="text-md">{t("비즈니스 모드", "Business mode")}</p>
              <p className="mt-0.5 text-sm leading-snug text-[var(--color-ink-500)]">
                {on
                  ? t("사용 중입니다.", "On.")
                  : asking
                    ? t("전환하면 되돌릴 수 없습니다.", "Once you switch, you can't switch back.")
                    : t("회사 도메인으로 이 지갑을 확인받습니다.", "Have your company domain vouch for this wallet.")}
              </p>
            </div>
            {!on &&
              (asking ? (
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() => setAsking(false)}
                    className={cn(pill, "shadow-[inset_0_0_0_1px_var(--color-ivory-300)] dark:shadow-[inset_0_0_0_1px_var(--color-night-600)]")}
                  >
                    {t("취소", "Cancel")}
                  </button>
                  <button
                    type="button"
                    onClick={() => setPref("on")}
                    className={cn(pill, "bg-[var(--color-ok)] text-[var(--color-ok-fg)]")}
                  >
                    {t("전환하기", "Switch")}
                  </button>
                </div>
              ) : (
                <button
                  type="button"
                  onClick={() => setAsking(true)}
                  className={cn(pill, "shadow-[inset_0_0_0_1px_var(--color-ivory-300)] dark:shadow-[inset_0_0_0_1px_var(--color-night-600)]")}
                >
                  {t("전환", "Switch")}
                </button>
              ))}
          </div>
        </RowGroup>
      </Section>
      {on && <IdentitySection group={group} />}
    </>
  );
}

/** 화이트리스트 — 한 줄(«아직 없어요» / «N개»)을 누르면 아래로 목록이 펼쳐진다(결제 내역 줄 펼치기와 같은 방식).
 *  안에서 주소를 직접 넣고 뺀다(즉시 저장). 자동 학습 옵션은 다른 토글처럼 «저장하기» 로 적용된다. */
export function TrustedList({
  addrs,
  onAdd,
  onRevoke,
  autoLearn,
  onToggleAutoLearn,
  locked = false,
}: {
  addrs: string[] | null;
  onAdd: (addr: string) => Promise<string | null>;
  onRevoke: (addr: string) => Promise<void>;
  autoLearn: boolean;
  onToggleAutoLearn: () => void;
  /** 폼의 네트워크가 저장된 네트워크와 다르다 — 목록은 저장된 쪽 것이라 넣고 빼기를 막는다. */
  locked?: boolean;
}) {
  const [open, setOpen] = useState(false);
  // 빼기는 실수 방지로 행별 2단계 확인.
  const [confirming, setConfirming] = useState<string | null>(null);
  const [draft, setDraft] = useState("");
  const [err, setErr] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);

  async function add() {
    if (!draft.trim() || adding) return;
    setAdding(true);
    const e = await onAdd(draft);
    setAdding(false);
    setErr(e);
    if (!e) setDraft("");
  }

  const summary =
    addrs === null ? t("불러오는 중…", "Loading…") : addrs.length === 0 ? t("아직 없습니다", "None yet") : t(`${addrs.length}개`, `${addrs.length}`);

  return (
    <RowGroup>
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        aria-expanded={open}
        className="w-full flex items-center justify-between px-4 py-3.5 text-left"
      >
        <span className="text-md">{t("화이트리스트", "Whitelist")}</span>
        <span className="flex items-center gap-1.5 text-sm text-[var(--color-ink-300)]">
          {summary}
          <ChevronDown size={14} className={cn("transition-transform duration-[var(--duration-base)]", open && "rotate-180")} />
        </span>
      </button>
      {open && (
        <div className="px-4 pb-4 win:pt-0">
          {locked && (
            <p className="mb-3 text-sm text-[var(--color-ink-500)]">
              {t("네트워크를 저장한 뒤 바꿀 수 있습니다.", "Save the network first, then edit the list.")}
            </p>
          )}
          <fieldset disabled={locked} className={cn("border-0 p-0 m-0 min-w-0", locked && "opacity-40")}>
          {addrs && addrs.length > 0 && (
            <ul className="-mx-2 mb-3 space-y-0.5">
              {addrs.map((addr) => (
                <li key={addr} className="flex items-start justify-between gap-2 rounded-lg px-2 py-1">
                  <Addr value={addr} className="text-[var(--color-ink-500)]" />
                  {confirming === addr ? (
                    <span className="flex items-center gap-2 shrink-0 text-sm">
                      <button
                        type="button"
                        onClick={() => {
                          setConfirming(null);
                          void onRevoke(addr);
                        }}
                        className="font-semibold text-[var(--color-danger)] hover:underline"
                      >
                        {t("빼기", "Remove")}
                      </button>
                      <button type="button" onClick={() => setConfirming(null)} className="text-[var(--color-ink-300)] hover:underline">
                        {t("취소", "Cancel")}
                      </button>
                    </span>
                  ) : (
                    <button
                      type="button"
                      onClick={() => setConfirming(addr)}
                      aria-label={t(`${shortenAddress(addr)} 빼기`, `Remove ${shortenAddress(addr)}`)}
                      className="shrink-0 p-1 rounded-md text-[var(--color-ink-300)] hover:text-[var(--color-danger)] transition-colors"
                    >
                      <Trash2 size={13} />
                    </button>
                  )}
                </li>
              ))}
            </ul>
          )}
          <div className="flex gap-2">
            <input
              value={draft}
              onChange={(e) => {
                setDraft(e.target.value);
                setErr(null);
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  void add();
                }
              }}
              placeholder={t("솔라나 주소", "Solana address")}
              spellCheck={false}
              autoCapitalize="off"
              className={cn(inputBase, "flex-1 min-w-0 font-mono text-sm")}
            />
            <button
              type="button"
              onClick={() => void add()}
              disabled={!draft.trim() || adding}
              className="shrink-0 px-3 text-sm text-[var(--color-ink-700)] dark:text-[var(--color-night-ink)] disabled:text-[var(--color-ink-300)] hover:underline"
            >
              {t("추가", "Add")}
            </button>
          </div>
          {err && <p className="mt-1.5 text-sm text-[var(--color-danger)]">{err}</p>}
          </fieldset>
          <div className="mt-3 flex items-center justify-between">
            <p className="text-md pr-3">
              {t("결제 승인 시 자동으로 화이트리스트에 추가", "Add to the whitelist automatically when I approve a payment")}
            </p>
            <Switch
              checked={autoLearn}
              onToggle={onToggleAutoLearn}
              label={t("결제 승인 시 자동으로 화이트리스트에 추가", "Add to the whitelist automatically when I approve a payment")}
            />
          </div>
        </div>
      )}
    </RowGroup>
  );
}

/** 자동 잠금 — 목록에서 고른다. 목록 밖의 옛 값(1~9분)은 그 값을 한 칸 더 보여 준다. */
const LOCK_CHOICES: { mins: string; ko: string; en: string }[] = [
  { mins: "10", ko: "10분", en: "10 min" },
  { mins: "30", ko: "30분", en: "30 min" },
  { mins: "60", ko: "1시간", en: "1 hour" },
  { mins: "240", ko: "4시간", en: "4 hours" },
  { mins: "1440", ko: "1일", en: "1 day" },
  { mins: "10080", ko: "7일", en: "7 days" },
  { mins: "0", ko: "잠그지 않음", en: "Never" },
];

export function LockRow({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  const v = value.trim();
  const known = LOCK_CHOICES.some((c) => c.mins === v);
  return (
    <div className="flex items-center justify-between px-4 py-3.5">
      <p className="text-md pr-3">{t("자동 잠금", "Auto-lock")}</p>
      <div className="relative inline-flex items-center">
        <select
          value={v}
          onChange={(e) => onChange(e.target.value)}
          aria-label={t("자동 잠금", "Auto-lock")}
          className={cn(
            "appearance-none h-9 rounded-full pl-4 pr-9 text-md outline-none cursor-pointer",
            "bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-700)]",
            "text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]",
            "hover:bg-[var(--color-ivory-300)]/70 dark:hover:bg-[var(--color-night-600)]",
            "focus:ring-2 focus:ring-[var(--color-ok)]/40 transition-colors duration-[var(--duration-fast)]",
          )}
        >
          {!known && <option value={v}>{t(`${v}분`, `${v} min`)}</option>}
          {LOCK_CHOICES.map((c) => (
            <option key={c.mins} value={c.mins}>
              {t(c.ko, c.en)}
            </option>
          ))}
        </select>
        <ChevronDown size={14} aria-hidden className="pointer-events-none absolute right-3 text-[var(--color-ink-500)] dark:text-[var(--color-night-ink-soft)]" />
      </div>
    </div>
  );
}

/** 관련 행들을 하나의 카드로 묶는 구분선 리스트.
 *  행마다 테두리 상자를 두르지 않고, 컨테이너 하나 + 헤어라인 구분선으로 접는다. */
export function RowGroup({ children, first = false }: { children: ReactNode; /** 묶음 제목 바로 밑(큰 창에서 위 여백 없음). */ first?: boolean }) {
  return (
    <div
      className={cn(
        "mt-4 rounded-[var(--radius-card)] border border-[var(--color-ivory-300)] dark:border-[var(--color-night-700)]",
        "divide-y divide-[var(--color-ivory-300)] dark:divide-[var(--color-night-700)]",
        // 큰 창 — 상자도 줄 사이 선도 걷는다. 줄 안쪽 여백은 왼쪽 선에 맞춘다.
        "win:rounded-none win:border-0 win:divide-y-0 win:[&>*]:px-0 win:[&>*]:py-3",
        first && "win:mt-0",
      )}
    >
      {children}
    </div>
  );
}

/** 설정 화면 공용 on/off 토글 행 — RowGroup 안에서 쓴다(테두리는 그룹이 두른다). */
export function ToggleRow({
  title,
  desc,
  checked,
  onToggle,
}: {
  title: string;
  desc?: string;
  checked: boolean;
  onToggle: () => void;
}) {
  return (
    <div className="flex items-center justify-between px-4 py-3.5">
      <div className="min-w-0 pr-3">
        <p className="text-md">{title}</p>
        {desc && <p className="mt-0.5 text-sm leading-snug text-[var(--color-ink-300)]">{desc}</p>}
      </div>
      <Switch checked={checked} onToggle={onToggle} label={title} />
    </div>
  );
}

/** 언어 선택 행 — 고른 즉시 저장하고 창을 새 언어로 다시 읽는다.
 *
 *  "저장하고 닫기"에 묶지 않는다: 언어는 폼 값이 아니라 앱 관리 필드고(자동 시작·업데이트
 *  확인과 같은 결), 저장 버튼을 누르기 전까지 옛 언어로 남아 있으면 뭘 고른 건지 알 수 없다.
 *  저장이 실패하면 언어를 바꾸지 않고 그 자리에서 말해 준다 — 화면만 바뀌고 다음 실행에
 *  되돌아오는 게 제일 나쁘다. */
/** 둘~셋 중 하나 고르기(언어·화면 모드) — 알약 안의 알약. */
function Segmented({
  options,
  value,
  onPick,
  disabled,
}: {
  options: { value: string; label: string }[];
  value: string | null;
  onPick: (v: string) => void;
  disabled?: boolean;
}) {
  return (
    <div className="shrink-0 flex gap-1 p-1 rounded-[var(--radius-pill)] bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-900)]">
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          onClick={() => onPick(o.value)}
          aria-pressed={o.value === value}
          disabled={disabled}
          className={cn(
            "h-7 px-3 rounded-[var(--radius-pill)] text-sm",
            "transition-colors duration-[var(--duration-base)]",
            "disabled:opacity-40 disabled:cursor-not-allowed",
            o.value === value
              ? "bg-[var(--color-ivory-50)] dark:bg-[var(--color-night-700)] text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)] shadow-[var(--shadow-soft)]"
              : "text-[var(--color-ink-500)] hover:text-[var(--color-ink-700)]",
          )}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}

type Theme = "system" | "light" | "dark";

/** 화면 모드 — 저장 단추와 무관하게 바로 적용(메뉴바 토글과 같은 앱 관리 칸). 모든 창이 같이 바뀐다. */
export function ThemeRow() {
  const [theme, setTheme] = useState<Theme | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    invoke<Theme>("get_theme")
      .then(setTheme)
      .catch(() => setTheme("system"));
  }, []);

  function pick(next: Theme) {
    if (theme === null || next === theme) return;
    const before = theme;
    setTheme(next); // 낙관적 반영, 실패하면 원복
    setFailed(false);
    invoke("set_theme", { theme: next }).catch(() => {
      setTheme(before);
      setFailed(true);
    });
  }

  return (
    <div className="flex items-center justify-between px-4 py-3.5">
      <div className="min-w-0 pr-3">
        <p className="text-md">{t("화면 모드", "Appearance")}</p>
        {failed && (
          <p className="mt-0.5 text-sm leading-snug text-[var(--color-danger)]">
            {t("저장하지 못했습니다.", "Couldn't save.")}
          </p>
        )}
      </div>
      <Segmented
        options={[
          { value: "system", label: t("시스템", "System") },
          { value: "light", label: t("라이트", "Light") },
          { value: "dark", label: t("다크", "Dark") },
        ]}
        value={theme}
        onPick={(v) => pick(v as Theme)}
      />
    </div>
  );
}

export function LanguageRow({ dirty }: { dirty: boolean }) {
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);
  const current = lang();

  function pick(next: Lang) {
    if (next === current || busy || dirty) return;
    setBusy(true);
    setFailed(false);
    // 성공하면 창을 다시 읽으므로 이 컴포넌트는 그대로 사라진다(busy 를 되돌릴 필요 없음).
    chooseLang(next, "settings:app").catch(() => {
      setBusy(false);
      setFailed(true);
    });
  }

  return (
    <div className="flex items-center justify-between px-4 py-3.5">
      <div className="min-w-0 pr-3">
        <p className="text-md">{t("언어", "Language")}</p>
        {(failed || dirty) && (
          <p
            className={cn(
              "mt-0.5 text-sm leading-snug",
              failed ? "text-[var(--color-danger)]" : "text-[var(--color-ink-300)]",
            )}
          >
            {failed
              ? t("언어를 저장하지 못했습니다. 그대로 뒀습니다.", "Couldn't save the language, so nothing changed.")
              : t("저장 안 한 변경이 있습니다. 먼저 저장한 뒤에 바꿔 주십시오.", "You have unsaved changes. Save them first, then switch.")}
          </p>
        )}
      </div>
      <Segmented
        options={[
          { value: "ko", label: "한국어" },
          { value: "en", label: "English" },
        ]}
        value={current}
        onPick={(v) => pick(v as Lang)}
        disabled={dirty}
      />
    </div>
  );
}

/** 단위가 붙는 숫자 입력 — 단위를 필드 안 오른쪽에 고정해 표기·정렬을 통일한다.
 *  전엔 라벨에 "(USDC)" "(분)" 처럼 괄호로 섞여 붙어 있었다. */
export function UnitInput({
  label,
  unit,
  value,
  onChange,
  intOnly = false,
}: {
  label: string;
  unit: string;
  value: string;
  onChange: (v: string) => void;
  intOnly?: boolean;
}) {
  return (
    <label className="block">
      <span className="text-sm text-[var(--color-ink-500)]">{label}</span>
      <span className="relative block mt-1.5">
        <input
          value={value}
          onChange={(e) => onChange(e.target.value)}
          inputMode={intOnly ? "numeric" : "decimal"}
          className={cn(inputBase, "num text-md pr-14")}
        />
        <span
          aria-hidden
          className="pointer-events-none absolute right-3.5 top-1/2 -translate-y-1/2 text-sm text-[var(--color-ink-300)]"
        >
          {unit}
        </span>
      </span>
    </label>
  );
}

export function LimitGroup({
  token,
  single,
  daily,
  onSingle,
  onDaily,
}: {
  token: string;
  single: string;
  daily: string;
  onSingle: (v: string) => void;
  onDaily: (v: string) => void;
}) {
  return (
    <div className="grid grid-cols-2 gap-3">
      <UnitInput label={t("결제당 한도", "Per payment")} unit={token} value={single} onChange={onSingle} />
      <UnitInput label={t("하루 한도", "Per day")} unit={token} value={daily} onChange={onDaily} />
    </div>
  );
}

// ── 회사 신원 — 도메인 증명 ─────────────────────────────────────────────────────────────────

type IdentityView = { domain: string; name: string; url: string; json: string; wallet: string; other: boolean };
type IdentityCheck = { state: string; name: string };

/** 회사 도메인·이름을 적으면 그 도메인에 올릴 budu.json 을 보여 주고, 올렸는지 확인한다.
 *  검증 페이지는 결제한 지갑이 이 파일에 있을 때 «그 도메인이 확인한 지갑» 이라고 보인다. 저장은 이 묶음 안에서 따로 한다. */
export function IdentitySection({ group }: { group?: string }) {
  const [view, setView] = useState<IdentityView | null>(null);
  const [domain, setDomain] = useState("");
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [check, setCheck] = useState<IdentityCheck | null>(null);
  const [copied, copy] = useCopy();

  useEffect(() => {
    let alive = true;
    invoke<IdentityView>("get_identity")
      .then((v) => {
        if (!alive) return;
        setView(v);
        setDomain(v.domain);
        setName(v.name);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, []);

  const dirty = !!view && (domain.trim() !== view.domain || name.trim() !== view.name);

  async function save() {
    setBusy(true);
    setError("");
    setCheck(null);
    try {
      const v = await invoke<IdentityView>("set_identity", { domain, name });
      setView(v);
      setDomain(v.domain);
      setName(v.name);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function verify() {
    setBusy(true);
    setCheck(null);
    try {
      setCheck(await invoke<IdentityCheck>("check_identity"));
    } finally {
      setBusy(false);
    }
  }

  const checkText = (c: IdentityCheck): string =>
    ({
      ok: t(`확인됨 — 검증 페이지가 «${c.name}» 으로 보입니다.`, `Confirmed — the verifier will show «${c.name}».`),
      redirect: t(
        "그 주소가 다른 곳으로 넘깁니다 — 넘기지 말고 그 주소에서 바로 줘야 합니다.",
        "That address redirects — the file must be served there directly.",
      ),
      missing: t("아직 그 자리에 파일이 없습니다.", "There's no file there yet."),
      format: t("파일 형식이 다릅니다 — 아래 내용을 그대로 올려 주세요.", "The file's format is off — upload the text below as is."),
      wallet: t("파일에 이 신원의 지갑 주소가 없습니다.", "The file doesn't list this identity's wallet address."),
      cors: t(
        "파일은 맞지만 브라우저가 읽을 수 없습니다 — 서버가 Access-Control-Allow-Origin 을 보내야 합니다.",
        "The file is right, but browsers can't read it — the server must send Access-Control-Allow-Origin.",
      ),
      unreachable: t("도메인에 닿지 못했습니다.", "Couldn't reach the domain."),
      none: t("도메인과 이름을 먼저 저장해 주세요.", "Save a domain and name first."),
    })[c.state] ?? c.state;

  return (
    <Section icon={<Globe size={13} className="text-[var(--color-ok)]" />} title={t("회사 신원", "Company identity")} group={group} delay={0.18}>
      <p className="text-md leading-relaxed text-[var(--color-ink-500)]">
        {t(
          "회사 도메인에 아래 파일을 올리면, 웹 검증 페이지가 이 지갑의 결제를 그 도메인이 확인한 결제로 보여 줍니다.",
          "Put the file below on your company domain, and the web verifier shows this wallet's payments as confirmed by that domain.",
        )}
      </p>
      <div className="mt-4 flex flex-col gap-2">
        <input
          value={domain}
          onChange={(e) => setDomain(e.target.value)}
          placeholder="haeun.co.kr"
          aria-label={t("회사 도메인", "Company domain")}
          spellCheck={false}
          autoCapitalize="off"
          className={cn(inputBase, "text-md")}
        />
        <input
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder={t("회사 이름", "Company name")}
          aria-label={t("회사 이름", "Company name")}
          maxLength={64}
          className={cn(inputBase, "text-md")}
        />
      </div>
      {view?.other && (
        <p className="mt-2 text-sm text-[var(--color-ink-500)] break-all">
          {t(
            `다른 계정(${view.wallet.slice(0, 4)}…${view.wallet.slice(-4)})에 묶여 있습니다. 옮기려면 도메인·이름을 지워 저장한 뒤 이 계정에서 다시 저장하세요.`,
            `Tied to another account (${view.wallet.slice(0, 4)}…${view.wallet.slice(-4)}). To move it, clear both fields and save, then save again from this account.`,
          )}
        </p>
      )}
      {error && <p className="mt-2 text-sm text-[var(--color-danger)] break-all">{error}</p>}
      <div className="mt-3 flex items-center gap-2">
        <button
          type="button"
          onClick={save}
          disabled={busy || !dirty}
          className="h-9 px-5 rounded-xl text-md font-semibold bg-[var(--color-ok)] text-[var(--color-ok-fg)] disabled:opacity-50"
        >
          {t("저장하기", "Save")}
        </button>
      </div>

      {view?.json && (
        <div className="mt-6">
          <p className="text-sm text-[var(--color-ink-500)]">{t("올릴 자리", "Upload to")}</p>
          <p className="mt-1 font-mono text-sm break-all select-text">{view.url}</p>
          <pre className="mt-3 rounded-xl bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-800)] px-4 py-3 font-mono text-sm whitespace-pre-wrap break-all select-text">
            {view.json}
          </pre>
          <div className="mt-3 flex items-center gap-2">
            <button
              type="button"
              onClick={() => copy(view.json)}
              className="h-9 px-4 rounded-full text-md font-semibold shadow-[inset_0_0_0_1px_var(--color-ivory-300)] dark:shadow-[inset_0_0_0_1px_var(--color-night-600)]"
            >
              {copied ? t("복사됨", "Copied") : t("내용 복사", "Copy")}
            </button>
            <button
              type="button"
              onClick={verify}
              disabled={busy || dirty}
              className="h-9 px-4 rounded-full text-md font-semibold shadow-[inset_0_0_0_1px_var(--color-ivory-300)] dark:shadow-[inset_0_0_0_1px_var(--color-night-600)] disabled:opacity-50"
            >
              {t("올렸는지 확인", "Check")}
            </button>
          </div>
          {check && (
            <p className={cn("mt-2 text-sm", check.state === "ok" ? "text-[var(--color-ok)]" : "text-[var(--color-danger)]")}>
              {checkText(check)}
            </p>
          )}
        </div>
      )}
    </Section>
  );
}
