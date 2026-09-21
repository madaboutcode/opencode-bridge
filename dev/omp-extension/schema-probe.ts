/**
 * Extract tool parameter schemas from omp's ArkType schema objects.
 * Run: omp -e ./schema-probe.ts -p --no-session "hi"
 */

import type { ExtensionAPI } from "@oh-my-pi/pi-coding-agent";

function extractSchema(params: any): any {
  if (!params) return null;

  // ArkType: try .toJSON(), .expression, .json, .definition
  for (const method of ['toJSON', 'json', 'expression', 'definition', 'toJsonSchema']) {
    try {
      const fn = params[method];
      if (typeof fn === 'function') {
        const result = fn.call(params);
        if (result) return { via: method, schema: result };
      }
    } catch {}
  }

  // Try property access for ArkType internal structure
  for (const prop of ['json', 'expression', 'definition', 'structure', 'inner', 'props', 'required', 'optional']) {
    try {
      const val = params[prop];
      if (val !== undefined && typeof val !== 'function') {
        return { via: `prop:${prop}`, value: val };
      }
    } catch {}
  }

  // Try to get the JSON schema via prototype chain
  try {
    const proto = Object.getPrototypeOf(params);
    const protoMethods = Object.getOwnPropertyNames(proto).filter(n => typeof proto[n] === 'function');
    return { via: 'proto_methods', methods: protoMethods.slice(0, 30) };
  } catch {}

  return { via: 'unknown', keys: Object.keys(params).slice(0, 20) };
}

export default function schemaProbe(pi: ExtensionAPI) {
  pi.on("session_start", async () => {
    try {
      const all = (pi as any).getAllTools?.();
      if (!all) return;
      const tools = Array.isArray(all) ? all : Object.values(all);

      console.error(`\n=== TOOL SCHEMAS (${tools.length} tools) ===\n`);

      for (const tool of tools) {
        const name = tool.name ?? '??';
        const params = tool.parameters;
        console.error(`### ${name}`);

        if (params) {
          const result = extractSchema(params);
          console.error(`  ${JSON.stringify(result, null, 2).slice(0, 1500)}`);
        } else {
          console.error(`  no parameters`);
        }
        console.error('');
      }
    } catch (e: any) {
      console.error(`error: ${e.message}`);
    }
  });
}
