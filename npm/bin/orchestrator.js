#!/usr/bin/env node
// Shim: exec the downloaded Rust binary next to this file.
const fs = require("fs");
const path = require("path");
const { spawnSync } = require("child_process");
const exe = path.join(__dirname, process.platform === "win32" ? "orchestrator.exe" : "orchestrator");
if (!fs.existsSync(exe)) {
  console.error("orchestrator binary not downloaded yet. Reinstall, or build from source:");
  console.error("  cargo install --git https://github.com/yanders007/ai-engineering-orchestrator orchestrator-cli");
  process.exit(1);
}
const r = spawnSync(exe, process.argv.slice(2), { stdio: "inherit" });
process.exit(r.status === null ? 1 : r.status);
