// 설정 «정보» 묶음 — 버전 · 앱 업데이트 · 오픈소스 링크.

import { useEffect, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ExternalLink, Info } from "lucide-react";
import { GITHUB_URL } from "@/lib/helpContent";
import { t } from "@/lib/i18n";
import { RowGroup, Section } from "./Section";
import { UpdateSection } from "./UpdateSection";

/** 정보 섹션 — 버전 + 앱 업데이트 + "직접 감사할 수 있다"는 신뢰 프레이밍 + 소스 링크.
 *  키를 맡기는 앱이라 "믿어달라"가 아니라 "직접 읽어보라"가 유일하게 정직한 근거 —
 *  그래서 묻힌 링크가 아니라 설정 하단의 제 카드로 둔다. */
export function AboutSection({ dirty = false }: { dirty?: boolean }) {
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

      <RowGroup>
        <UpdateSection dirty={dirty} />
      </RowGroup>

      {/* 저장소가 공개라 쓸 수 있는 문장이다 — 다시 비공개로 돌리면 이 문장부터 고친다. */}
      <p className="mt-5 text-md leading-relaxed text-[var(--color-ink-500)]">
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
        <button
          type="button"
          onClick={() => openUrl(`${GITHUB_URL}/blob/main/TERMS.md`).catch(() => {})}
          className="inline-flex items-center gap-1.5 text-[var(--color-ink-700)] dark:text-[var(--color-night-ink)] hover:underline"
        >
          <ExternalLink size={12} />
          {t("서비스 약관", "Terms of Service")}
        </button>
        <button
          type="button"
          onClick={() => openUrl(`${GITHUB_URL}/blob/main/PRIVACY.md`).catch(() => {})}
          className="inline-flex items-center gap-1.5 text-[var(--color-ink-700)] dark:text-[var(--color-night-ink)] hover:underline"
        >
          <ExternalLink size={12} />
          {t("개인정보 처리방침", "Privacy Policy")}
        </button>
        <button
          type="button"
          onClick={() => openUrl(`${GITHUB_URL}/blob/main/LICENSE`).catch(() => {})}
          className="inline-flex items-center gap-1.5 text-[var(--color-ink-700)] dark:text-[var(--color-night-ink)] hover:underline"
        >
          <ExternalLink size={12} />
          {t("오픈소스 라이선스", "Open Source License")}
        </button>
        {/* 앱에 Pretendard 를 함께 담아 배포하므로 OFL 1.1 이 고지를 요구한다. */}
        <span className="mt-1 text-[var(--color-ink-300)]">
          {t("글꼴 Pretendard — SIL Open Font License 1.1", "Font Pretendard — SIL Open Font License 1.1")}
        </span>
        <span className="text-[var(--color-ink-300)]">{t("MIT 라이선스", "MIT License")}</span>
      </div>
    </Section>
  );
}
