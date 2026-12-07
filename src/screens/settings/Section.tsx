// 설정 화면의 틀 — 묶음 카드(Section)·줄 묶음(RowGroup)·토글 줄(ToggleRow), 큰 창 목록이 고른 묶음(NavCtx).

import { createContext, useContext, type ReactNode } from "react";
import { motion } from "framer-motion";
import { cn } from "@/lib/cn";
import { cardBase, enter, Switch } from "@/components/ui";
import { isWindow } from "@/lib/win";
import { PageTitle } from "@/components/win";

/** 큰 창에서 왼쪽 목록이 고른 묶음 이름(팝오버는 null = 전부). */
export const NavCtx = createContext<string | null>(null);

/** 설정 화면의 그룹 섹션 — 아이콘+제목 헤더를 단 카드. 길게 쌓이던 설정을 도메인별로 끊어 준다.
 *  delay = 카드별 미세 스태거(코다와리 — 위에서부터 차례로 떠오르게). */
export function Section({
  icon,
  title,
  group,
  help,
  delay = 0,
  children,
}: {
  icon: ReactNode;
  title: string;
  /** 큰 창 왼쪽 목록에서 이 섹션이 속한 묶음 — 없으면 제목. 한 묶음에 섹션 둘을 둘 때(«비즈니스 모드» 안의 «회사 신원») 쓴다. */
  group?: string;
  /** 제목 옆에 붙는 `?` 간편 도움말. */
  help?: ReactNode;
  delay?: number;
  children: ReactNode;
}) {
  const sel = useContext(NavCtx);
  const heading = help ? (
    <span className="inline-flex items-center gap-1.5">
      <span>{title}</span>
      {help}
    </span>
  ) : (
    title
  );
  // 큰 창 — 카드 없이 제목과 여백만. 왼쪽 목록에서 고른 묶음만 그린다.
  if (isWindow) {
    if (sel && sel !== (group ?? title)) return null;
    return (
      // 넓으면 fieldset 이 두 단으로 흐른다 — 묶음 하나가 두 단에 걸쳐 쪼개지지 않게.
      <motion.section {...enter} transition={{ ...enter.transition, delay: 0 }} className="w-full mb-8">
        <PageTitle title={heading} />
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
        {help}
      </div>
      <div className="mt-3">{children}</div>
    </motion.section>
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
