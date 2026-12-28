// Downloads the matching Rust binary from GitHub Releases (OpenCode-style).
// No release yet / unsupported platform -> clear fallback, never fake success.
const fs = require("fs");
const path = require("path");
const https = require("https");
const { execFileSync } = require("child_process");

const REPO = "yanders007/ai-engineering-orchestrator";
const TARGETS = {
  "linux-x64": "x86_64-unknown-linux-gnu",
  "win32-x64": "x86_64-pc-windows-msvc",
  "darwin-arm64": "aarch64-apple-darwin",
  "darwin-x64": "x86_64-apple-darwin",
};
const key = `${process.platform}-${process.arch}`;
const target = TARGETS[key];
const binDir = path.join(__dirname, "..", "bin");
const exe = process.platform === "win32" ? "orchestrator.exe" : "orchestrator";

function fallback(msg) {
  console.warn(`[orchestrator] ${msg}`);
  console.warn("[orchestrator] Build from source instead:");
  console.warn("  cargo install --git https://github.com/yanders007/ai-engineering-orchestrator orchestrator-cli");
}

if (!target) { fallback(`unsupported platform ${key}`); process.exit(0); }
const ext = process.platform === "win32" ? "zip" : "tar.gz";
const asset = `orchestrator-${target}.${ext}`;
const url = `https://github.com/${REPO}/releases/latest/download/${asset}`;
const archive = path.join(binDir, asset);

function download(u, dest, redirects = 0) {
  return new Promise((resolve, reject) => {
    https.get(u, { headers: { "User-Agent": "ai-engineering-orchestrator-npm" } }, (res) => {
      if ([301, 302, 307, 308].includes(res.statusCode) && res.headers.location && redirects < 5) {
        res.resume();
        return resolve(download(res.headers.location, dest, redirects + 1));
      }
      if (res.statusCode !== 200) { res.resume(); return reject(new Error(`HTTP ${res.statusCode}`)); }
      const file = fs.createWriteStream(dest);
      res.pipe(file);
      file.on("finish", () => file.close(resolve));
      file.on("error", reject);
    }).on("error", reject);
  });
}

(async () => {
  try {
    fs.mkdirSync(binDir, { recursive: true });
    console.log(`[orchestrator] downloading ${asset} ...`);
    await download(url, archive);
    if (ext === "zip") {
      execFileSync("powershell", ["-NoProfile", "-Command",
        `Expand-Archive -Force '${archive}' '${binDir}'`], { stdio: "inherit" });
    } else {
      execFileSync("tar", ["-xzf", archive, "-C", binDir], { stdio: "inherit" });
    }
    fs.unlinkSync(archive);
    if (process.platform !== "win32") fs.chmodSync(path.join(binDir, exe), 0o755);
    console.log("[orchestrator] installed. Try: orchestrator --help");
  } catch (e) {
    fallback(`binary download failed (${e.message}). A GitHub Release may not exist yet.`);
  }
})();
