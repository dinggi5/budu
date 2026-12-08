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

// Public references from docs/DEVNET-PROOF.md. Opening the verifier replays
// the published devnet example. No request here creates a chain transaction.
export const PROOF_TX = "7sBRWTYekFK9H3gLKpbZvnE4DMko3nSwuyJs2SQXigSo6fFUwGCxjZvXcDx8o4xKiibn7NVSYnxXFbntYSpgffs";
export const OWNER = "7cPEkoicB4Ads1PqZzJ9xUWnJZczUPC6JqNrsNcECoP1";
export const SELLER = "Fu3EW25qJEQPpmCt97UqjBuEYdkkkfmxqVN8RXJxq6ei";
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
export const verifierUrl = () => new URL("../#tx=" + PROOF_TX + "&net=devnet", location.href).href;

export const vaultConfig: VaultConfig = {
  multisig: "GaPH3eSthHPPdZ55btQdq9nWHirM2Q54oXGnhWVQqwuX",
  spending_limit: "EJVckJ7KQbwbWmVfB1xjUCQ1qvkESbf324SYHE3wFrUq",
  vault: "BYkkY28iBHgR1uPkEexWaytn9y8o2uq3CrW1ecz2gaN4",
  label: "부산항 운영 금고",
  chain_id: 103,
  vault_index: 0,
};

export function mandate(budget: string, daily: string, sellers: string[], days: number): MandateView {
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
    note: { signer: OWNER, message: "브라우저 체험용 위임장", sig: "" },
  };
}

function accountData(seeded: boolean) {
  const antigravity = mandate("5", "2", [SELLER], 30);
  const claude = mandate("3", "1", [SELLER], 14);
  const agents: AgentView[] = (["antigravity", "claude-code", "codex"] as AgentId[]).map((id) => ({
    id,
    registered: id !== "codex",
    alive: id !== "codex",
    alive_keyed: id !== "codex",
    key_tail: id === "antigravity" ? "x7G2" : id === "claude-code" ? "fM8r" : "",
    mandate_error: "",
    recent: [],
    mandate: seeded ? (id === "antigravity" ? antigravity : id === "claude-code" ? claude : null) : null,
  }));
  const history: HistoryEntry[] = [];
  if (seeded) {
    for (const [i, path] of ["wave", "tide", "congestion", "carbon"].entries()) {
      const agent = agents[i === 3 ? 1 : 0];
      const ts = Math.max(today(), now() - (i + 1) * 180);
      if (agent.mandate) agent.mandate.issued_at = Math.min(agent.mandate.issued_at, ts);
      history.push({
        id: `seed-${i}`,
        ts,
        to: SELLER,
        token: "USDC",
        amount: ["0.01", "0.05", "0.04", "0.02"][i],
        job: i === 3 ? "부산항 탄소 배출 보고서" : PROJECT,
        resource: PORT + "/" + path,
        agent: agent.id,
        mandate: agent.mandate?.id,
        status: "settled",
        detail: `demo-seed-${i}`,
        delivered: true,
      });
    }
  }
  const savings = history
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
    agents,
    usdc: seeded ? 24880000n : 0n,
    sol: seeded ? 850000000n : 0n,
    sends: [] as Send[],
    vault: seeded ? ({ ...vaultConfig } as VaultConfig) : null,
    topups,
  };
}

export function randomAddr() {
  const alphabet = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
  const bytes = crypto.getRandomValues(new Uint8Array(32));
  let n = 0n;
  for (const b of bytes) n = (n << 8n) | BigInt(b);
  let out = "";
  while (n > 0n) {
    out = alphabet[Number(n % 58n)] + out;
    n /= 58n;
  }
  for (const b of bytes) {
    if (b === 0) out = "1" + out;
    else break;
  }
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
    networks: new Map([
      [103, createNetwork(true)],
      [101, createNetwork(false)],
    ]),
    password: DEMO_PASSWORD,
    locked: false,
    unlocked: false,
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
export function agentView(id: string) {
  const agent = wallet().agents.find((a) => a.id === id);
  if (!agent) throw new Error("등록된 AI를 확인해 주세요.");
  const recent = wallet().history.filter((row) => row.agent === id);
  const m = agent.mandate;
  if (m) {
    const covered = recent.filter((row) => row.mandate === m.id);
    m.used = decimal(spent(covered, 0));
    m.used_today = decimal(spent(covered));
    m.expired = m.expires_at > 0 && m.expires_at <= now();
  }
  return { ...agent, recent };
}
export function requirePassword(value: unknown) {
  if (value !== state.password) throw new Error("체험용 암호를 확인해 주세요.");
}

export function requireIdleWallet() {
  if (state.pending) throw new Error("대기 중인 결제를 먼저 승인하거나 거절해 주세요.");
}
