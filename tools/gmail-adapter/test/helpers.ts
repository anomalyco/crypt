import { createGmailAdapter, staticTokens, type GmailAdapter } from "../src";
import { createMemoryDriver } from "../src/drivers/memory";
import { composeMime, composeRaw, type ComposeInput } from "../src/core/mime/build";

export const USER = "alice@example.com";
export const FULL_SCOPE = "https://mail.google.com/";
export const SETTINGS_SCOPES = [
  "https://www.googleapis.com/auth/gmail.settings.basic",
  "https://www.googleapis.com/auth/gmail.settings.sharing",
];
export const DEFAULT_SCOPES = [FULL_SCOPE, ...SETTINGS_SCOPES];
export const TOKEN = "test-token";

export interface TestContext {
  adapter: GmailAdapter;
  driver: ReturnType<typeof createMemoryDriver>;
}

export function makeAdapter(scopes: string[] = DEFAULT_SCOPES): TestContext {
  const driver = createMemoryDriver();
  const adapter = createGmailAdapter({
    driver,
    authenticate: staticTokens({ [TOKEN]: { emailAddress: USER, scopes } }),
  });
  return { adapter, driver };
}

export async function call(
  adapter: GmailAdapter,
  method: string,
  path: string,
  body?: unknown,
  init: { token?: string | null; headers?: Record<string, string>; rawBody?: string | Uint8Array } = {},
): Promise<{ status: number; json: any; res: Response }> {
  const headers: Record<string, string> = { ...init.headers };
  if (init.token !== null) headers.authorization = `Bearer ${init.token ?? TOKEN}`;
  let payload: string | Uint8Array | undefined = init.rawBody;
  if (body !== undefined) {
    headers["content-type"] = "application/json";
    payload = JSON.stringify(body);
  }
  const res = await adapter.fetch(
    new Request(`https://gmail.googleapis.com${path}`, { method, headers, body: payload }),
  );
  const text = await res.text();
  let json: unknown = null;
  try {
    json = text ? JSON.parse(text) : null;
  } catch {
    json = text;
  }
  return { status: res.status, json, res };
}

export function sampleEmail(overrides: Partial<ComposeInput> = {}): Uint8Array {
  return composeMime({
    from: "Bob Sender <bob@remote.test>",
    to: USER,
    subject: "Hello world",
    text: "This is the plain text body.",
    html: "<p>This is the <b>html</b> body.</p>",
    messageId: `<${Math.random().toString(36).slice(2)}@remote.test>`,
    ...overrides,
  });
}

export { composeMime, composeRaw };
