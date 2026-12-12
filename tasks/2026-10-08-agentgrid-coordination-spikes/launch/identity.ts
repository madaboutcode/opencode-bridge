import { createHash } from "node:crypto";
export default function (pi: any) {
  let requestedCredentialId: number | null = process.env.AGENTGRID_LAUNCH_ACCOUNT_ROW ? Number(process.env.AGENTGRID_LAUNCH_ACCOUNT_ROW) : null;
  let pinAccepted: boolean | null = null;
  const emit = (phase: string, ctx: any) => {
    const model = ctx.model;
    const auth = ctx.modelRegistry?.authStorage;
    const source = typeof auth?.keys?.describe === "function" && model
      ? auth.keys.describe(model.provider, ctx.sessionManager.getSessionId()) : undefined;
    const accounts = typeof auth?.oauth?.accounts === "function" && model
      ? auth.oauth.accounts(model.provider, ctx.sessionManager.getSessionId()) : [];
    const identity = typeof auth?.oauth?.identity === "function" && model
      ? auth.oauth.identity(model.provider, ctx.sessionManager.getSessionId()) : undefined;
    console.log(JSON.stringify({launch_probe: true, phase,
      sessionId: ctx.sessionManager.getSessionId(),
      provider: model?.provider, model: model?.id,
      accountDescriptorAvailable: typeof source === "string",
      accountDescriptorHash: typeof source === "string" ? createHash("sha256").update(source).digest("hex") : null,
      accountKind: typeof source === "string" && source.includes("oauth") ? "oauth" : "unknown",
      requestedCredentialId, pinAccepted,
      accounts: accounts.map((a: any) => ({credentialId: a.credentialId, position: a.position,
        active: a.active, identityHash: createHash("sha256").update(JSON.stringify({accountId:a.accountId,email:a.email,orgId:a.orgId})).digest("hex")})),
      identityAvailable: !!identity,
      identityHash: identity ? createHash("sha256").update(JSON.stringify({accountId:identity.accountId,email:identity.email,orgId:identity.orgId})).digest("hex") : null,
      agent: ctx.agent ? {kind:ctx.agent.kind,id:ctx.agent.id,name:ctx.agent.name,depth:ctx.agent.depth} : null}));
  };
  pi.on("session_start", (_event: any, ctx: any) => {
    if (requestedCredentialId !== null && ctx.model) {
      pinAccepted = ctx.modelRegistry.authStorage.sessions.pin(ctx.model.provider,
        ctx.sessionManager.getSessionId(), requestedCredentialId);
    }
    emit("session_start", ctx);
  });
  pi.on("agent_end", (_event: any, ctx: any) => emit("agent_end", ctx));
}
