/**
 * Diagnostic: discover what events omp actually fires and their payload shapes.
 * Run: omp -e ./event-probe.ts -p --no-session "say hello"
 * Output goes to stderr (so it doesn't corrupt print-mode stdout).
 */

import type { ExtensionAPI } from "@oh-my-pi/pi-coding-agent";

const ALL_KNOWN_EVENTS = [
  // Session
  "session_start", "session_before_switch", "session_switch",
  "session_before_branch", "session_branch", "session_before_compact",
  "session.compacting", "session_compact", "session_before_tree",
  "session_tree", "session_shutdown",
  // Agent/turn
  "before_agent_start", "agent_start", "agent_end",
  "turn_start", "turn_end",
  // Message
  "message_start", "message_update", "message_end",
  // Tool
  "tool_call", "tool_result", "tool_execution_start",
  "tool_execution_update", "tool_execution_end",
  "tool_approval_requested", "tool_approval_resolved",
  // Provider
  "before_provider_request", "after_provider_response",
  // Input
  "input",
  // Reliability
  "auto_compaction_start", "auto_compaction_end",
  "auto_retry_start", "auto_retry_end", "ttsr_triggered",
];

export default function eventProbe(pi: ExtensionAPI) {
  // Try to discover runtime API methods
  const apiKeys = Object.keys(pi).sort();
  console.error(`\n=== ExtensionAPI keys: ${apiKeys.join(", ")} ===\n`);

  // Check for model/session getters
  for (const method of [
    "getModel", "getSessionName", "getActiveTools",
    "getAllTools", "getFlag", "getThinkingLevel",
  ]) {
    try {
      const fn = (pi as any)[method];
      if (typeof fn === "function") {
        const result = fn.call(pi);
        console.error(`  pi.${method}() = ${JSON.stringify(result)}`);
      } else {
        console.error(`  pi.${method} = ${typeof fn}`);
      }
    } catch (e: any) {
      console.error(`  pi.${method}() threw: ${e.message}`);
    }
  }

  // Check for pi.events (shared bus)
  if ((pi as any).events) {
    console.error(`\n  pi.events exists, keys: ${Object.keys((pi as any).events).join(", ")}`);
  }

  // Register on all known events
  for (const name of ALL_KNOWN_EVENTS) {
    try {
      (pi as any).on(name, (event: any, ctx: any) => {
        const keys = event ? Object.keys(event).join(", ") : "null";
        const preview = JSON.stringify(event, null, 2)?.slice(0, 500);
        console.error(`\n>>> EVENT: ${name}`);
        console.error(`    keys: ${keys}`);
        console.error(`    payload: ${preview}`);
        if (ctx) {
          console.error(`    ctx keys: ${Object.keys(ctx).join(", ")}`);
        }
      });
    } catch (e: any) {
      console.error(`  Failed to register ${name}: ${e.message}`);
    }
  }

  console.error("\n=== Event probe registered for all known events ===\n");
}
