import type { Settings } from "@/lib/types";
import { SOL_ADDR_RE, unitsToDecimal } from "@/lib/vault";
import { version } from "../package.json";
import { applyTheme } from "./bridge";
import {
  network, addAccount, address, agentReg, agentView, amount, chainSpent, connectAgent, decimal,
  mandate, now, prepareAgentKey, requireIdleWallet, requirePassword, revokeAgentKey, state, verifierUrl, wallet,
} from "./model";
import {
  checkSimilarAddress, connectVault, createDevnetVault, discoverVaultLimits, exportReceipt,
  requireVaultScope, saveSettings, send, sendableTokens, sendQuote, sendRules, sessionRemaining,
  syncJobIdle, topup, vaultView, type Args,
} from "./operations";
import { generateDemoX25519, hasRecentSame, setDemoBizPrivacy } from "./privacy";
import { dispatchDirectoryCommand } from "./directory";
import { dispatchTradeCommand } from "./trade";
import { approve, pendingRequest, reject, room, simulateSend, simulateVaultTopup, simulateX402 } from "./payments";

const walletStatus = () => ({
  state: "encrypted",
  address: address(),
  active: state.active,
  accounts: state.accounts,
  backed_up: true,
});

// 브라우저 체험용 복구 시드 이스터에그 — 이육사 〈청포도〉(1939, 저작권 만료) 3연 (실제 BIP-39 시드 아님).
const DEMO_MNEMONIC = [
  "하늘", "밑", "푸른", "바다가", "가슴을", "열고",
  "흰", "돛 단", "배가", "곱게", "밀려서", "오면",
] as const;

function connectStatus() {
  const ag = agentReg("antigravity");
  const cli = agentReg("claude-code");
  const codex = agentReg("codex");
  return {
    cli_path: "claude",
    cli_registered: cli.mcp_registered,
    cli_registered_other: false,
    cli_keyed: cli.mcp_registered && cli.mcp_keyed,
    codex_path: "codex",
    codex_registered: codex.mcp_registered,
    codex_registered_other: false,
    codex_keyed: codex.mcp_registered && codex.mcp_keyed,
    ag_installed: true,
    ag_registered: ag.mcp_registered,
    ag_registered_other: false,
    ag_keyed: ag.mcp_registered && ag.mcp_keyed,
    mcp_path: "/Applications/Budu.app/Contents/MacOS/budu-mcp",
    temp_location: false,
    app_version: version,
    installed_version_mismatch: null,
  };
}

// Mirror IPC's snapshot semantics. React never holds a mutable simulator record.
export async function invoke<T>(command: string, args: Args = {}): Promise<T> {
  if (command === "generate_biz_keypair") return structuredClone(await generateDemoX25519()) as T;
  return structuredClone(dispatch(command, args)) as T;
}
function dispatch(cmd: string, a: Args): unknown {
  const dirRes = dispatchDirectoryCommand(cmd, a);
  if (dirRes.handled) return dirRes.value;
  const tradeRes = dispatchTradeCommand(cmd, a);
  if (tradeRes.handled) return tradeRes.value;
  const str = (key: string) => String(a[key] ?? "");
  const w = wallet();
  const net = network();
  switch (cmd) {
    case "create_wallet":
    case "import_wallet":
      throw new Error("체험용 지갑이 이미 열려 있습니다.");
    case "get_wallet_status":
      return walletStatus();
    case "get_balances":
      return {
        usdc: decimal(w.usdc),
        sol: unitsToDecimal(w.sol, 9),
        network: state.settings.chain_id === 103 ? "devnet" : "mainnet-beta",
        address: address(),
      };
    case "demo_faucet": {
      const target = str("address").trim();
      if (target && net.vaultBalances.has(target)) {
        net.vaultBalances.set(target, (net.vaultBalances.get(target) ?? 0n) + 10_000_000n);
      } else {
        w.usdc += 10_000_000n;
      }
      return;
    }
    case "get_today_spend":
      return { usdc: decimal(chainSpent()) };
    case "get_history":
      return w.history.slice(0, Number(a.limit));
    case "get_savings":
      return w.savings.filter((r) => r.ts >= Number(a.since));
    case "get_pending_request":
      return pendingRequest();
    case "get_request_agent":
      return {
        state: "registered",
        id: "antigravity",
        key_tail: agentView("antigravity").key_tail,
        mandate: agentView("antigravity").mandate?.id ?? "",
      };
    case "limit_room":
      return room(str("amount"));
    case "payment_risks":
      return [];
    case "recent_same_payment_secs": {
      const last = w.history.find(
        (r) => r.status === "settled" && r.to === a.to && r.amount === a.amount && now() - r.ts < 600,
      );
      return last ? now() - last.ts : null;
    }
    case "auto_approve_payment": {
      sessionRemaining();
      const req = pendingRequest();
      const job = net.job;
      const jobOk = Boolean(
        req &&
          job?.from === address() &&
          job.job === req.job &&
          job.agent_key === req.agent?.pubkey &&
          job.seller_addrs.includes(req.to) &&
          amount(job.left) >= amount(req.amount) &&
          !hasRecentSame(req, true),
      );
      const sessionOk = Boolean(
        req &&
          state.unlocked &&
          !hasRecentSame(req, false) &&
          amount(state.settings.auto_approve_usdc) >= amount(req.amount) &&
          (!state.settings.auto_trusted_only || net.trusted.includes(req.to)),
      );
      if (!jobOk && !sessionOk) throw "NEEDS_PASSWORD";
      if (state.unlocked) state.unlockedAt = now();
      if (jobOk) net.jobUpdatedAt = now();
      return approve(str("id"));
    }
    case "approve_payment":
      requirePassword(a.password);
      return approve(str("id"), str("jobBudget"));
    case "reject_payment":
      return reject(str("id"), str("reason"));
    case "verify_link":
      return verifierUrl();
    case "get_biz_privacy":
      return state.bizPrivacy;
    case "set_biz_privacy":
      return setDemoBizPrivacy(str("mode"), str("pubkey"));
    case "export_job_receipt":
      return exportReceipt(str("job"));
    case "job_status":
      syncJobIdle();
      return net.job;
    case "end_job":
      net.ended = net.job;
      net.job = null;
      net.jobIdleSecs = 0;
      return;
    case "can_resume_job":
      return Boolean(net.ended);
    case "resume_job":
      net.job = net.ended;
      net.ended = null;
      if (net.job) {
        net.jobUpdatedAt = now();
        net.jobIdleSecs = Math.max(0, Number(state.settings.auto_lock_mins) * 60);
        net.job.secs_left = net.jobIdleSecs;
      }
      return Boolean(net.job);
    case "is_locked":
      return state.locked;
    case "set_locked":
      state.locked = Boolean(a.locked);
      if (state.locked) {
        net.job = net.ended = null;
        state.unlocked = false;
      }
      return;
    case "session_status": {
      const remaining_secs = sessionRemaining();
      return {
        unlocked: state.unlocked,
        remaining_secs,
        auto_limit: state.settings.auto_approve_usdc,
      };
    }
    case "unlock_session":
      requirePassword(a.password);
      state.unlocked = true;
      state.unlockedAt = now();
      state.unlockedIdleSecs = Math.max(0, Number(state.settings.auto_lock_mins) * 60);
      return;
    case "lock_session":
      state.unlocked = false;
      state.unlockedIdleSecs = 0;
      net.job = net.ended = null;
      net.jobIdleSecs = 0;
      return;
    case "get_settings":
      return state.settings;
    case "save_settings_edit":
      return saveSettings(a.form as Settings);
    case "set_hide_balances":
      state.settings.hide_balances = Boolean(a.on);
      return;
    case "enable_business_mode":
      state.settings.business_mode = true;
      return;
    case "switch_chain":
      return saveSettings({ ...state.settings, chain_id: Number(a.chainId), rpc_url: str("rpcUrl") });
    case "get_lang":
      return new URLSearchParams(location.search).get("lang") ?? localStorage.getItem("budu.lang") ?? "ko";
    case "set_lang":
      localStorage.setItem("budu.lang", str("lang"));
      return;
    case "get_theme":
      return state.theme;
    case "set_theme":
      state.theme = str("theme");
      return applyTheme(state.theme);
    case "get_menubar":
      return state.menubar;
    case "set_menubar":
      state.menubar = Boolean(a.on);
      return;
    case "get_autostart":
      return state.autostart;
    case "set_autostart":
      state.autostart = Boolean(a.enabled);
      return;
    case "get_auto_check_update":
      return true;
    case "set_auto_check_update":
      return;
    case "check_for_update":
      return { available: false, current_version: version, version: null, notes: null, date: null };
    case "install_update":
      throw new Error("웹 체험판에서는 앱 업데이트를 설치할 수 없습니다.");
    case "seal_check":
      return { state: "ok", changes: [] };
    case "change_password":
      requirePassword(a.currentPassword);
      state.password = str("newPassword");
      return;
    case "get_connect_status":
      return connectStatus();
    case "get_agents":
      return state.agents.map((row) => agentView(row.id));
    case "get_agent_status":
      return { connected: state.agents.some((row) => row.alive), client: state.agents.find((row) => row.alive)?.id ?? "" };
    case "connect_codex":
      return connectAgent("codex");
    case "connect_antigravity":
      return connectAgent("antigravity");
    case "connect_claude_code":
      return connectAgent("claude-code");
    case "prepare_agent_key":
      return prepareAgentKey(str("id"));
    case "revoke_agent_key":
      return revokeAgentKey(str("id"));
    case "set_mandate":
    case "end_mandate": {
      requirePassword(a.password);
      const reg = state.agents.find((row) => row.id === a.agent);
      if (!reg?.registered) throw new Error("먼저 AI를 연결해 주세요.");
      if (cmd === "end_mandate") {
        w.mandates[reg.id] = null;
        w.mandateIds[reg.id] = [];
        return;
      }
      const sellers = a.sellers as string[];
      if (!sellers.every((s) => SOL_ADDR_RE.test(s))) throw new Error("판매자 주소를 확인해 주세요.");
      const next = mandate(
        decimal(amount(str("budget") || "0")),
        decimal(amount(str("daily") || "0")),
        sellers,
        Number(a.expiresDays),
        address(),
      );
      const prev = w.mandates[reg.id];
      if (a.preserveExpiresAt !== undefined && a.preserveExpiresAt !== null) {
        if (typeof a.preserveExpiresAt !== "number" || !prev || prev.expires_at !== a.preserveExpiresAt) {
          throw new Error("기존 AI 예산이 바뀌었거나 끝났습니다. 화면을 새로 고쳐 다시 시도해 주세요.");
        }
        next.expires_at = a.preserveExpiresAt;
      }
      w.mandateIds[reg.id] = prev ? [...w.mandateIds[reg.id], next.id] : [next.id];
      w.mandates[reg.id] = next;
      return;
    }
    case "get_vault_config":
      if (a.expectedWallet && String(a.expectedWallet).trim() !== address()) return null;
      return w.vault;
    case "has_any_vault":
      return Array.from(state.networks.values()).some((n) => n.wallets.some((acc) => Boolean(acc.vault)));
    case "get_vault_status":
      return w.vault ? vaultView() : null;
    case "get_vault_topups":
      return w.topups;
    case "rename_vault":
      requireVaultScope(a);
      if (!w.vault) throw new Error("연결된 회사 금고가 없습니다");
      w.vault.label = str("label");
      return w.vault;
    case "disconnect_vault":
      requireVaultScope(a);
      w.vault = null;
      return;
    case "discover_vault_spending_limits":
      return discoverVaultLimits(a);
    case "connect_vault":
      return connectVault(a);
    case "create_devnet_vault":
      return createDevnetVault(a);
    case "topup_from_vault":
      return topup(a);
    case "simulate_x402_payment":
      return simulateX402();
    case "simulate_vault_topup":
      return simulateVaultTopup(str("amount"));
    case "simulate_send":
      return simulateSend(str("token"), str("amount"));
    case "send_rules":
      return sendRules;
    case "get_sends":
      return w.sends;
    case "has_unresolved_sends":
      return w.sends.some((r) => r.status === "sending" || r.status === "unknown");
    case "usdc_send_quote":
    case "token_send_quote":
      return sendQuote;
    case "get_sendable_tokens":
      return sendableTokens();
    case "send_funds":
      return send(a);
    case "get_custom_tokens":
      return net.tokens;
    case "get_token_balances":
      return net.tokens.map((token) => ({ ...token, raw: "0", balance: "0" }));
    case "add_custom_token":
      if (!SOL_ADDR_RE.test(str("mint"))) throw new Error("민트 주소를 확인해 주세요.");
      if (!net.tokens.some((t) => t.mint === a.mint))
        net.tokens.push({
          mint: str("mint"),
          symbol: str("symbol") || "SPL",
          name: str("name") || "SPL Token",
          decimals: 6,
          program: "spl-token",
        });
      return net.tokens;
    case "remove_custom_token":
      net.tokens = net.tokens.filter((t) => t.mint !== a.mint);
      return net.tokens;
    case "rename_account":
      state.accounts[Number(a.index)].label = str("label");
      return walletStatus();
    case "switch_account":
      requireIdleWallet();
      state.active = Number(a.index);
      net.job = net.ended = null;
      return walletStatus();
    case "add_account":
      requireIdleWallet();
      requirePassword(a.password);
      addAccount();
      net.job = net.ended = null;
      return walletStatus();
    case "reveal_mnemonic":
      requirePassword(a.password);
      return [...DEMO_MNEMONIC];
    case "check_similar_address":
      return checkSimilarAddress(a.address);
    case "settings_file_broken":
    case "take_chain_updates":
    case "check_sends":
    case "check_vault_topups":
      return false;
    case "apply_x402_settlements":
      return 0;
    case "raise_main_window":
    case "release_main_window":
    case "hide_main_window":
    case "quit_app":
    case "open_app_window":
    case "show_approval":
    case "seal_accept":
    case "seal_adopt":
    case "seal_revert":
    case "mark_backed_up":
      return;
    default:
      throw new Error("지원하지 않는 체험 명령: " + cmd);
  }
}
