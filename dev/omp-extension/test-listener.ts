/**
 * Test listener — starts a unix socket server and prints received JSONL lines.
 * Run: bun run test-listener.ts
 * Then in another terminal: omp -e ./agentgrid-relay.ts -p "say hello"
 */

import { unlinkSync } from "fs";

const SOCKET_PATH =
  process.env.AGENTGRID_OMP_SOCKET ?? "/tmp/agentgrid-omp.sock";

try {
  unlinkSync(SOCKET_PATH);
} catch {
  // doesn't exist yet
}

let buffer = "";

const server = Bun.listen({
  unix: SOCKET_PATH,
  socket: {
    open(socket) {
      console.log("--- client connected ---");
    },
    data(socket, data) {
      buffer += data.toString();
      const lines = buffer.split("\n");
      buffer = lines.pop()!; // keep incomplete trailing line
      for (const line of lines) {
        if (line.trim()) {
          try {
            const msg = JSON.parse(line);
            const ts = new Date(msg.timestamp).toISOString().slice(11, 23);
            console.log(`[${ts}] ${msg.type}`, JSON.stringify(msg, null, 2));
          } catch {
            console.log("RAW:", line);
          }
        }
      }
    },
    close() {
      console.log("--- client disconnected ---");
    },
    error(socket, err) {
      console.error("socket error:", err);
    },
  },
});

console.log(`Listening on ${SOCKET_PATH}`);
console.log("Press Ctrl+C to stop\n");

process.on("SIGINT", () => {
  server.stop();
  try {
    unlinkSync(SOCKET_PATH);
  } catch {}
  process.exit(0);
});
