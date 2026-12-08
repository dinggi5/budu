// 도움말 화면 — 큰 창 전용(팝오버엔 들어오는 길이 없다), 4개 접기/펼치기 카테고리 목록 + 본문 2단.
// 콘텐츠는 helpContent.tsx · helpSafety.tsx · helpBusiness.tsx 에 있다.

import { useEffect, useState } from "react";
import { motion } from "framer-motion";
import { ChevronRight } from "lucide-react";
import { cn } from "@/lib/cn";
import { HELP_GROUPS, HELP_SECTIONS, type HelpGroupId } from "@/lib/helpContent";
import { PageTitle, Selectable, ink, inkSoft, muted, sunken, useWidth } from "@/components/win";
import { t } from "@/lib/i18n";

function groupOf(topicId?: string): HelpGroupId {
  return HELP_SECTIONS.find((s) => s.id === topicId)?.group ?? HELP_GROUPS[0].id;
}

/** 왼쪽 단 = 4개 접기/펼치기 카테고리 목록, 오른쪽 = 고른 주제 하나(장부와 같은 2단). 본문 14px. */
export function HelpScreen({ initialTopic }: { initialTopic?: string }) {
  const [page, pageW] = useWidth<HTMLDivElement>();
  const wide = pageW >= 690;
  const [id, setId] = useState(() => initialTopic || HELP_SECTIONS[0]?.id);
  const [openGroups, setOpenGroups] = useState<Set<HelpGroupId>>(() =>
    initialTopic ? new Set([groupOf(initialTopic)]) : new Set(),
  );

  useEffect(() => {
    if (!initialTopic) return;
    setId(initialTopic);
    const g = groupOf(initialTopic);
    setOpenGroups((prev) => (prev.has(g) ? prev : new Set(prev).add(g)));
  }, [initialTopic]);

  const sec = HELP_SECTIONS.find((s) => s.id === id) ?? HELP_SECTIONS[0];
  const visibleGroupIds = HELP_GROUPS.filter((g) => HELP_SECTIONS.some((s) => s.group === g.id)).map((g) => g.id);
  const allOpen = visibleGroupIds.length > 0 && visibleGroupIds.every((gid) => openGroups.has(gid));

  const toggleAll = () => {
    setOpenGroups(allOpen ? new Set() : new Set(visibleGroupIds));
  };

  const toggleGroup = (gid: HelpGroupId) => {
    setOpenGroups((prev) => {
      const next = new Set(prev);
      if (next.has(gid)) next.delete(gid);
      else next.add(gid);
      return next;
    });
  };

  const selectTopic = (topicId: string) => {
    setId(topicId);
    const g = groupOf(topicId);
    setOpenGroups((prev) => (prev.has(g) ? prev : new Set(prev).add(g)));
  };

  const groupedList = (
    <div className="space-y-1">
      {HELP_GROUPS.map((g) => {
        const items = HELP_SECTIONS.filter((s) => s.group === g.id);
        if (!items.length) return null;
        const isOpen = openGroups.has(g.id);
        const hasActive = items.some((s) => s.id === sec.id);
        const panelId = `help-group-${g.id}`;
        return (
          <div key={g.id}>
            <button
              type="button"
              onClick={() => toggleGroup(g.id)}
              aria-expanded={isOpen}
              aria-controls={panelId}
              className={cn(
                "w-full rounded-[10px] px-3 py-2 flex items-center justify-between gap-2 text-left transition-colors duration-[var(--duration-fast)]",
                "hover:bg-[var(--color-ivory-200)] dark:hover:bg-[var(--color-night-700)]/60",
                hasActive ? cn(ink, "font-semibold") : cn(inkSoft, "font-semibold"),
              )}
            >
              <span className="text-md leading-snug">{g.title}</span>
              <span className={cn("inline-flex items-center gap-1.5 shrink-0 text-sm font-normal num", muted)}>
                <span>{items.length}</span>
                <ChevronRight
                  size={14}
                  className={cn(
                    "transition-transform duration-[var(--duration-base)] ease-[var(--ease-standard)]",
                    isOpen && cn("rotate-90", ink),
                  )}
                />
              </span>
            </button>
            <div
              id={panelId}
              inert={!isOpen}
              className={cn(
                "grid transition-[grid-template-rows] duration-[var(--duration-base)] ease-[var(--ease-standard)]",
                isOpen ? "grid-rows-[1fr]" : "grid-rows-[0fr]",
              )}
            >
              <div className="overflow-hidden">
                <ul className="flex flex-col gap-0.5 pt-0.5 pb-2 pl-1.5">
                  {items.map((s) => (
                    <li key={s.id}>
                      <Selectable on={s.id === sec.id} onClick={() => selectTopic(s.id)} className="px-3 py-2">
                        <span className={cn("block text-md leading-snug", s.id === sec.id ? cn(ink, "font-semibold") : inkSoft)}>
                          {s.title}
                        </span>
                      </Selectable>
                    </li>
                  ))}
                </ul>
              </div>
            </div>
          </div>
        );
      })}
    </div>
  );

  return (
    <div ref={page} className="flex h-screen min-w-0 flex-1 bg-[var(--color-ivory-100)] dark:bg-[var(--color-night-900)]">
      {wide && (
        <nav className={cn("h-full w-[228px] shrink-0 overflow-y-auto px-3 pt-14 win-native:pt-6 pb-6", sunken)}>
          <div className="px-3 mb-4 flex items-center justify-between gap-2">
            <span className={cn("text-sm font-semibold", ink)}>{t("도움말", "Help")}</span>
            <button
              type="button"
              onClick={toggleAll}
              className={cn(
                "shrink-0 rounded text-sm transition-colors hover:underline",
                muted,
                "hover:text-[var(--color-ink-900)] dark:hover:text-[var(--color-night-ink)]",
                "focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--color-ok)]",
              )}
            >
              {allOpen ? t("모두 접기", "Collapse all") : t("모두 펼치기", "Expand all")}
            </button>
          </div>
          {groupedList}
        </nav>
      )}
      <section className="flex-1 min-w-0 h-full overflow-y-auto px-6 min-[1100px]:px-10 pt-14 win-native:pt-6 pb-12">
        {!wide && (
          <select
            value={sec.id}
            onChange={(e) => selectTopic(e.target.value)}
            aria-label={t("주제", "Topic")}
            className={cn(
              "mb-5 h-8 max-w-full rounded-full px-3 text-md bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-700)]",
              "focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--color-ok)]",
              ink,
            )}
          >
            {HELP_GROUPS.map((g) => {
              const items = HELP_SECTIONS.filter((s) => s.group === g.id);
              if (!items.length) return null;
              return (
                <optgroup key={g.id} label={g.title}>
                  {items.map((s) => (
                    <option key={s.id} value={s.id}>
                      {s.title}
                    </option>
                  ))}
                </optgroup>
              );
            })}
          </select>
        )}
        <motion.div
          key={sec.id}
          initial={{ opacity: 0, y: 6 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: 0.2, ease: [0.4, 0, 0.2, 1] }}
        >
          <PageTitle title={sec.title} />
          <div className={cn("mt-5 text-md leading-[1.75] max-w-[72ch]", inkSoft)}>{sec.body}</div>
        </motion.div>
      </section>
    </div>
  );
}
