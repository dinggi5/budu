// 백엔드(Tauri 커맨드)와 주고받는 공유 타입. Rust 구조체와 필드가 일치해야 한다.

export type WalletInfo = { address: string };

/** 계정 하나 — 같은 시드의 HD 파생 인덱스(솔라나 m/44'/501'/n'/0', 팬텀과 같은 순서) + 주소 + 사람이 붙인 이름.
 *  label 이 빈 값이면 화면이 「계정 N」(N = index+1)으로 부른다. */
export type Account = { index: number; address: string; label: string };

export type WalletStatus = {
  state: "encrypted" | "none";
  /** **활성 계정**의 주소. 잔액·받기·보내기·내역이 이 주소 기준이다. */
  address: string | null;
  backed_up: boolean;
  /** 모든 계정(인덱스 순). encrypted 가 아니면 빈 배열. */
  accounts: Account[];
  /** 활성 계정의 파생 인덱스. */
  active: number;
};

/** 잔액 (솔라나). `sol` = 네이티브(수수료) 토큰 — x402 결제엔 필요 없다(수수료는 페이실리테이터).
 *  `usdc` = 결제에 쓰는 돈. 내 USDC 토큰 계정이 아직 없으면 "0.000000". */
export type Balances = { sol: string; usdc: string; network?: string; address?: string };

/** 사용자가 홈 토큰 목록에 추가한 SPL / Token-2022 토큰. */
export type CustomToken = {
  mint: string;
  symbol: string;
  name: string;
  decimals: number;
  program: string;
};

/** 추가 토큰의 잔액 한 줄. */
export type TokenBalance = CustomToken & {
  balance: string;
  raw: string;
};

/** 네트워크 하나의 한도 셋. */
export type NetLimits = { single_usdc: string; daily_usdc: string; auto_approve_usdc: string };

export type Settings = {
  single_usdc: string;
  daily_usdc: string;
  /** 자율 결제 한도(USDC). 이 금액 이하 AI 결제는 세션 잠금 해제 시 비번 없이 자동 승인. "0"=꺼짐. */
  auto_approve_usdc: string;
  /** 세션 자동 잠금 유휴 시간(분). "0"=유휴 잠금 안 함. */
  auto_lock_mins: string;
  /** 잔액 조회·송금에 쓸 RPC 엔드포인트. 빈 값이면 공식 RPC. */
  rpc_url: string;
  /** 자리비움 자동 잠금: 창 포커스 잃으면 세션 즉시 잠금. */
  lock_on_blur: boolean;
  /** 자율 결제 알림: 비번 없이 자동 승인된 결제를 OS 알림으로 사후 통지. */
  notify_auto: boolean;
  /** 승인 요청 알림: AI가 사람 승인이 필요한 결제를 요청하면 OS 알림으로 알린다. */
  notify_approval?: boolean;
  /** 한도·예산 경고 알림: 한도·AI 예산 밖 결제가 막히면 OS 알림으로 알린다. */
  notify_limit?: boolean;
  /** 알림에서 금액 숨기기 — 켜면 알림 제목이 금액 없이 뜬다. */
  notify_hide_amount: boolean;
  /** 알림을 끈 계정 인덱스 목록(보안 경고는 제외). */
  notify_muted_accounts?: number[];
  /** 알림을 끈 AI 에이전트 ID 목록(보안 경고는 제외). */
  notify_muted_agents?: string[];
  /** 프라이버시 모드 — 홈 잔액·결제 금액을 •••• 로 가린다(승인·송금 확인 창 제외). */
  hide_balances?: boolean;
  /** 자율 결제는 화이트리스트(주소록에서 자동 승인을 켠 주소)만. */
  auto_trusted_only: boolean;
  /** 활성 클러스터 번호 — 103=솔라나 데브넷 / 101=솔라나 메인넷.
   *  클러스터별로 사용액·내역·신뢰목록·한도가 분리된다. 목록은 lib/chain.ts 의 CHAINS 가 정본. */
  chain_id: number;
  /** 체인별 한도(키 = chain_id 문자열) — 한도의 정본. 위 평평한 세 칸은 활성 체인 값을 비춘 보기 칸. */
  limits: Record<string, NetLimits>;
  /** 비번 승인한 x402 받는 주소를 화이트리스트에 저절로 넣을까. 기본 꺼짐. */
  auto_learn_trusted: boolean;
  /** 우선순위 수수료 단계 — "off"(없음) · "normal"(보통) · "fast"(빠름). 사람이 보내는 송금(SOL·USDC)에만 붙는다. */
  priority_fee?: string;
  /** 비즈니스 모드 활성화 여부 — ~/.budu/settings.json 에 영구 저장되는 앱 관리 필드. */
  business_mode?: boolean;
};

/** 자율 결제 세션 상태 (메모리의 잠금 해제 키). */
export type SessionStatus = {
  unlocked: boolean;
  remaining_secs: number;
  auto_limit: string;
};

export type SpendView = { usdc: string };

/** 서명 전 시뮬레이션의 계정별 예상 잔액 변화 1줄. */
export type SimBalanceChange = {
  role: "self" | "vault" | "recipient" | "seller" | string;
  symbol: string;
  delta: string;
  raw_delta: string;
  decimals: number;
};

/** 서명 전 트랜잭션 시뮬레이션(simulateTransaction) 미리보기 결과. */
export type SimPreview = {
  status: "ok" | "failed" | "mismatch" | "unavailable";
  changes: SimBalanceChange[];
  units_consumed?: number | null;
  error?: string | null;
};

export type HistoryEntry = {
  ts: number;
  token: string;
  to: string;
  amount: string;
  status: string; // "signed"(정산 대기)|"settled"(정산됨)|"settle_failed"|"blocked"|"failed" + 정산 확정의 "expired"(블록해시 만료·안 나감)|"reverted"(체인에서 실패·안 나감)
  /** signed·settled = 우리 서명(base58), blocked·failed = 사유. */
  detail: string;
  /** x402 정산 tx(판매자가 전한 페이실리테이터 서명, base58). 정산 전엔 빈 값. */
  settle_tx?: string;
  /** x402 결제 대상 URL(표시용). 옛 기록은 없음. */
  resource?: string;
  /** 작업 이름표. 같은 값끼리 묶이고 영수증 CSV 가 작업 단위로 나간다. */
  job?: string;
  /** 체인에서 우리 서명을 확인했다 — settled 면 «체인 확인», expired·reverted 면 확정. */
  checked?: boolean;
  /** 블록해시 마지막 유효 높이(0 또는 생략이면 자동 온체인 확인 대상이 아닌 구버전 기록). */
  valid_until?: number;
  /** 돈은 나갔거나 나갔을 수 있는데 응답 내용을 못 받았다. */
  undelivered?: boolean;
  /** MCP 가 정산된 응답의 내용을 끝까지 받았다고 알렸다(긍정 신호). 없으면 «모름». */
  delivered?: boolean;
  /** 이 결제를 요청한 AI(에이전트 키 이름 — claude-code · codex · antigravity). 키 없는 요청·옛 기록은 없음. */
  agent?: string;
  /** 이 결제를 덮은 위임장 id. 위임장 밖이라 막은 줄에도 붙는다. */
  mandate?: string;
  /** 에이전트 키가 서명한 조달 영수증(출처·시각·응답 해시). */
  receipt?: SignedNote;
  /** 기록마다 고유한 번호. 옛 기록은 없음. */
  id?: string;
};

/** 키가 서명한 문서 한 장 — 원문 JSON 그대로 + 서명자 + 서명(Solana offchain message v0). */
export type SignedNote = { message: string; signer: string; sig: string };

/** AI 연결 화면의 위임장(금액은 USDC 십진, "0" = 없음). */
export type MandateView = {
  id: string;
  budget: string;
  daily: string;
  sellers: string[];
  expires_at: number;
  issued_at: number;
  used: string;
  used_today: string;
  expired: boolean;
  note: SignedNote;
  /** 예전 키에 묶인 판 — 다시 서명할 때까지 이 AI의 결제를 모두 막는다. */
  stale: boolean;
  /** 사용액을 셌다. false 면 내역을 못 읽어 막는 중. */
  usage_ok: boolean;
  /** 보관 파일의 깨진 줄 때문에 못 셌으면 그 파일 경로(빈 값 = 그 이유 아님). */
  usage_archive?: string;
};

/** 부두가 등록을 대행하는 AI — `budu-shared/agent_shared.rs` 의 AGENTS 와 같아야 한다. */
export type AgentId = "claude-code" | "codex" | "antigravity";

/** AI 한 곳 — 에이전트 키·사이드카 하트비트·위임장·최근 결제. */
export type AgentView = {
  id: AgentId;
  registered: boolean;
  key_tail: string;
  alive: boolean;
  alive_keyed: boolean;
  mandate: MandateView | null;
  /** 위임장 파일을 못 읽음 — 이 AI의 결제를 막는 중. 빈 값 = 문제 없음. */
  mandate_error: string;
  recent: HistoryEntry[];
};

/** 승인 창의 «누가 요청했나». */
export type RequestAgentView = {
  state: "registered" | "unregistered" | "keyless" | "bad";
  id: string;
  key_tail: string;
  mandate: string;
};

/** 승인 창의 경고 한 줄 — 늘 켜져 있는 안전장치가 이 결제를 사람에게 넘긴 이유(백엔드 `ipc::Risk`). */
export type PaymentRisk =
  | { kind: "amount_changed"; secs: number; amount: string }
  | { kind: "rapid"; count: number; mins: number }
  | { kind: "pay_to_changed"; host: string; known: string[]; more: number }
  | { kind: "unverified"; what: "resource" | "history" };

/** 열린 작업 예산(백엔드 `job::JobView`) — 사람이 승인 창에서 연 것. */
export type JobView = {
  job: string;
  spent: string;
  budget: string;
  left: string;
  secs_left: number;
  sellers: number;
  /** 사람이 승인한 판매자 주소(payTo) — 판매자 화면이 «이 작업에선 창 없이» 를 표시한다. */
  seller_addrs: string[];
  chain_id: number;
  /** 예산을 연 계정 주소. */
  from: string;
  /** 예산을 연 요청의 에이전트 공개키. null = 키 없는 연결이 연 예산. */
  agent_key: string | null;
};

/** 대조 결과 하나 — 판정이 아니라 비교의 결과다.
 *  wallet: match(같음) | differs(다름) | unset(등록 지갑 없음) | unknown(비교 불가)
 *  domain: match | differs | unknown */
export type PaymentRequest = {
  id: string;
  token: string;
  to: string;
  amount: string;
  memo: string;
  created: number;
  /** "x402-svm"(솔라나 부분 서명)만 받는다. 그 밖·없음은 백엔드가 거절한다. */
  kind?: string;
  /** x402일 때 결제 대상 리소스 URL. */
  resource?: string;
  /** 요청 생성 시점의 체인 ID. 승인 시 현재 활성 체인과 다르면 백엔드가 거부. */
  chain_id?: number;
  /** 요청 생성 시점의 활성 계정 — 파생 인덱스 + 주소. 승인 시 지금 계정과 다르면
   *  백엔드가 거부하고, 같으면 승인 전체를 그 계정으로 고정한다. from 이 비면 옛 요청(검사 없음). */
  account?: number;
  from?: string;
  /** x402 솔라나 결제 조건 — 승인 창이 수수료 지불자·온체인 메모를 보여 준다. */
  svm?: SvmTerms;
  /** 작업 이름표 — 있으면 승인 창이 «이 작업 전체를 N USDC 까지» 를 고르게 한다. */
  job?: string;
  /** 외부 응답 본문에서 이어진 교차 출처 연쇄 결제 원인 출처(있으면 자율 차단 + 승인 창 경고). */
  tainted_from?: string;
  /** 1.4.2+ MCP 가 출처 추적 검사를 거쳤음을 나타내는 서명된 플래그. */
  taint_checked?: boolean;
  /** 1.5.3+ 비즈니스 기밀 메타데이터(온체인엔 평문 대신 해시·X25519 암호문 기록). */
  biz_meta?: string;
  /** 사이드카가 기다리는 동안 켜 두는 표시(돈과 무관, 서명에서 빠진다). */
  lease?: boolean;
  /** 에이전트 키 서명 — 키 없는 연결·옛 요청은 없음. 판정(등록됨·틀림)은 백엔드가 한다. */
  agent?: { id: string; pubkey: string; sig: string } | null;
};

/** MCP 가 402 에서 고른 솔라나 exact 조건 — 백엔드 `policy::SvmTerms` 와 같은 모양. */
export type SvmTerms = {
  network: string;
  asset: string;
  pay_to: string;
  /** base unit 정수 문자열. */
  amount: string;
  /** 수수료 지불자(페이실리테이터). */
  fee_payer: string;
  /** 판매자가 정한 온체인 메모. 없으면 지갑이 난수를 넣는다. */
  memo?: string;
};

/** 승인 창의 한도 상황 — 빈 값 = 그 한도 없음. */
export type LimitRoom = { single: string; daily: string; spent: string; left_after: string };

/** 로컬 주소 코퍼스에서 발견된 유사 주소 1건(주소 오염 경고용). */
export type SimilarMatch = {
  address: string;
  source: "account" | "whitelist" | "payment" | "send";
  label: string;
  prefix_match: number;
  suffix_match: number;
};

/** 유사 주소 검사 결과 — 일부 로컬 파일을 읽지 못했으면 `unreadable: true`. */
export type SimilarCheck = {
  matches: SimilarMatch[];
  unreadable: boolean;
};

export type AgentStatus = { connected: boolean; client: string };

/** AI 연결 화면 감지 상태 — 전부 로컬 파일 감지, 최종 진실은 AgentStatus. */
export type ConnectStatus = {
  /** 찾아낸 codex CLI 경로 — 있으면 «연결» 버튼, 없으면 명령 복사. */
  codex_path: string | null;
  codex_registered: boolean;
  codex_registered_other: boolean;
  cli_path: string | null;
  /** budu 등록이 있고 command 가 이 빌드의 budu-mcp 경로와 일치. */
  cli_registered: boolean;
  /** budu 등록은 있는데 다른 경로를 가리킴(옛 설치 등) — 재등록 안내 대상. */
  cli_registered_other: boolean;
  /** budu 등록에 에이전트 이름(BUDU_AGENT)이 실려 있다 — 없으면 키 없는 옛 연결. */
  cli_keyed: boolean;
  codex_keyed: boolean;
  /** Antigravity 설정 폴더(~/.gemini/config)가 있다. */
  ag_installed: boolean;
  ag_registered: boolean;
  ag_registered_other: boolean;
  ag_keyed: boolean;
  /** 등록·안내용 budu-mcp 경로. 임시 위치 실행 중이면 설치본으로 해석된 값. */
  mcp_path: string | null;
  /** 임시 위치(App Translocation·DMG)에서 실행 중 — mcp_path 까지 없으면 이전 안내. */
  temp_location: boolean;
  /** 지금 실행 중인 이 앱의 버전. */
  app_version: string;
  /**
   * 임시 위치 실행이라 **설치본** 경로를 등록하게 되는데 그 설치본이 이 앱과 다른
   * 버전일 때, 그 설치본 버전. AI에 붙을 budu-mcp 는 설치본 안의 것이라 화면과
   * 실물이 갈린다. 같거나 못 읽으면 null.
   */
  installed_version_mismatch: string | null;
};

/** connect_claude_code 가 실패할 때 주는 모양. */
export type ConnectError = {
  message: string;
  /**
   * 옛 budu 등록을 되살리는 `claude mcp add-json …` 명령. 화면이 안내하는 수동
   * 재등록은 `remove; add` 라서, add 가 또 실패하면 원복해 둔 등록까지 지운다 —
   * 그때 되돌릴 손잡이. 지우기 전에 옛 항목이 있었을 때만 채워진다.
   */
  restore_command: string | null;
};
