// 무역·항만 데이터 디렉터리 정적 카탈로그(v1) 및 외부 파트너 입점 스키마.
// 기본 내장 공급사는 부산항(KR · KRPUS) 부두 게이트웨이이며,
// 외부 파트너는 동일한 JSON v1 메타데이터로 국가·항만별 공급사를 추가할 수 있다.

export type BillingMode = "public_raw_free" | "public_raw_paid" | "processed_brief" | "partner_api";

export type DirectoryEndpoint = {
  path: string;
  title: string;
  title_en?: string;
  price_usdc: string;
  billing_mode: BillingMode;
  fresh_secs: number;
  source_label?: string;
};

export type DirectoryProvider = {
  id: string;
  name: string;
  name_en?: string;
  operator?: string;
  country_code: string;
  port_code: string;
  port_label: string;
  port_label_en?: string;
  base_url: string;
  /** 데브넷 테스트용 로컬·별도 게이트웨이 URL (선택). */
  devnet_base_url?: string;
  org_domain?: string;
  pay_on_success: boolean;
  pay_to: { mainnet?: string; devnet?: string };
  endpoints: DirectoryEndpoint[];
  /** 앱 기본 내장 공급사 여부 (커스텀 파트너는 삭제 가능). */
  builtin?: boolean;
};

export type DirectoryDomainCheck = {
  state: "ok" | "redirect" | "missing" | "format" | "wallet" | "unreachable" | "invalid_domain" | "invalid_wallet" | string;
  name: string;
};

export const BUILTIN_DIRECTORY_PROVIDERS: DirectoryProvider[] = [
  {
    id: "budu-port-krpus",
    name: "부두 부산항 데이터 게이트웨이",
    name_en: "Budu Busan Port Gateway",
    operator: "Budu",
    country_code: "KR",
    port_code: "KRPUS",
    port_label: "부산항 · KR",
    port_label_en: "Busan Port · KR",
    base_url: "https://budu-port-eiejxxx6fa-du.a.run.app",
    devnet_base_url: "http://127.0.0.1:4021",
    org_domain: "budu-port-eiejxxx6fa-du.a.run.app",
    pay_on_success: true,
    pay_to: {
      mainnet: "FTJv216m3TxgSpVJK5sr7JfoXCuUB8Wsnmyb4D7Bciww",
      devnet: "Fu3EW25qJEQPpmCt97UqjBuEYdkkkfmxqVN8RXJxq6ei",
    },
    builtin: true,
    endpoints: [
      {
        path: "/wave",
        title: "부산 인근 파고·풍속 관측",
        title_en: "Busan wave & wind observations",
        price_usdc: "0",
        billing_mode: "public_raw_free",
        fresh_secs: 1800,
        source_label: "기상청 API허브 해양관측",
      },
      {
        path: "/tide",
        title: "부산항 만조·간조 예보",
        title_en: "Busan Port tide forecast",
        price_usdc: "0",
        billing_mode: "public_raw_free",
        fresh_secs: 43200,
        source_label: "국립해양조사원 조석예보",
      },
      {
        path: "/congestion",
        title: "부산항 정박지·터미널 혼잡 현황",
        title_en: "Busan Port anchorage & terminal congestion",
        price_usdc: "0",
        billing_mode: "public_raw_free",
        fresh_secs: 900,
        source_label: "해양수산부 Port-MIS",
      },
      {
        path: "/busan-arrival-brief",
        title: "부산항 입항 판단 가공 브리핑",
        title_en: "Busan Port arrival decision briefing",
        price_usdc: "0.06",
        billing_mode: "processed_brief",
        fresh_secs: 900,
        source_label: "부두 가공 브리핑 (파고·조석·혼잡·체선 리스크)",
      },
    ],
  },
];

/** 추후 확장 대상 항만·분야(파트너 JSON 스키마 입점 안내용). */
export const PLANNED_DIRECTORY_REGIONS = [
  { code: "KR-UNI", ko: "관세청 통관·환율 (BYOK)", en: "Korea Customs · UNI-PASS (BYOK)" },
  { code: "SGSIN", ko: "싱가포르항 · SG", en: "Singapore Port · SG" },
  { code: "NLRTM", ko: "로테르담항 · NL", en: "Rotterdam Port · NL" },
  { code: "GLOBAL", ko: "민간 AIS·탄소 파트너", en: "Private AIS & carbon partners" },
] as const;

export const PARTNER_JSON_TEMPLATE = JSON.stringify(
  {
    v: 1,
    providers: [
      {
        id: "partner-ais-sgsin",
        name: "해운 AIS 데이터 파트너",
        name_en: "Maritime AIS Partner",
        operator: "Partner Corp",
        country_code: "SG",
        port_code: "SGSIN",
        port_label: "싱가포르항 · SG",
        port_label_en: "Singapore Port · SG",
        base_url: "https://api.partner.example",
        org_domain: "partner.example",
        pay_on_success: true,
        pay_to: {
          mainnet: "<PARTNER_SOLANA_MAINNET_ADDRESS>",
        },
        endpoints: [
          {
            path: "/ais/position",
            title: "실시간 선박 위치 조회",
            title_en: "Live vessel position lookup",
            price_usdc: "0.10",
            billing_mode: "partner_api",
            fresh_secs: 300,
            source_label: "Partner AIS",
          },
        ],
      },
    ],
  },
  null,
  2,
);

/** 활성 체인(101=메인넷, 103=데브넷)에 맞는 공급사 수취 주소. */
export function providerPayToForChain(provider: DirectoryProvider, chainId: number): string {
  const raw = chainId === 101 ? provider.pay_to.mainnet : provider.pay_to.devnet;
  return (raw ?? "").trim();
}

/** 메인넷에서는 파싱된 프로토콜이 `https:` 인 URL 만 표시·복사한다(데브넷 전용 주소가 있으면 데브넷에서 우선 사용). */
export function providerBaseUrlForChain(provider: DirectoryProvider, chainId: number): string {
  const raw = (chainId !== 101 && provider.devnet_base_url ? provider.devnet_base_url : provider.base_url).trim();
  if (!raw) return "";
  if (chainId === 101) {
    try {
      const u = new URL(raw);
      return u.protocol === "https:" ? raw : "";
    } catch {
      return "";
    }
  }
  return raw;
}
