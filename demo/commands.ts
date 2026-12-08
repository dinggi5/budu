import type { Settings } from "@/lib/types";
import { SOL_ADDR_RE, unitsToDecimal } from "@/lib/vault";
import { version } from "../package.json";
import { applyTheme } from "./bridge";
import {
  network,
  addAccount,
  address,
  agentView,
  amount,
  decimal,
  mandate,
  now,
  requireIdleWallet,
  requirePassword,
  spent,
  state,
  verifierUrl,
  vaultConfig,
  wallet,
} from "./model";
import { checkSimilarAddress, exportReceipt, saveSettings, send, sendableTokens, sendQuote, sendRules, topup, vaultView, type Args } from "./operations";
import { approve, pendingRequest, reject, room, simulateSend, simulateVaultTopup, simulateX402 } from "./payments";

const walletStatus = () => ({
  state: "encrypted",
  address: address(),
  active: state.active,
  accounts: state.accounts,
  backed_up: true,
});

function connectStatus() {
  const registered = (id: string) => agentView(id).registered;
  return {
    cli_path: "claude",
    cli_registered: registered("claude-code"),
    cli_registered_other: false,
    cli_keyed: registered("claude-code"),
    codex_path: "codex",
    codex_registered: registered("codex"),
    codex_registered_other: false,
    codex_keyed: registered("codex"),
    ag_installed: true,
    ag_registered: registered("antigravity"),
    ag_registered_other: false,
    ag_keyed: registered("antigravity"),
    mcp_path: "/Applications/Budu.app/Contents/MacOS/budu-mcp",
    temp_location: false,
    app_version: version,
    installed_version_mismatch: null,
  };
}
function identity() {
  return {
    name: state.company,
    domain: state.domain,
    wallet: address(),
    other: false,
    url: state.domain ? `https://${state.domain}/.well-known/budu.json` : "",
    json: JSON.stringify({ name: state.company, wallets: [address()] }, null, 2),
  };
}
function changeAgent(id: string, registered: boolean) {
  const agent = wallet().agents.find((row) => row.id === id);
  if (!agent) throw new Error("알 수 없는 AI입니다.");
  Object.assign(agent, { registered, alive: registered, alive_keyed: registered, key_tail: registered ? "x7G2" : "" });
  if (agent.mandate && !registered) agent.mandate.stale = true;
}

// Mirror IPC's snapshot semantics. React never holds a mutable simulator record.
export async function invoke<T>(command: string, args: Args = {}): Promise<T> {
  return structuredClone(dispatch(command, args)) as T;
}
function dispatch(cmd: string, a: Args): unknown {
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
    case "get_today_spend":
      return { usdc: decimal(spent()) };
    case "get_history":
      return w.history.slice(0, Number(a.limit));
    case "get_savings":
      return w.savings.filter((r) => r.ts >= Number(a.since));
    case "get_pending_request":
      return pendingRequest();
    case "get_request_agent":
      return {
        state: "registered",
        id: "claude-code",
        key_tail: agentView("claude-code").key_tail,
        mandate: agentView("claude-code").mandate?.id ?? "",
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
      const req = pendingRequest();
      const job = net.job;
      const allowed =
        req &&
        ((job?.from === address() &&
          job.job === req.job &&
          job.agent_key === req.agent?.pubkey &&
          job.seller_addrs.includes(req.to) &&
          amount(job.left) >= amount(req.amount)) ||
          (state.unlocked &&
            amount(state.settings.auto_approve_usdc) >= amount(req.amount) &&
            (!state.settings.auto_trusted_only || net.trusted.includes(req.to))));
      if (!allowed) throw "NEEDS_PASSWORD";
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
      return { mode: "sha256", pubkey: "" };
    case "set_biz_privacy":
      return { mode: str("mode") === "x25519" ? "x25519" : "sha256", pubkey: str("pubkey") };
    case "generate_biz_keypair":
      return {
        pubkey: "budu-x25519-pub:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
        seckey: "budu-x25519-sec:BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB",
      };
    case "export_job_receipt":
      return exportReceipt(str("job"));
    case "get_job_names":
      return Object.fromEntries(net.names);
    case "rename_job":
      net.names.set(str("job"), str("name"));
      return Object.fromEntries(net.names);
    case "job_status":
      return net.job;
    case "end_job":
      net.ended = net.job;
      net.job = null;
      return;
    case "can_resume_job":
      return Boolean(net.ended);
    case "resume_job":
      net.job = net.ended;
      net.ended = null;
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
    case "session_status":
      return {
        unlocked: state.unlocked,
        remaining_secs: state.unlocked ? Number(state.settings.auto_lock_mins) * 60 : 0,
        auto_limit: state.settings.auto_approve_usdc,
      };
    case "unlock_session":
      requirePassword(a.password);
      state.unlocked = true;
      return;
    case "lock_session":
      state.unlocked = false;
      net.job = net.ended = null;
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
      return w.agents.map((row) => agentView(row.id));
    case "get_agent_status":
      return { connected: w.agents.some((row) => row.alive), client: w.agents.find((row) => row.alive)?.id ?? "" };
    case "connect_codex":
      return changeAgent("codex", true);
    case "connect_antigravity":
      return changeAgent("antigravity", true);
    case "connect_claude_code":
      return changeAgent("claude-code", true);
    case "prepare_agent_key":
      return changeAgent(str("id"), true);
    case "revoke_agent_key":
      return changeAgent(str("id"), false);
    case "set_mandate":
    case "end_mandate": {
      requirePassword(a.password);
      const agent = w.agents.find((row) => row.id === a.agent);
      if (!agent?.registered) throw new Error("먼저 AI를 연결해 주세요.");
      if (cmd === "end_mandate") {
        agent.mandate = null;
        return;
      }
      const sellers = a.sellers as string[];
      if (!sellers.every((s) => SOL_ADDR_RE.test(s))) throw new Error("판매자 주소를 확인해 주세요.");
      agent.mandate = mandate(
        decimal(amount(str("budget") || "0")),
        decimal(amount(str("daily") || "0")),
        sellers,
        Number(a.expiresDays),
      );
      return;
    }
    case "get_identity":
      return identity();
    case "set_identity":
      state.company = str("name");
      state.domain = str("domain");
      return identity();
    case "check_identity":
      return { state: "missing", name: state.company };
    case "get_trusted_addrs":
      return { chain_id: state.settings.chain_id, addrs: net.trusted };
    case "add_trusted_addr":
      if (!SOL_ADDR_RE.test(str("to"))) throw new Error("주소를 확인해 주세요.");
      if (!net.trusted.includes(str("to"))) net.trusted.push(str("to"));
      return;
    case "remove_trusted_addr":
      net.trusted = net.trusted.filter((to) => to !== a.to);
      return;
    case "is_trusted_addr":
      return net.trusted.includes(str("to"));
    case "get_vault_config":
      return net.vault;
    case "has_any_vault":
      return Array.from(state.networks.values()).some((n) => Boolean(n.vault));
    case "get_vault_status":
      return net.vault ? vaultView() : null;
    case "get_vault_topups":
      return net.topups;
    case "rename_vault":
      if (net.vault) net.vault.label = str("label");
      return net.vault;
    case "disconnect_vault":
      net.vault = null;
      return;
    case "discover_vault_spending_limits":
      return state.settings.chain_id === 103 && a.multisig === vaultConfig.multisig
        ? [{ ...vaultConfig, address: vaultConfig.spending_limit, limit_usdc: decimal(net.vaultLimit), remaining_usdc: decimal(net.vaultLeft), period: "day", member_authorized: true, destination_allowed: true, mint_matches_usdc: true }]
        : [];
    case "connect_vault":
      if (
        state.settings.chain_id !== 103 ||
        a.multisig !== vaultConfig.multisig ||
        a.spendingLimit !== vaultConfig.spending_limit
      )
        throw new Error("체험용 금고 주소를 확인해 주세요.");
      net.vault = { ...vaultConfig, label: str("label") || vaultConfig.label };
      return vaultView();
    case "create_devnet_vault": {
      requirePassword(a.password);
      const limit = amount(str("dailyLimitUsdc"));
      net.vault = { ...vaultConfig, label: str("label") || vaultConfig.label };
      net.vaultLimit = net.vaultLeft = limit;
      net.vaultBalance = 0n;
      net.topups = [];
      return { config: net.vault, view: vaultView(), signature: "demo-" + crypto.randomUUID(), status: "confirmed" };
    }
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
      return Array.from({ length: 12 }, (_, i) => "demo-" + String(i + 1).padStart(2, "0"));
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
