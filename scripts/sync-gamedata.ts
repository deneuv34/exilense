import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(scriptDir, "..");

function resolveDbPath(args: string[]): { dbPath: string; hasDbArg: boolean } {
  for (let i = 0; i < args.length; i += 1) {
    const arg = args[i]!;
    if (arg === "--db" && i + 1 < args.length) {
      return { dbPath: path.resolve(repoRoot, args[i + 1]!), hasDbArg: true };
    }
    if (arg.startsWith("--db=")) {
      return { dbPath: path.resolve(repoRoot, arg.slice("--db=".length)), hasDbArg: true };
    }
  }
  return { dbPath: path.join(repoRoot, "data", "gamedata.db"), hasDbArg: false };
}

function removeSidecarIfPresent(filePath: string): void {
  if (fs.existsSync(filePath)) {
    fs.rmSync(filePath, { force: true });
  }
}

function copyToWindowsLocalAppData(sourceDb: string): void {
  if (process.platform !== "win32") {
    return;
  }
  const localAppData = process.env.LOCALAPPDATA;
  if (!localAppData || !fs.existsSync(sourceDb)) {
    return;
  }
  const destDir = path.join(localAppData, "io.exilense.desktop");
  const destDb = path.join(destDir, "gamedata.db");
  if (path.resolve(sourceDb) === path.resolve(destDb)) {
    return;
  }
  fs.mkdirSync(destDir, { recursive: true });
  removeSidecarIfPresent(`${destDb}-wal`);
  removeSidecarIfPresent(`${destDb}-shm`);
  fs.copyFileSync(sourceDb, destDb);
  console.error(`Copied synced database to ${destDb}`);
}

function run(): number {
  const extraArgs = process.argv.slice(2);
  const { dbPath, hasDbArg } = resolveDbPath(extraArgs);
  const hasEaFlag = extraArgs.includes("--include-ea-forum");

  const cargoArgs = [
    "run",
    "--release",
    "--manifest-path",
    "backend/Cargo.toml",
    "--",
    "sync"
  ];
  if (!hasDbArg) {
    cargoArgs.push("--db", "data/gamedata.db");
  }
  if (!hasEaFlag) {
    cargoArgs.push("--include-ea-forum");
  }
  cargoArgs.push(...extraArgs);

  const result = spawnSync("cargo", cargoArgs, {
    cwd: repoRoot,
    stdio: "inherit",
    env: process.env
  });

  if (result.error) {
    console.error(`Failed to run cargo: ${result.error.message}`);
    return 1;
  }

  const exitCode = result.status ?? 1;
  if (exitCode !== 0) {
    return exitCode;
  }

  copyToWindowsLocalAppData(dbPath);
  return 0;
}

process.exit(run());
