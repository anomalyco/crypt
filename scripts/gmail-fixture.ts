// bun scripts/gmail-fixture.ts EMPTY_DIRECTORY [gmail-adapter folder, default tools/gmail-adapter]
// Two disposable loopback accounts. Delivery is in memory and never leaves this server.
import { randomBytes, createHash, timingSafeEqual } from "node:crypto";
import { writeFileSync, mkdirSync } from "node:fs";
import { resolve, join } from "node:path";
const dir = Bun.argv[2];
if (!dir) throw new Error("usage: bun scripts/gmail-fixture.ts EMPTY_DIRECTORY [gmail-adapter folder]");
mkdirSync(dir, { recursive: true, mode: 0o700 });
const root = resolve(Bun.argv[3] ?? join(import.meta.dir, "../tools/gmail-adapter"));
const { createGmailAdapter } = await import(join(root, "src/index.ts"));
const { createMemoryDriver } = await import(join(root, "src/drivers/memory/index.ts"));
const driver = createMemoryDriver();
const random = () => randomBytes(32).toString("base64url");
// Client IDs shaped as Google's (NUMBER-KEY.apps.googleusercontent.com): each can also be added
// as a person's own client (inboxctl google-client add NAME --id ID --secret-stdin).
const googleId = () => String(100000000000 + Math.floor(Math.random() * 899999999999)) + "-" + [...randomBytes(16)].map(b => "abcdefghijklmnopqrstuvwxyz0123456789"[b % 36]).join("") + ".apps.googleusercontent.com";
const ro = "https://www.googleapis.com/auth/gmail.readonly", rw = "https://www.googleapis.com/auth/gmail.modify";
// The scope parameter is a space-separated list (RFC 6749 §3.3). The app asks gmail.modify alone
// (google/scopes); builds from engine round 7 until then asked both ("readonly modify"), so both
// forms are still granted, as Google grants whatever the consent screen allows.
const scopes = (s: string) => s.split(" ").filter(Boolean);
const redirect = "http://127.0.0.1:38921/v1/oauth/google/callback";
type Client = { secret: string; address: string };
type Grant = { client: string; scope: string };
const clients = new Map<string, Client>(), codes = new Map<string, Grant & { pkce: string; expiry: number }>();
const refresh = new Map<string, Grant>(), access = new Map<string, Grant & { expiry: number }>();
const addresses = new Map<string,string>();
for (const name of ["alpha", "beta"]) {
  const id = googleId(), secret = random(), address = name + "@inbox-fixture.invalid";
  clients.set(id, { secret, address }); addresses.set(address,address);
  // An empty Gmail profile advertises history 1. Its first delivery must advance past it.
  await driver.store.increment(address,"historyId");
  const alias = name + "@fixture-alias.invalid", primaryDefault = name === "alpha";
  addresses.set(alias,address);
  await driver.store.put(address,"sendAs",address,{id:address,sendAsEmail:address,displayName:name+" Primary",isDefault:primaryDefault,isPrimary:true,verificationStatus:"accepted"});
  await driver.store.put(address,"sendAs",alias,{id:alias,sendAsEmail:alias,displayName:name+" Alias",isDefault:!primaryDefault,isPrimary:false,verificationStatus:"accepted"});
  writeFileSync(join(dir, name + ".env"), `GOOGLE_CLIENT_ID=${id}\nGOOGLE_CLIENT_SECRET=${secret}\nGOOGLE_REDIRECT_URI=${redirect}\n`, { mode: 0o600, flag: "wx" });
}
const adapter = createGmailAdapter({
  driver,
  authenticate(req: Request) {
    const g = access.get((req.headers.get("Authorization") ?? "").replace(/^Bearer /, ""));
    return g && Date.now() < g.expiry ? { emailAddress: clients.get(g.client)!.address, scopes: scopes(g.scope) } : null;
  },
});
driver.transport.send = async ({ raw, to, messageId }: { raw: Uint8Array; to: string[]; messageId: string }) => {
  // Remove the entire Bcc field (including continuations), only from the delivered copy.
  const bytes = Buffer.from(raw), end = bytes.indexOf("\r\n\r\n");
  if (end < 0) throw new Error("invalid MIME");
  const head = bytes.subarray(0, end).toString("latin1").split(/\r\n(?![ \t])/).filter(h => !/^bcc:/i.test(h)).join("\r\n");
  const delivery = Buffer.concat([Buffer.from(head, "latin1"), bytes.subarray(end)]);
  const delivered = new Set<string>();
  for (const target of to.map(s => s.toLowerCase())) {
    const mailbox=addresses.get(target);
    if (!mailbox || delivered.has(mailbox)) continue;
    delivered.add(mailbox);
    await adapter.deliver(mailbox, Buffer.concat([Buffer.from(`Delivered-To: ${target}\r\n`), delivery]), { labelIds: ["INBOX", "UNREAD"] });
  }
  return { providerMessageId: messageId };
};
// Round 12: Gmail's answers are sparse: a list with nothing in it (labelIds, messages,
// headers, parts), a false flag (isPrimary, isDefault) and an empty text are left out, not
// written empty. The look-alike answers the same way, so every harness reads the real shapes
// (the engine's parsers read every shape with each field absent: inboxctl parse-check).
// A partial response with nothing in it has an empty body.
// GMAIL_FIXTURE_FULL=1 answers with everything written, as before.
const thin = (v: any): any => Array.isArray(v) ? v.map(thin) : v && typeof v === "object" ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, thin(x)]).filter(([, x]) => !(x === "" || x === false || (Array.isArray(x) && x.length === 0)))) : v;
async function sparse(res: Response, fields = false): Promise<Response> {
  if (process.env.GMAIL_FIXTURE_FULL || !res.ok || !(res.headers.get("content-type") ?? "").includes("application/json")) return res;
  const text = await res.text();
  if (!text.trim()) return new Response(text, { status: res.status, headers: res.headers });
  const headers = new Headers(res.headers); headers.delete("content-length");
  // An answer that isn't JSON (a fault a test asked for) goes as it is.
  let body: string; try { body = JSON.stringify(thin(JSON.parse(text))); } catch { body = text; }
  // A partial response (fields=…) with none of the asked fields in it is empty, as Gmail
  // answers it (round 12: the send check's messages.list on the real account).
  if (fields && body === "{}") body = "";
  return new Response(body, { status: res.status, headers });
}
const deny = () => Response.json({ error: "invalid_grant" }, { status: 400 });
const server = Bun.serve({ hostname: "127.0.0.1", port: 0, async fetch(req) {
  const url = new URL(req.url);
  if (url.pathname === "/oauth/authorize" && req.method === "GET") {
    const q = url.searchParams, client = q.get("client_id") ?? "", asked = scopes(q.get("scope") ?? ""), scope = asked.join(" ");
    if (!clients.has(client) || !asked.length || !asked.every(s => s === ro || s === rw) || q.get("redirect_uri") !== redirect || q.get("response_type") !== "code" || !q.get("state") || q.get("code_challenge_method") !== "S256" || !q.get("code_challenge")) return deny();
    const code = random(); codes.set(code, {client,scope,pkce:q.get("code_challenge")!,expiry:Date.now()+60_000});
    const callback = new URL(redirect); callback.searchParams.set("code",code);callback.searchParams.set("state",q.get("state")!);
    return Response.redirect(callback.href,302);
  }
  // Google's revoke endpoint (engine round 10: an account's previous client's sign-in, revoked
  // when the person asks): the refresh token forgotten; one already unknown is invalid_token.
  if (url.pathname === "/oauth/revoke" && req.method === "POST") {
    const t = new URLSearchParams(await req.text()).get("token") ?? "";
    return refresh.delete(t) ? Response.json({}) : Response.json({ error: "invalid_token", error_description: "Token expired or revoked" }, { status: 400 });
  }
  if (url.pathname === "/oauth/token" && req.method === "POST") {
    const q=new URLSearchParams(await req.text()), client=q.get("client_id") ?? "", c=clients.get(client);
    // As Google: an unknown client, or a known one with another secret, is invalid_client (401).
    if (!c) return Response.json({ error: "invalid_client", error_description: "The OAuth client was not found." }, { status: 401 });
    if (c.secret!==q.get("client_secret")) return Response.json({ error: "invalid_client", error_description: "Unauthorized" }, { status: 401 });
    let grant: Grant|undefined, rotated: string|undefined;
    if (q.get("grant_type")==="authorization_code") {
      const code=q.get("code") ?? "", item=codes.get(code);codes.delete(code);
      const hash=createHash("sha256").update(q.get("code_verifier") ?? "").digest("base64url");
      if (!item || item.client!==client || Date.now()>item.expiry || q.get("redirect_uri")!==redirect || hash.length!==item.pkce.length || !timingSafeEqual(Buffer.from(hash),Buffer.from(item.pkce))) return deny();
      grant={client,scope:item.scope};rotated=random();refresh.set(rotated,grant);
    } else if (q.get("grant_type")==="refresh_token") grant=refresh.get(q.get("refresh_token") ?? "");
    if (!grant || grant.client!==client) return deny();
    const token=random();access.set(token,{...grant,expiry:Date.now()+120_000});
    return Response.json({access_token:token,token_type:"Bearer",expires_in:120,scope:grant.scope,...(rotated?{refresh_token:rotated}:{})});
  }
  // Round 12: as real Gmail does on some accounts (the lead's workspace account, every send),
  // messages.send gives the message a Message-ID of its own: the sender's copy and every
  // recipient's carry it. GMAIL_FIXTURE_KEEP_MID=1 keeps the one it was sent with.
  if (!process.env.GMAIL_FIXTURE_KEEP_MID && req.method === "POST" && url.pathname === "/gmail/v1/users/me/messages/send" && (req.headers.get("content-type") ?? "").includes("json")) {
    const j: any = await req.json();
    if (typeof j.raw === "string") {
      const raw = Buffer.from(j.raw, "base64url").toString("latin1");
      j.raw = Buffer.from(raw.replace(/^Message-ID:[^\r\n]*(\r?\n[ \t][^\r\n]*)*/im, "Message-ID: <CA+gmail-" + random().slice(0, 16) + "@mail.gmail.com>"), "latin1").toString("base64url");
    }
    return sparse(await adapter.fetch(new Request(req.url, { method: "POST", headers: req.headers, body: JSON.stringify(j) })), url.searchParams.has("fields"));
  }
  if (url.pathname.startsWith("/gmail/v1/users/me/")) return sparse(await adapter.fetch(req), url.searchParams.has("fields"));
  return new Response(null,{status:404});
}});
console.log(JSON.stringify({ origin:`http://127.0.0.1:${server.port}`, pid:process.pid }));
