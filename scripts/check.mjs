#!/usr/bin/env node
// 저장소 전체 검사 한 줄 — `npm run check` (macOS · Windows 공용).
//
// 디자인 규칙(글자 3단계 · 색 2가지) → 타입(tsc) → 공유 크레이트(clippy · test) →
// MCP 크레이트(clippy -D warnings · test) → 사이드카 → 앱 크레이트(clippy · test) →
// budu-port 단위 테스트 → 웹 검증 페이지 테스트

import { spawnSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
process.chdir(root);

const step = (msg) => console.log(`\n\x1b[1m▸ ${msg}\x1b[0m`);

function run(cmd, args, opts = {}) {
  const res = spawnSync(cmd, args, { stdio: "inherit", ...opts });
  if (res.error) {
    console.error(`실행 실패 (${cmd}): ${res.error.message}`);
    process.exit(1);
  }
  if (res.status !== 0) {
    process.exit(res.status ?? 1);
  }
}

function collectFiles(dir, out = []) {
  for (const name of readdirSync(dir)) {
    const full = path.join(dir, name);
    const st = statSync(full);
    if (st.isDirectory()) {
      collectFiles(full, out);
    } else if (st.isFile()) {
      out.push(full);
    }
  }
  return out;
}

function checkDesignRules() {
  step("디자인 규칙: 글자 크기 3단계 · 색 2가지");
  const badSizeRe = /text-\[[0-9.]+(?:px|rem|em)\]|font-size/;
  const badColorRe =
    /\b(text|bg|border|ring|fill|stroke|from|via|to|outline|decoration|caret|divide|accent|shadow)-(red|orange|amber|yellow|lime|green|emerald|teal|cyan|sky|blue|indigo|violet|purple|fuchsia|pink|rose)-[0-9]/;

  const badSize = [];
  const badColor = [];
  for (const file of collectFiles(path.join(root, "src"))) {
    const rel = path.relative(root, file).replaceAll(path.sep, "/");
    const lines = readFileSync(file, "utf8").split(/\r?\n/);
    const checkSize = rel.endsWith(".tsx") || rel.endsWith(".ts");
    for (let i = 0; i < lines.length; i++) {
      const line = lines[i];
      if (checkSize && badSizeRe.test(line)) {
        badSize.push(`${rel}:${i + 1}:${line}`);
      }
      if (badColorRe.test(line)) {
        badColor.push(`${rel}:${i + 1}:${line}`);
      }
    }
  }
  if (badSize.length > 0 || badColor.length > 0) {
    if (badSize.length > 0) {
      console.log(`글자 크기를 직접 썼어요 — text-sm/md/lg 를 쓰세요:\n${badSize.join("\n")}`);
    }
    if (badColor.length > 0) {
      console.log(
        `팔레트 색을 직접 썼어요 — var(--color-ok) / var(--color-danger) / 회색을 쓰세요:\n${badColor.join("\n")}`,
      );
    }
    process.exit(1);
  }
}

function getHostTriple() {
  const res = spawnSync("rustc", ["-vV"], { encoding: "utf8" });
  if (res.error || res.status !== 0) {
    console.error("rustc 로 호스트 타깃을 알아내지 못했다");
    process.exit(1);
  }
  const m = res.stdout.match(/^host:\s*(\S+)/m);
  if (!m) {
    console.error("rustc -vV 에 host 줄이 없다");
    process.exit(1);
  }
  return m[1];
}

checkDesignRules();

step("tsc");
const localTsc = path.join(root, "node_modules", "typescript", "bin", "tsc");
if (existsSync(localTsc)) {
  run(process.execPath, [localTsc, "--noEmit"]);
} else {
  run("npx", ["tsc", "--noEmit"], { shell: process.platform === "win32" });
}

step("budu-shared: clippy · test");
const sharedDir = path.join(root, "packages", "budu-shared");
run("cargo", ["clippy", "--all-targets", "--quiet", "--", "-D", "warnings"], { cwd: sharedDir });
run("cargo", ["test", "--quiet"], { cwd: sharedDir });

step("budu-mcp: clippy · test");
const mcpDir = path.join(root, "packages", "budu-mcp");
run("cargo", ["clippy", "--all-targets", "--quiet", "--", "-D", "warnings"], { cwd: mcpDir });
run("cargo", ["test", "--quiet"], { cwd: mcpDir });

function isFile(p) {
  try {
    return statSync(p).isFile();
  } catch {
    return false;
  }
}

const host = getHostTriple();
const sidecarExt = host.includes("-windows-") ? ".exe" : "";
const sidecarPath = path.join(root, "src-tauri", "binaries", `budu-mcp-${host}${sidecarExt}`);
if (!isFile(sidecarPath)) {
  step("사이드카 (없어서 만든다)");
  run(process.execPath, [path.join(root, "scripts", "build-sidecars.mjs")]);
}

step("src-tauri: clippy · test");
const tauriDir = path.join(root, "src-tauri");
run("cargo", ["clippy", "--all-targets", "--quiet", "--", "-D", "warnings"], { cwd: tauriDir });
run("cargo", ["test", "--quiet"], { cwd: tauriDir });

const portDir = path.join(root, "packages", "budu-port");
if (existsSync(path.join(portDir, "node_modules"))) {
  step("budu-port: test");
  run(process.execPath, [path.join("tests", "test-parse.mjs")], { cwd: portDir });
  run(process.execPath, [path.join("tests", "test-ledger.mjs")], { cwd: portDir });
} else if (process.env.BUDU_CHECK_STRICT === "1") {
  console.error("budu-port: node_modules 없음 — 릴리스 검사에서는 건너뛸 수 없습니다 (cd packages/budu-port && npm ci)");
  process.exit(1);
} else {
  step("budu-port: node_modules 없음 — 건너뜀 (cd packages/budu-port && npm ci)");
}

step("웹 검증 페이지: test");
run(process.execPath, [path.join("docs", "test", "verify.test.mjs")]);

console.log("\n\x1b[32m✓ 전부 통과\x1b[0m");
