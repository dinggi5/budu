// 도움말 화면 — 큰 창 전용(팝오버엔 들어오는 길이 없다), 주제 목록 + 본문 2단.
// 콘텐츠는 helpContent.tsx 한 곳에 있다.

import { useEffect, useState } from "react";
import { motion } from "framer-motion";
import { cn } from "@/lib/cn";
import { HELP_SECTIONS } from "@/lib/helpContent";
import { Eyebrow, PageTitle, Selectable, ink, inkSoft, sunken, useWidth } from "@/components/win";
import { t } from "@/lib/i18n";

/** 왼쪽 단 = 주제 목록(고르면 회색 둥근 면), 오른쪽 = 고른 주제 하나(장부와 같은 2단). 본문 14px. */
export function HelpScreen({ initialTopic }: { initialTopic?: string }) {
  // 창 폭이 아니라 실제 자리(레일 뺀 것) — 장부와 같은 기준.
  const [page, pageW] = useWidth<HTMLDivElement>();
  const wide = pageW >= 690;
  const [id, setId] = useState(() => initialTopic || HELP_SECTIONS[0]?.id);
  useEffect(() => {
    if (initialTopic) setId(initialTopic);
  }, [initialTopic]);
  const sec = HELP_SECTIONS.find((s) => s.id === id) ?? HELP_SECTIONS[0];
  const list = (
    <ul className="flex flex-col gap-0.5">
      {HELP_SECTIONS.map((s) => (
        <li key={s.id}>
          <Selectable on={s.id === sec.id} onClick={() => setId(s.id)} className="px-3 py-2">
            <span className={cn("block text-md leading-snug", s.id === sec.id ? cn(ink, "font-semibold") : inkSoft)}>{s.title}</span>
          </Selectable>
        </li>
      ))}
    </ul>
  );
  return (
    <div ref={page} className="flex h-screen min-w-0 flex-1 bg-[var(--color-ivory-100)] dark:bg-[var(--color-night-900)]">
      {wide && (
        <nav className={cn("h-full w-[228px] shrink-0 overflow-y-auto px-3 pt-14 win-native:pt-6 pb-6", sunken)}>
          <Eyebrow className="px-3 mb-2">{t("도움말", "Help")}</Eyebrow>
          {list}
        </nav>
      )}
      <section className="flex-1 min-w-0 h-full overflow-y-auto px-6 min-[1100px]:px-10 pt-14 win-native:pt-6 pb-12">
        {!wide && (
          <select
            value={sec.id}
            onChange={(e) => setId(e.target.value)}
            aria-label={t("주제", "Topic")}
            className={cn("mb-5 h-8 max-w-full rounded-full px-3 text-md outline-none bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-700)]", ink)}
          >
            {HELP_SECTIONS.map((s) => (
              <option key={s.id} value={s.id}>
                {s.title}
              </option>
            ))}
          </select>
        )}
        <motion.div key={sec.id} initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.2, ease: [0.4, 0, 0.2, 1] }}>
          <PageTitle title={sec.title} />
          <div className={cn("mt-5 text-md leading-[1.75] max-w-[72ch]", inkSoft)}>{sec.body}</div>
        </motion.div>
      </section>
    </div>
  );
}
