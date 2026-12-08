#!/usr/bin/env node
// budu-mcp 크레이트의 바이너리를 Tauri 사이드카(externalBin) 위치에 배치한다(macOS · Windows 공용).
//
//   node scripts/build-sidecars.mjs                     호스트 아키텍처만
//   node scripts/build-sidecars.mjs aarch64-apple-darwin x86_64-apple-darwin
//                                                       유니버설 빌드용 (여러 타깃)
//
// Tauri v2 externalBin 규칙:
//   - Unix:    src-tauri/binaries/budu-mcp-<타깃트리플>
//   - Windows: src-tauri/binaries/budu-mcp-<타깃트리플>.exe

import { spawnSync } from "node:child_process";
import {
  chmodSync,
  copyFileSync,
  existsSync,
  mkdirSync,
  readdirSync,
  rmSync,
  statSync,
  utimesSync,
} from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
process.chdir(root);

const ok = (msg) => console.log(`  \x1b[32m✓\x1b[0m ${msg}`);
const info = (msg) => console.log(`  ${msg}`);
const die = (msg) => {
  console.error(`\x1b[31m✗ ${msg}\x1b[0m`);
  process.exit(1);
};

const OUT_DIR = path.join("src-tauri", "binaries");
// cargo = cargo 가 만드는 바이너리 이름, bundle = 번들에 들어갈 이름.
const BINS = [{ cargo: "budu-mcp", bundle: "budu-mcp" }];

function getHostTriple() {
  const res = spawnSync("rustc", ["-vV"], { encoding: "utf8" });
  if (res.error || res.status !== 0) {
    die("rustc 로 호스트 타깃을 알아내지 못했다");
  }
  const m = res.stdout.match(/^host:\s*(\S+)/m);
  if (!m) {
    die("rustc -vV 에 host 줄이 없다");
  }
  return m[1];
}

function exeExt(target) {
  return target.includes("-windows-") ? ".exe" : "";
}

function walkNewestMtime(entry) {
  if (!existsSync(entry)) return 0;
  const st = statSync(entry);
  if (st.isFile()) return st.mtimeMs;
  if (!st.isDirectory()) return 0;
  let newest = 0;
  for (const child of readdirSync(entry)) {
    const m = walkNewestMtime(path.join(entry, child));
    if (m > newest) newest = m;
  }
  return newest;
}

function humanSize(bytes) {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)}M`;
  if (bytes >= 1024) return `${Math.round(bytes / 1024)}K`;
  return `${bytes}B`;
}

const hostTriple = getHostTriple();
const targets = process.argv.slice(2);
if (targets.length === 0) {
  targets.push(hostTriple);
}

// 소스·공유 크레이트·빌드 스크립트 중 가장 최근 수정 시각.
const watched = [
  path.join("packages", "budu-mcp", "src"),
  path.join("packages", "budu-shared", "src"),
  path.join("packages", "budu-shared", "Cargo.toml"),
  path.join("packages", "budu-mcp", "Cargo.toml"),
  path.join("packages", "budu-mcp", "Cargo.lock"),
  path.join("scripts", "build-sidecars.mjs"),
  path.join("scripts", "build-sidecars.sh"),
];
let srcNewestMs = 0;
for (const entry of watched) {
  const m = walkNewestMtime(entry);
  if (m > srcNewestMs) srcNewestMs = m;
}
if (srcNewestMs === 0) {
  die("budu-mcp 소스를 찾지 못했다 (리포 루트에서 도는 게 맞는지 확인)");
}

function isFile(p) {
  try {
    return statSync(p).isFile();
  } catch {
    return false;
  }
}

function needsBuild() {
  for (const t of targets) {
    const ext = exeExt(t);
    for (const bin of BINS) {
      const out = path.join(OUT_DIR, `${bin.bundle}-${t}${ext}`);
      if (!isFile(out) || statSync(out).mtimeMs <= srcNewestMs) {
        return true;
      }
    }
  }
  return false;
}

// STRICT(=release.sh) 에서는 자격증명이 실린 빌드 안에서 cargo 를 돌리지 않는다.
if (process.env.BUDU_SIDECARS_STRICT === "1") {
  if (needsBuild()) {
    die(
      "사이드카가 최신이 아닌데 STRICT 모드다.\n" +
        "  자격증명이 실린 빌드 안에서 cargo 를 돌리지 않으려고 막아 둔 것이다.\n" +
        "  release.sh 가 빌드 전에 부르는 곳에서 실패했을 가능성이 크다 — 위 로그를 확인할 것.",
    );
  }
  ok("사이드카 최신 (STRICT: 빌드 안 함)");
  process.exit(0);
}

if (!needsBuild()) {
  ok(`사이드카 최신 (${targets.join(" ")})`);
  process.exit(0);
}

mkdirSync(OUT_DIR, { recursive: true });
const rustupRes = spawnSync("rustup", ["target", "list", "--installed"], {
  encoding: "utf8",
});
const installedTargets =
  !rustupRes.error && rustupRes.status === 0
    ? rustupRes.stdout
        .split(/\r?\n/)
        .map((s) => s.trim())
        .filter(Boolean)
    : [];

function runCargoBuild(t, explicitTarget) {
  const args = [
    "build",
    "--release",
    "--locked",
    "--message-format=json-render-diagnostics",
    "--manifest-path",
    path.join("packages", "budu-mcp", "Cargo.toml"),
  ];
  let relDir = path.join("packages", "budu-mcp", "target", "release");
  if (explicitTarget) {
    args.push("--target", t);
    relDir = path.join("packages", "budu-mcp", "target", t, "release");
  }
  args.push("--bin", "budu-mcp");

  // stdout JSON 에서 Cargo 가 실제 산출한 executable 경로를 읽어 CARGO_TARGET_DIR·build.target-dir 에도 일치시킨다.
  const built = spawnSync("cargo", args, {
    stdio: ["inherit", "pipe", "inherit"],
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
  });
  if (built.error || built.status !== 0) {
    die(`cargo 빌드 실패 (${t})`);
  }

  const builtExes = new Map();
  for (const line of (built.stdout || "").split(/\r?\n/)) {
    if (!line.startsWith("{")) continue;
    try {
      const msg = JSON.parse(line);
      if (
        msg.reason === "compiler-artifact" &&
        msg.executable &&
        msg.target?.name &&
        Array.isArray(msg.target.kind) &&
        msg.target.kind.includes("bin")
      ) {
        builtExes.set(msg.target.name, msg.executable);
      }
    } catch {
      // 비-JSON 줄은 무시한다.
    }
  }
  return { builtExes, relDir };
}

for (const t of targets) {
  if (installedTargets.length > 0 && !installedTargets.includes(t)) {
    die(`타깃 ${t} 가 설치돼 있지 않다:  rustup target add ${t}`);
  }
  info(`빌드 ${t}`);
  const ext = exeExt(t);
  const envTarget = (process.env.CARGO_BUILD_TARGET || "").trim();
  const explicit = t !== hostTriple || (envTarget !== "" && envTarget !== t);
  let { builtExes, relDir } = runCargoBuild(t, explicit);

  // `.cargo/config.toml` 의 `build.target` 이 호스트와 다른 타깃을 가리켜 산출물이 딴 아키텍처로
  // 나갔다면(target/<다른트리플>/release), 요청 타깃을 명시해 다시 빌드한다.
  if (!explicit) {
    const sample = builtExes.get(BINS[0].cargo);
    if (sample) {
      const parentOfRelease = path.basename(path.dirname(path.dirname(sample)));
      if (parentOfRelease !== "target" && parentOfRelease !== t && parentOfRelease.includes("-")) {
        info(`build.target 재정의 감지(${parentOfRelease}) → --target ${t} 명시`);
        ({ builtExes, relDir } = runCargoBuild(t, true));
      }
    }
  }

  for (const bin of BINS) {
    const src = builtExes.get(bin.cargo) || path.join(relDir, `${bin.cargo}${ext}`);
    const out = path.join(OUT_DIR, `${bin.bundle}-${t}${ext}`);
    if (!isFile(src)) {
      die(`cargo 가 만든 파일이 없다: ${src}`);
    }
    // 실행 중인 사이드카를 제자리에서 덮어쓰지 않고 지운 뒤 복사한다.
    rmSync(out, { force: true });
    copyFileSync(src, out);
    // Windows 의 copyFileSync 는 원본 mtime 을 보존하므로, 래퍼만 수정돼 cargo 가 기존 바이너리를
    // 재사용한 경우 STRICT 최신 검사에 걸리지 않도록 복사 직후 mtime 을 현재 시각으로 갱신한다.
    const now = new Date();
    utimesSync(out, now, now);
    if (process.platform !== "win32") {
      chmodSync(out, 0o755);
    }
    ok(`${path.basename(out)}  ${humanSize(statSync(out).size)}`);
  }
}
