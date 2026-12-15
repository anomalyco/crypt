/**
 * HTTP router: matches requests against the generated route table, enforces
 * auth + OAuth scopes, coerces/validates parameters, dispatches handlers,
 * and implements Google's global surface (fields mask, media upload paths,
 * and the /batch/gmail/v1 multipart endpoint).
 */

import { GLOBAL_PARAMS, ROUTES, type ParamDef, type RouteDef } from "../generated/routes";
import type { AdapterConfig, AuthContext } from "../driver";
import { MailboxEngine } from "./engine/mailbox";
import { SettingsEngine } from "./engine/settings";
import * as err from "./errors";
import { applyFieldMask } from "./fields";
import { HANDLERS, type HandlerCtx } from "./handlers";
import { encodeBase64Url } from "./base64url";

// ---------------------------------------------------------------------------
// Route matching
// ---------------------------------------------------------------------------

interface CompiledSegment {
  literal?: string;
  param?: string;
  /** For "{keyPairId}:disable"-style segments. */
  suffix?: string;
}

interface CompiledRoute {
  def: RouteDef;
  segments: CompiledSegment[];
}

const COMPILED: CompiledRoute[] = ROUTES.map((def) => ({
  def,
  segments: def.path.split("/").map((seg): CompiledSegment => {
    const m = seg.match(/^\{([^}]+)\}(.*)$/);
    if (!m) return { literal: seg };
    return { param: m[1]!, ...(m[2] ? { suffix: m[2] } : {}) };
  }),
}));

function matchRoute(
  method: string,
  pathSegments: string[],
): { def: RouteDef; pathParams: Record<string, string> } | null {
  outer: for (const route of COMPILED) {
    if (route.def.httpMethod !== method) continue;
    if (route.segments.length !== pathSegments.length) continue;
    const pathParams: Record<string, string> = {};
    for (let i = 0; i < route.segments.length; i++) {
      const seg = route.segments[i]!;
      const actual = decodeURIComponent(pathSegments[i]!);
      if (seg.literal !== undefined) {
        if (seg.literal !== actual) continue outer;
      } else if (seg.suffix) {
        if (!actual.endsWith(seg.suffix)) continue outer;
        const value = actual.slice(0, -seg.suffix.length);
        if (!value) continue outer;
        pathParams[seg.param!] = value;
      } else {
        if (!actual) continue outer;
        pathParams[seg.param!] = actual;
      }
    }
    return { def: route.def, pathParams };
  }
  return null;
}

/** Path exists with another method? (405 vs 404 disambiguation) */
function pathExists(pathSegments: string[]): boolean {
  for (const route of COMPILED) {
    if (route.segments.length !== pathSegments.length) continue;
    let ok = true;
    for (let i = 0; i < route.segments.length; i++) {
      const seg = route.segments[i]!;
      const actual = decodeURIComponent(pathSegments[i]!);
      if (seg.literal !== undefined && seg.literal !== actual) {
        ok = false;
        break;
      }
      if (seg.suffix && !actual.endsWith(seg.suffix)) {
        ok = false;
        break;
      }
    }
    if (ok) return true;
  }
  return false;
}

// ---------------------------------------------------------------------------
// Param coercion
// ---------------------------------------------------------------------------

function coerceParam(name: string, def: ParamDef, values: string[]): unknown {
  const coerceOne = (v: string): unknown => {
    switch (def.type) {
      case "integer": {
        const n = Number(v);
        if (!Number.isInteger(n)) {
          throw err.invalidArgument(`Invalid value '${v}' for parameter '${name}'`);
        }
        return n;
      }
      case "boolean":
        if (v === "true" || v === "1") return true;
        if (v === "false" || v === "0") return false;
        throw err.invalidArgument(`Invalid value '${v}' for parameter '${name}'`);
      default:
        if (def.enum && !def.enum.includes(v)) {
          throw err.invalidArgument(`Invalid value '${v}' for parameter '${name}'`);
        }
        return v;
    }
  };
  if (def.repeated) return values.map(coerceOne);
  return coerceOne(values[values.length - 1]!);
}

function coerceParams(
  def: RouteDef,
  pathParams: Record<string, string>,
  url: URL,
): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const [name, p] of Object.entries(def.params)) {
    if (p.location === "path") {
      const v = pathParams[name];
      if (v === undefined) {
        if (p.required) throw err.invalidArgument(`Missing required parameter '${name}'`);
        continue;
      }
      out[name] = coerceParam(name, p, [v]);
    } else {
      const values = url.searchParams.getAll(name);
      if (values.length === 0) {
        if (p.default !== undefined) {
          out[name] = coerceParam(name, p, [p.default]);
        } else if (p.required) {
          throw err.invalidArgument(`Missing required parameter '${name}'`);
        }
        continue;
      }
      out[name] = coerceParam(name, p, values);
    }
  }
  return out;
}

// ---------------------------------------------------------------------------
// Scope enforcement
// ---------------------------------------------------------------------------

function checkScopes(def: RouteDef, auth: AuthContext): void {
  if (def.scopes.length === 0) return;
  if (auth.scopes.some((s) => def.scopes.includes(s))) return;
  throw err.insufficientScopes();
}

// ---------------------------------------------------------------------------
// Response helpers
// ---------------------------------------------------------------------------

const JSON_HEADERS = {
  "content-type": "application/json; charset=UTF-8",
  vary: "Origin, X-Origin, Referer",
};

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body, null, 1), { status, headers: JSON_HEADERS });
}

function emptyResponse(): Response {
  return new Response(null, { status: 204, headers: { vary: "Origin, X-Origin, Referer" } });
}

// ---------------------------------------------------------------------------
// Body parsing (JSON + media upload)
// ---------------------------------------------------------------------------

async function parseBody(req: Request, def: RouteDef, isUpload: boolean): Promise<unknown> {
  if (req.method === "GET" || req.method === "DELETE") return undefined;
  const contentType = (req.headers.get("content-type") ?? "").toLowerCase();

  if (isUpload && def.supportsMediaUpload) {
    if (contentType.startsWith("message/rfc822") || contentType.startsWith("application/octet-stream") || contentType === "") {
      const bytes = new Uint8Array(await req.arrayBuffer());
      const raw = encodeBase64Url(bytes);
      // drafts.* wrap the message; messages.* take it at the top level.
      return def.id.includes(".drafts.") ? { message: { raw } } : { raw };
    }
    if (contentType.startsWith("multipart/related")) {
      const parsed = await parseMultipartRelated(req, contentType);
      if (parsed) return parsed.metadata !== undefined
        ? mergeUpload(def, parsed.metadata, parsed.media)
        : mergeUpload(def, {}, parsed.media);
      throw err.badRequest("Malformed multipart/related upload");
    }
  }

  if (contentType.includes("json") || contentType === "") {
    const text = await req.text();
    if (!text.trim()) return {};
    try {
      return JSON.parse(text);
    } catch {
      throw new err.GmailApiError(400, "parseError", "This API does not support parsing form-encoded input.");
    }
  }
  // Unknown content type: try JSON anyway (many clients omit the header).
  const text = await req.text();
  if (!text.trim()) return {};
  try {
    return JSON.parse(text);
  } catch {
    throw new err.GmailApiError(400, "parseError", "This API does not support parsing form-encoded input.");
  }
}

function mergeUpload(def: RouteDef, metadata: unknown, media: Uint8Array): unknown {
  const raw = encodeBase64Url(media);
  const meta = (metadata && typeof metadata === "object" ? metadata : {}) as Record<string, unknown>;
  if (def.id.includes(".drafts.")) {
    const message = (meta.message && typeof meta.message === "object" ? meta.message : {}) as Record<string, unknown>;
    return { ...meta, message: { ...message, raw } };
  }
  return { ...meta, raw };
}

async function parseMultipartRelated(
  req: Request,
  contentType: string,
): Promise<{ metadata?: unknown; media: Uint8Array } | null> {
  const boundaryMatch = contentType.match(/boundary="?([^";]+)"?/);
  if (!boundaryMatch) return null;
  const boundary = boundaryMatch[1]!;
  const bytes = new Uint8Array(await req.arrayBuffer());
  const text = Array.from(bytes, (b) => String.fromCharCode(b)).join("");
  const parts = text.split(`--${boundary}`).slice(1, -1);
  let metadata: unknown;
  let media: Uint8Array | null = null;
  for (const part of parts) {
    const clean = part.replace(/^\r?\n/, "");
    const sep = clean.indexOf("\r\n\r\n") !== -1 ? "\r\n\r\n" : "\n\n";
    const headerEnd = clean.indexOf(sep);
    if (headerEnd === -1) continue;
    const headerBlock = clean.slice(0, headerEnd).toLowerCase();
    let body = clean.slice(headerEnd + sep.length);
    body = body.replace(/\r?\n$/, "");
    if (headerBlock.includes("application/json")) {
      try {
        metadata = JSON.parse(body);
      } catch {
        return null;
      }
    } else {
      const bin = new Uint8Array(body.length);
      for (let i = 0; i < body.length; i++) bin[i] = body.charCodeAt(i) & 0xff;
      if (headerBlock.includes("base64")) {
        try {
          const decoded = atob(body.replace(/\s/g, ""));
          const out = new Uint8Array(decoded.length);
          for (let i = 0; i < decoded.length; i++) out[i] = decoded.charCodeAt(i);
          media = out;
          continue;
        } catch {
          // fall through to raw bytes
        }
      }
      media = bin;
    }
  }
  if (!media) return null;
  return { metadata, media };
}

// ---------------------------------------------------------------------------
// Dispatch
// ---------------------------------------------------------------------------

export class GmailRouter {
  constructor(private readonly config: AdapterConfig) {}

  private now(): number {
    return this.config.now?.() ?? Date.now();
  }

  engineFor(mailbox: string): MailboxEngine {
    return new MailboxEngine(this.config.driver, mailbox, () => this.now());
  }

  async fetch(req: Request): Promise<Response> {
    try {
      return await this.dispatch(req);
    } catch (e) {
      if (e instanceof err.GmailApiError) return e.toResponse();
      return err.internalError().toResponse();
    }
  }

  private async dispatch(req: Request): Promise<Response> {
    const url = new URL(req.url);
    let path = url.pathname.replace(/^\/+/, "");

    // Batch endpoint
    if (req.method === "POST" && (path === "batch/gmail/v1" || path === "batch")) {
      return this.handleBatch(req);
    }

    // Media upload prefix
    let isUpload = false;
    if (path.startsWith("upload/")) {
      isUpload = true;
      path = path.slice("upload/".length);
    }

    const segments = path.split("/").filter((s) => s.length > 0);
    const match = matchRoute(req.method, segments);
    if (!match) {
      if (pathExists(segments)) {
        return new err.GmailApiError(405, "httpMethodNotAllowed", `HTTP method ${req.method} not allowed`).toResponse();
      }
      return err.notFound(`The requested URL /${path} was not found on this server.`).toResponse();
    }

    if (isUpload && !match.def.supportsMediaUpload) {
      return err.notFound(`The requested URL /upload/${path} was not found on this server.`).toResponse();
    }

    // Auth
    const auth = await this.config.authenticate(req);
    if (!auth) return err.unauthenticated().toResponse();
    checkScopes(match.def, auth);

    // userId resolution: "me" or the authenticated address.
    const params = coerceParams(match.def, match.pathParams, url);
    if ("userId" in params) {
      const userId = String(params.userId);
      if (userId !== "me" && userId.toLowerCase() !== auth.emailAddress.toLowerCase()) {
        return new err.GmailApiError(403, "forbidden", `Delegation denied for ${auth.emailAddress}`).toResponse();
      }
      params.userId = auth.emailAddress;
    }

    // Validate known global params (alt, prettyPrint, ...)
    for (const [name, def] of Object.entries(GLOBAL_PARAMS)) {
      const v = url.searchParams.get(name);
      if (v !== null && def.enum && !def.enum.includes(v)) {
        throw err.invalidArgument(`Invalid value '${v}' for parameter '${name}'`);
      }
    }

    const body = await parseBody(req, match.def, isUpload);

    const handler = HANDLERS[match.def.id];
    if (!handler) {
      return err.notImplemented(match.def.id).toResponse();
    }

    const mailbox = auth.emailAddress;
    const ctx: HandlerCtx = {
      engine: this.engineFor(mailbox),
      settings: new SettingsEngine(this.config.driver.store, mailbox),
      auth,
      params,
      body,
      now: () => this.now(),
    };

    const result = await handler(ctx);
    if (result === undefined) return emptyResponse();
    if (result instanceof Response) return result;

    const masked = applyFieldMask(result, url.searchParams.get("fields") ?? undefined);
    return jsonResponse(masked);
  }

  // -- batch (multipart/mixed) -------------------------------------------------

  private async handleBatch(req: Request): Promise<Response> {
    const contentType = req.headers.get("content-type") ?? "";
    const boundaryMatch = contentType.match(/boundary="?([^";]+)"?/);
    if (!contentType.toLowerCase().startsWith("multipart/mixed") || !boundaryMatch) {
      return err
        .badRequest("The 'Content-Type' header must be 'multipart/mixed' with a boundary.")
        .toResponse();
    }
    const boundary = boundaryMatch[1]!;
    const text = await req.text();
    const rawParts = text.split(`--${boundary}`).slice(1);
    const parts: { contentId?: string; inner: string }[] = [];
    for (const part of rawParts) {
      if (part.startsWith("--")) break;
      const clean = part.replace(/^\r?\n/, "");
      const sep = clean.includes("\r\n\r\n") ? "\r\n\r\n" : "\n\n";
      const idx = clean.indexOf(sep);
      if (idx === -1) continue;
      const outerHeaders = clean.slice(0, idx);
      const inner = clean.slice(idx + sep.length);
      const cid = outerHeaders.match(/content-id:\s*<?([^>\r\n]+)>?/i)?.[1];
      parts.push({ contentId: cid, inner });
    }
    if (parts.length === 0) return err.badRequest("Batch request is empty.").toResponse();
    if (parts.length > 100) {
      return err.badRequest("Too many parts in batch request (max 100).").toResponse();
    }

    const responseBoundary = `batch_${crypto.randomUUID()}`;
    const chunks: string[] = [];
    const origin = new URL(req.url).origin;
    const authHeader = req.headers.get("authorization");

    for (let i = 0; i < parts.length; i++) {
      const { contentId, inner } = parts[i]!;
      const response = await this.executeBatchPart(inner, origin, authHeader);
      const bodyText = response.status === 204 ? "" : await response.text();
      const statusText = response.status === 200 ? "OK" : "";
      chunks.push(
        [
          `--${responseBoundary}`,
          "Content-Type: application/http",
          `Content-ID: <response-${contentId ?? String(i + 1)}>`,
          "",
          `HTTP/1.1 ${response.status} ${statusText}`.trimEnd(),
          "Content-Type: application/json; charset=UTF-8",
          "",
          bodyText,
          "",
        ].join("\r\n"),
      );
    }
    chunks.push(`--${responseBoundary}--`);

    return new Response(chunks.join("\r\n"), {
      status: 200,
      headers: { "content-type": `multipart/mixed; boundary=${responseBoundary}` },
    });
  }

  private async executeBatchPart(
    inner: string,
    origin: string,
    authHeader: string | null,
  ): Promise<Response> {
    // inner is an application/http payload: request-line, headers, blank, body
    const sep = inner.includes("\r\n\r\n") ? "\r\n\r\n" : "\n\n";
    const idx = inner.indexOf(sep);
    const head = idx === -1 ? inner : inner.slice(0, idx);
    let body = idx === -1 ? "" : inner.slice(idx + sep.length);
    body = body.replace(/\r?\n--\s*$/, "").trim();

    const lines = head.split(/\r\n|\n/).filter((l) => l.trim().length > 0);
    const requestLine = lines.shift() ?? "";
    const m = requestLine.match(/^([A-Z]+)\s+(\S+)/);
    if (!m) return err.badRequest("Malformed batch part request line.").toResponse();
    const method = m[1]!;
    let target = m[2]!;
    if (!target.startsWith("http")) {
      target = origin + (target.startsWith("/") ? target : `/${target}`);
    }

    const headers = new Headers();
    for (const line of lines) {
      const colon = line.indexOf(":");
      if (colon === -1) continue;
      headers.set(line.slice(0, colon).trim(), line.slice(colon + 1).trim());
    }
    if (authHeader && !headers.has("authorization")) headers.set("authorization", authHeader);
    if (!headers.has("content-type") && body) headers.set("content-type", "application/json");

    const sub = new Request(target, {
      method,
      headers,
      ...(method === "GET" || method === "DELETE" ? {} : { body }),
    });
    return this.fetch(sub);
  }
}
