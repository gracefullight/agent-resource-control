import { spawn } from "node:child_process";

// Fail open: one line on stderr, and the vendor runs the command unchanged.
function arcFailOpen(reason) {
  try {
    process.stderr.write(`ARC: ${reason}; the command runs unchanged.\n`);
  } catch {}
}

// Ask the installed `arcctl hooks run <vendor>` about one event. Resolves to
// its JSON answer, or null to pass the event through unchanged.
function arcAsk(payload, cwd) {
  return new Promise((resolve) => {
    let settled = false;
    const finish = (value) => {
      if (!settled) {
        settled = true;
        resolve(value);
      }
    };
    let child;
    try {
      child = spawn(ARC_ARCCTL, ["hooks", "run", ARC_VENDOR], {
        cwd,
        env: process.env,
        stdio: ["pipe", "pipe", "ignore"],
      });
    } catch {
      arcFailOpen(`arcctl is unavailable at ${ARC_ARCCTL}`);
      finish(null);
      return;
    }
    const chunks = [];
    child.stdout.on("data", (chunk) => chunks.push(chunk));
    child.on("error", () => {
      arcFailOpen(`arcctl is unavailable at ${ARC_ARCCTL}`);
      finish(null);
    });
    child.on("close", (code) => {
      if (settled) return;
      const text = Buffer.concat(chunks).toString("utf8").trim();
      if (code !== 0) {
        arcFailOpen(`arcctl hooks run ${ARC_VENDOR} exited with ${code}`);
        finish(null);
      } else if (text === "") {
        finish(null);
      } else {
        try {
          finish(JSON.parse(text));
        } catch {
          arcFailOpen("arcctl answered with invalid JSON");
          finish(null);
        }
      }
    });
    child.stdin.on("error", () => {});
    child.stdin.end(JSON.stringify(payload));
  });
}

function arcCwd(value) {
  return typeof value === "string" && value.startsWith("/") ? value : process.cwd();
}
