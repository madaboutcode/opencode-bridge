/**
 * Diagnostic: dump all registered omp tools and their input schemas.
 * Run: omp -e ./tool-probe.ts -p --no-session "say hi"
 */

import type { ExtensionAPI } from "@oh-my-pi/pi-coding-agent";

function safeStringify(obj: any, maxDepth = 3, depth = 0): string {
  if (depth > maxDepth) return '"[deep]"';
  if (obj === null || obj === undefined) return String(obj);
  if (typeof obj === 'function') return '"[function]"';
  if (typeof obj !== 'object') return JSON.stringify(obj);
  if (Array.isArray(obj)) {
    return '[' + obj.map(v => safeStringify(v, maxDepth, depth + 1)).join(', ') + ']';
  }
  const entries: string[] = [];
  for (const [k, v] of Object.entries(obj)) {
    try {
      entries.push(`"${k}": ${safeStringify(v, maxDepth, depth + 1)}`);
    } catch {
      entries.push(`"${k}": "[error]"`);
    }
  }
  return '{ ' + entries.join(', ') + ' }';
}

export default function toolProbe(pi: ExtensionAPI) {
  pi.on("session_start", async () => {
    try {
      const all = (pi as any).getAllTools?.() ?? (pi as any).runtime?.getAllTools?.();
      if (!all) { console.error("no tools found"); return; }

      const tools = Array.isArray(all) ? all : Object.values(all);
      console.error(`\n=== ${tools.length} TOOLS ===\n`);

      for (const tool of tools) {
        const name = tool.name ?? tool.toolName ?? tool.id ?? '??';
        const desc = (tool.description ?? '').slice(0, 120);
        const keys = Object.keys(tool).join(', ');
        console.error(`### ${name}`);
        console.error(`  keys: ${keys}`);
        console.error(`  desc: ${desc}`);

        // Try to extract schema
        const schema = tool.inputSchema ?? tool.input_schema ?? tool.parameters ?? tool.schema;
        if (schema) {
          try {
            // Schema might have Zod/TypeBox objects that don't serialize cleanly
            const schemaKeys = Object.keys(schema);
            console.error(`  schema keys: ${schemaKeys.join(', ')}`);

            // Try to get properties
            const props = schema.properties ?? schema.shape ?? schema.fields;
            if (props) {
              for (const [pname, pval] of Object.entries(props)) {
                try {
                  const pstr = safeStringify(pval, 2);
                  console.error(`    ${pname}: ${pstr.slice(0, 200)}`);
                } catch {
                  console.error(`    ${pname}: [cannot serialize]`);
                }
              }
            } else {
              console.error(`  schema: ${safeStringify(schema, 2).slice(0, 500)}`);
            }
          } catch (e: any) {
            console.error(`  schema error: ${e.message}`);
          }
        }

        // Check for function signature hints
        if (tool.execute) {
          console.error(`  has execute: true`);
        }

        console.error('');
      }
    } catch (e: any) {
      console.error(`probe error: ${e.message}\n${e.stack}`);
    }
  });
}
