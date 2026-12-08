import type {
  Account,
  AgentId,
  AgentView,
  CustomToken,
  HistoryEntry,
  JobView,
  MandateView,
  PaymentRequest,
  Settings,
} from "@/lib/types";
import type { VaultConfig, VaultTopupRecord } from "@/lib/vault";
import type { Send } from "@/components/send/sendParts";
import { decimalToUnits, unitsToDecimal } from "@/lib/vault";

// PROOF_TX and SELLER are public devnet references from docs/DEVNET-PROOF.md
// so opening the verifier replays the published devnet example.
// OWNER and UNVERIFIED_SELLER are Ed25519 off-curve demo-only addresses.
// No request here creates a chain transaction.
export const PROOF_TX = "7sBRWTYekFK9H3gLKpbZvnE4DMko3nSwuyJs2SQXigSo6fFUwGCxjZvXcDx8o4xKiibn7NVSYnxXFbntYSpgffs";
export const OWNER = "BuduDemoWa11et11111111111111111111111111111";
export const SELLER = "Fu3EW25qJEQPpmCt97UqjBuEYdkkkfmxqVN8RXJxq6ei";
export const UNVERIFIED_SELLER = "Unver1f1edA1SSe11erDemo11111111111111111129";
export const AGENT_KEY_TAILS: Record<AgentId, string> = {
  antigravity: "x7G2",
  "claude-code": "fM8r",
  codex: "c9Kp",
};
export const PROJECT = "부산항 입항 브리핑";
export const PORT = "https://busan-port.example";
export const DEMO_PASSWORD: string = import.meta.env.BUDU_DEMO_APPROVAL_INPUT;
export const now = () => Math.floor(Date.now() / 1000);
export const decimal = (units: bigint) => unitsToDecimal(units, 6);
export function amount(value: string, decimals = 6) {
  const result = decimalToUnits(value, decimals);
  if (result === null) throw new Error("금액을 확인해 주세요.");
  return result;
}
export function today() {
  const midnight = new Date();
  midnight.setHours(0, 0, 0, 0);
  return midnight.getTime() / 1000;
}
export function todayUtc() {
  const d = new Date();
  return Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate()) / 1000;
}
export const verifierUrl = () => new URL("../#tx=" + PROOF_TX + "&net=devnet", location.href).href;

export const vaultConfig: VaultConfig = {
  multisig: "GaPH3eSthHPPdZ55btQdq9nWHirM2Q54oXGnhWVQqwuX",
  spending_limit: "EJVckJ7KQbwbWmVfB1xjUCQ1qvkESbf324SYHE3wFrUq",
  vault: "BYkkY28iBHgR1uPkEexWaytn9y8o2uq3CrW1ecz2gaN4",
  label: "부산항 운영 금고",
  chain_id: 103,
  vault_index: 0,
};

export function mandate(budget: string, daily: string, sellers: string[], days: number, signer = OWNER): MandateView {
  return {
    id: crypto.randomUUID(),
    budget,
    daily,
    sellers,
    expires_at: days ? now() + days * 86400 : 0,
    issued_at: now(),
    used: "0",
    used_today: "0",
    expired: false,
    stale: false,
    usage_ok: true,
    note: { signer, message: "브라우저 체험용 위임장", sig: "" },
  };
}

export type AgentReg = {
  id: AgentId;
  registered: boolean;
  pubkey: string;
  key_tail: string;
  revoked: boolean;
  alive: boolean;
  alive_keyed: boolean;
  mcp_registered: boolean;
  mcp_keyed: boolean;
};

function accountData(seeded: boolean) {
  const antigravity = mandate("5", "2", [SELLER], 30);
  const claude = mandate("3", "1", [SELLER], 14);
  const mandates: Record<AgentId, MandateView | null> = seeded
    ? { antigravity, "claude-code": claude, codex: null }
    : { antigravity: null, "claude-code": null, codex: null };
  const mandateIds: Record<AgentId, string[]> = seeded
    ? { antigravity: [antigravity.id], "claude-code": [claude.id], codex: [] }
    : { antigravity: [], "claude-code": [], codex: [] };
  const history: HistoryEntry[] = [];
  if (seeded) {
    for (const [i, path] of ["wave", "tide", "congestion", "carbon"].entries()) {
      const agentId: AgentId = i === 3 ? "claude-code" : "antigravity";
      const m = mandates[agentId];
      const ts = Math.max(today(), now() - (i + 1) * 180);
      if (m) m.issued_at = Math.min(m.issued_at, ts);
      history.push({
        id: `seed-${i}`,
        ts,
        to: SELLER,
        token: "USDC",
        amount: ["0.01", "0.05", "0.04", "0.02"][i],
        job: i === 3 ? "부산항 탄소 배출 보고서" : PROJECT,
        resource: PORT + "/" + path,
        agent: agentId,
        mandate: m?.id,
        status: "settled",
        detail: `demo-seed-${i}`,
        checked: true,
        delivered: true,
      });
    }
    const blockedTs = Math.max(today(), now() - 270);
    antigravity.issued_at = Math.min(antigravity.issued_at, blockedTs);
    history.splice(1, 0, {
      id: "seed-blocked",
      ts: blockedTs,
      to: UNVERIFIED_SELLER,
      token: "USDC",
      amount: "1.50",
      job: PROJECT,
      resource: "https://unverified-ais.example/vessel-live",
      agent: "antigravity",
      mandate: antigravity.id,
      status: "blocked",
      detail: "reason:mandate.seller",
      delivered: false,
    });
  }
  const savings = history
    .filter((row) => row.status === "settled")
    .slice(0, 3)
    .map((row) => ({ ts: row.ts, url: row.resource, amount: row.amount, job: row.job, agent: row.agent }));
  const topups: VaultTopupRecord[] = seeded
    ? [
        {
          ts: Math.max(today(), now() - 3600),
          vault: vaultConfig.vault,
          to: OWNER,
          units: 25000000,
          units_str: "25000000",
          signature: "demo-vault-seed",
          status: "confirmed",
          detail: "",
          valid_until: 0,
          chain_id: 103,
          finalized: true,
        },
      ]
    : [];
  return {
    history,
    savings,
    mandates,
    mandateIds,
    usdc: seeded ? 24880000n : 0n,
    sol: seeded ? 850000000n : 0n,
    sends: [] as Send[],
    vault: seeded ? ({ ...vaultConfig } as VaultConfig) : null,
    topups,
  };
}

const ED_P = (1n << 255n) - 19n;
const ED_D = 37095705934669439343138083508754565189542113879843219016388785533085940283555n;
function modPow(base: bigint, exp: bigint, mod: bigint) {
  let r = 1n, b = ((base % mod) + mod) % mod, e = exp;
  for (; e > 0n; e >>= 1n, b = (b * b) % mod) if (e & 1n) r = (r * b) % mod;
  return r;
}
function isOffCurve(bytes: Uint8Array) {
  let y = 0n;
  for (let i = 31; i >= 0; i--) y = (y << 8n) | BigInt(i === 31 ? bytes[i] & 0x7f : bytes[i]);
  if (y >= ED_P) return true;
  const y2 = (y * y) % ED_P;
  const x2 = (((y2 - 1n + ED_P) % ED_P) * modPow((ED_D * y2 + 1n) % ED_P, ED_P - 2n, ED_P)) % ED_P;
  return x2 !== 0n && modPow(x2, (ED_P - 1n) >> 1n, ED_P) !== 1n;
}
export function randomAddr() {
  const alphabet = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
  const bytes = new Uint8Array(32);
  do { crypto.getRandomValues(bytes); } while (!isOffCurve(bytes));
  let n = 0n, out = "";
  for (const b of bytes) n = (n << 8n) | BigInt(b);
  for (; n > 0n; n /= 58n) out = alphabet[Number(n % 58n)] + out;
  for (const b of bytes) { if (b === 0) out = "1" + out; else break; }
  return out || "1";
}

function createNetwork(devnet: boolean) {
  const firstWallet = accountData(devnet);
  const job: JobView | null = devnet
    ? {
        job: "부산항 탄소 배출 보고서",
        budget: "0.50",
        spent: "0.02",
        left: "0.48",
        secs_left: 900,
        sellers: 1,
        seller_addrs: [SELLER],
        chain_id: 103,
        from: OWNER,
        agent_key: "claude-code-demo",
      }
    : null;
  const vaultBalances = new Map<string, bigint>();
  const spendingLimits = new Map<string, { limit: bigint; left: bigint }>();
  const knownVaults = new Map<string, VaultConfig>();
  if (devnet) {
    vaultBalances.set(vaultConfig.vault, 225000000n);
    spendingLimits.set(vaultConfig.spending_limit, { limit: 50000000n, left: 25000000n });
    knownVaults.set(`${vaultConfig.multisig}:${vaultConfig.spending_limit}`, { ...vaultConfig });
  }
  return {
    wallets: [firstWallet],
    job,
    jobUpdatedAt: devnet ? now() : 0,
    jobIdleSecs: devnet ? 900 : 0,
    ended: null as JobView | null,
    tokens: [] as CustomToken[],
    trusted: devnet ? [SELLER] : [],
    names: new Map<string, string>(),
    vaultBalances,
    spendingLimits,
    knownVaults,
  };
}

function createModel() {
  const caps = { single_usdc: "2", daily_usdc: "2", auto_approve_usdc: "0" };
  const settings: Settings = {
    ...caps,
    limits: { "103": { ...caps }, "101": { ...caps } },
    auto_lock_mins: "15",
    chain_id: 103,
    rpc_url: "",
    lock_on_blur: false,
    notify_auto: true,
    notify_approval: true,
    notify_limit: true,
    notify_hide_amount: false,
    auto_trusted_only: true,
    auto_learn_trusted: false,
    business_mode: true,
  };
  return {
    settings,
    active: 0,
    accounts: [{ index: 0, label: "항만 운영", address: OWNER }] as Account[],
    agents: [
      {
        id: "antigravity",
        registered: true,
        pubkey: "6TcyBfPdBt1kjsvDZLzmBFnuMaLWiTaAt4RjUr9VA5YD",
        key_tail: AGENT_KEY_TAILS.antigravity,
        revoked: false,
        alive: true,
        alive_keyed: true,
        mcp_registered: true,
        mcp_keyed: true,
      },
      {
        id: "claude-code",
        registered: true,
        pubkey: "claude-code-demo",
        key_tail: AGENT_KEY_TAILS["claude-code"],
        revoked: false,
        alive: true,
        alive_keyed: false,
        mcp_registered: true,
        mcp_keyed: false,
      },
      {
        id: "codex",
        registered: false,
        pubkey: "",
        key_tail: "",
        revoked: false,
        alive: false,
        alive_keyed: false,
        mcp_registered: false,
        mcp_keyed: false,
      },
    ] as AgentReg[],
    networks: new Map([
      [103, createNetwork(true)],
      [101, createNetwork(false)],
    ]),
    password: DEMO_PASSWORD,
    locked: false,
    unlocked: false,
    unlockedAt: 0,
    unlockedIdleSecs: 0,
    bizPrivacy: { mode: "sha256" as "sha256" | "x25519", pubkey: "" },
    theme: "light",
    menubar: true,
    autostart: false,
    pending: null as PaymentRequest | null,
    domain: "busan-port.example",
    company: "부산항 운영팀",
  };
}
export const state = createModel();
export const network = () => state.networks.get(state.settings.chain_id)!;
export const wallet = () => network().wallets[state.active];
export const address = () => state.accounts[state.active].address;
export function addAccount() {
  const index = state.accounts.length;
  const addr = randomAddr();
  state.accounts.push({ index, address: addr, label: "" });
  for (const net of state.networks.values()) net.wallets.push(accountData(false));
  state.active = index;
}
export const spent = (rows = wallet().history, since = today()) =>
  rows.reduce((sum, row) => (row.status === "settled" && row.ts >= since ? sum + amount(row.amount) : sum), 0n);
export const chainSpent = (since = todayUtc()) =>
  network().wallets.reduce((sum, acc) => sum + spent(acc.history, since), 0n);
export function agentReg(id: string): AgentReg {
  const reg = state.agents.find((a) => a.id === id);
  if (!reg) throw new Error("알 수 없는 AI입니다.");
  return reg;
}
function ensureAgentIdentity(reg: AgentReg) {
  if (!reg.registered) {
    reg.registered = true;
    reg.pubkey = randomAddr();
    reg.key_tail = reg.revoked ? reg.pubkey.slice(-4) : AGENT_KEY_TAILS[reg.id];
  }
}
export function connectAgent(id: AgentId) {
  const reg = agentReg(id);
  ensureAgentIdentity(reg);
  Object.assign(reg, { alive: true, alive_keyed: true, mcp_registered: true, mcp_keyed: true });
}
export function prepareAgentKey(id: string) {
  const reg = agentReg(id);
  ensureAgentIdentity(reg);
  return reg.key_tail;
}
export function revokeAgentKey(id: string) {
  const reg = agentReg(id);
  reg.registered = false;
  reg.pubkey = "";
  reg.key_tail = "";
  reg.revoked = true;
  reg.alive_keyed = false;
  for (const net of state.networks.values()) {
    for (const acc of net.wallets) {
      const m = acc.mandates[reg.id];
      if (m) m.stale = true;
    }
  }
}
export function agentView(id: string): AgentView {
  const reg = state.agents.find((a) => a.id === id);
  if (!reg) throw new Error("등록된 AI를 확인해 주세요.");
  const all = wallet().history.filter((row) => row.agent === id);
  const m = wallet().mandates[reg.id];
  if (m) {
    const ids = new Set(wallet().mandateIds[reg.id]);
    const covered = all.filter((row) => row.mandate != null && ids.has(row.mandate));
    m.used = decimal(spent(covered, 0));
    m.used_today = decimal(spent(covered, todayUtc()));
    m.expired = m.expires_at > 0 && m.expires_at <= now();
  }
  return {
    id: reg.id,
    registered: reg.registered,
    key_tail: reg.key_tail,
    alive: reg.alive,
    alive_keyed: reg.alive_keyed,
    mandate: m,
    mandate_error: "",
    recent: all.slice(0, 5),
  };
}
export function requirePassword(value: unknown) {
  if (value !== state.password) throw new Error("체험용 암호를 확인해 주세요.");
}

export function requireIdleWallet() {
  if (state.pending) throw new Error("대기 중인 결제를 먼저 승인하거나 거절해 주세요.");
}
