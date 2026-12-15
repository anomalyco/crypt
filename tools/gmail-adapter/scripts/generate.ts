/**
 * Code generator: Gmail v1 discovery document -> TypeScript types + route table.
 *
 * Source of truth for "100% compatible": spec/gmail-v1-discovery.json
 * (https://gmail.googleapis.com/$discovery/rest?version=v1)
 *
 * Run: bun scripts/generate.ts
 * Emits: src/generated/types.ts, src/generated/routes.ts
 */

import { join } from "node:path";

const ROOT = join(import.meta.dir, "..");
const discovery = await Bun.file(join(ROOT, "spec/gmail-v1-discovery.json")).json();

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

interface DiscoverySchema {
  id?: string;
  type?: string;
  format?: string;
  $ref?: string;
  description?: string;
  enum?: string[];
  enumDescriptions?: string[];
  items?: DiscoverySchema;
  properties?: Record<string, DiscoverySchema>;
  additionalProperties?: DiscoverySchema;
}

interface DiscoveryParam extends DiscoverySchema {
  location?: "path" | "query";
  required?: boolean;
  repeated?: boolean;
  default?: string;
}

interface DiscoveryMethod {
  id: string;
  path: string;
  flatPath?: string;
  httpMethod: string;
  description?: string;
  parameters?: Record<string, DiscoveryParam>;
  parameterOrder?: string[];
  request?: { $ref: string };
  response?: { $ref: string };
  scopes?: string[];
  supportsMediaUpload?: boolean;
  mediaUpload?: {
    accept?: string[];
    maxSize?: string;
  };
}

interface DiscoveryResource {
  methods?: Record<string, DiscoveryMethod>;
  resources?: Record<string, DiscoveryResource>;
}

// ---------------------------------------------------------------------------
// Schema -> TypeScript
// ---------------------------------------------------------------------------

function tsType(s: DiscoverySchema | undefined): string {
  if (!s) return "unknown";
  if (s.$ref) return s.$ref;
  switch (s.type) {
    case "string":
      if (s.enum && s.enum.length > 0) return s.enum.map((e) => JSON.stringify(e)).join(" | ");
      return "string";
    case "integer":
    case "number":
      return "number";
    case "boolean":
      return "boolean";
    case "array":
      return `${wrap(tsType(s.items))}[]`;
    case "object":
      if (s.additionalProperties) return `{ [key: string]: ${tsType(s.additionalProperties)} }`;
      if (s.properties) return objectLiteral(s.properties, "  ");
      return "Record<string, unknown>";
    case "any":
      return "unknown";
    default:
      return "unknown";
  }
}

function wrap(t: string): string {
  return t.includes("|") || t.includes("{") ? `(${t})` : t;
}

function objectLiteral(props: Record<string, DiscoverySchema>, indent: string): string {
  const lines = Object.entries(props).map(([name, prop]) => {
    const doc = prop.description ? `${indent}  /** ${cleanDoc(prop.description)} */\n` : "";
    return `${doc}${indent}  ${safeKey(name)}?: ${tsType(prop)};`;
  });
  return `{\n${lines.join("\n")}\n${indent}}`;
}

function safeKey(k: string): string {
  return /^[A-Za-z_$][A-Za-z0-9_$]*$/.test(k) ? k : JSON.stringify(k);
}

function cleanDoc(s: string): string {
  return s.replace(/\*\//g, "*\\/").replace(/\s+/g, " ").trim();
}

const schemaNames = Object.keys(discovery.schemas).sort();
let typesOut = `// GENERATED FILE - do not edit. Run \`bun run generate\`.
// Source: spec/gmail-v1-discovery.json (revision ${discovery.revision})

`;

for (const name of schemaNames) {
  const schema: DiscoverySchema = discovery.schemas[name];
  if (schema.description) typesOut += `/** ${cleanDoc(schema.description)} */\n`;
  if (schema.type === "object" || schema.properties) {
    typesOut += `export interface ${name} ${objectLiteral(schema.properties ?? {}, "")}\n\n`;
  } else {
    typesOut += `export type ${name} = ${tsType(schema)};\n\n`;
  }
}

// ---------------------------------------------------------------------------
// Route table
// ---------------------------------------------------------------------------

interface ParamOut {
  location: "path" | "query";
  type: "string" | "integer" | "boolean";
  required?: boolean;
  repeated?: boolean;
  enum?: string[];
  default?: string;
  format?: string;
  pattern?: string;
}

interface RouteOut {
  /** Full method id, e.g. "gmail.users.messages.get" */
  id: string;
  httpMethod: string;
  /** Path template relative to service root, e.g. "gmail/v1/users/{userId}/messages/{id}" */
  path: string;
  parameterOrder: string[];
  params: Record<string, ParamOut>;
  requestSchema?: string;
  responseSchema?: string;
  scopes: string[];
  supportsMediaUpload?: boolean;
  mediaAccept?: string[];
  mediaMaxSize?: string;
}

const routes: RouteOut[] = [];

function walk(resource: DiscoveryResource): void {
  for (const m of Object.values(resource.methods ?? {})) {
    const params: Record<string, ParamOut> = {};
    for (const [pname, p] of Object.entries(m.parameters ?? {})) {
      params[pname] = {
        location: (p.location ?? "query") as "path" | "query",
        type: (p.type ?? "string") as ParamOut["type"],
        ...(p.required ? { required: true } : {}),
        ...(p.repeated ? { repeated: true } : {}),
        ...(p.enum ? { enum: p.enum } : {}),
        ...(p.default !== undefined ? { default: p.default } : {}),
        ...(p.format ? { format: p.format } : {}),
        ...((p as { pattern?: string }).pattern ? { pattern: (p as { pattern?: string }).pattern } : {}),
      };
    }
    routes.push({
      id: m.id,
      httpMethod: m.httpMethod,
      path: m.flatPath ?? m.path,
      parameterOrder: m.parameterOrder ?? [],
      params,
      ...(m.request ? { requestSchema: m.request.$ref } : {}),
      ...(m.response ? { responseSchema: m.response.$ref } : {}),
      scopes: m.scopes ?? [],
      ...(m.supportsMediaUpload ? { supportsMediaUpload: true } : {}),
      ...(m.mediaUpload?.accept ? { mediaAccept: m.mediaUpload.accept } : {}),
      ...(m.mediaUpload?.maxSize ? { mediaMaxSize: m.mediaUpload.maxSize } : {}),
    });
  }
  for (const r of Object.values(resource.resources ?? {})) walk(r);
}
walk(discovery);
routes.sort((a, b) => a.id.localeCompare(b.id));

const globalParams: Record<string, ParamOut> = {};
for (const [pname, p] of Object.entries(
  (discovery.parameters ?? {}) as Record<string, DiscoveryParam>,
)) {
  globalParams[pname] = {
    location: (p.location ?? "query") as "path" | "query",
    type: (p.type ?? "string") as ParamOut["type"],
    ...(p.enum ? { enum: p.enum } : {}),
    ...(p.default !== undefined ? { default: p.default } : {}),
  };
}

const routesOut = `// GENERATED FILE - do not edit. Run \`bun run generate\`.
// Source: spec/gmail-v1-discovery.json (revision ${discovery.revision})

export interface ParamDef {
  location: "path" | "query";
  type: "string" | "integer" | "boolean";
  required?: boolean;
  repeated?: boolean;
  enum?: string[];
  default?: string;
  format?: string;
  pattern?: string;
}

export interface RouteDef {
  /** Full method id, e.g. "gmail.users.messages.get" */
  id: string;
  httpMethod: string;
  /** Path template relative to service root, e.g. "gmail/v1/users/{userId}/messages/{id}" */
  path: string;
  parameterOrder: string[];
  params: Record<string, ParamDef>;
  requestSchema?: string;
  responseSchema?: string;
  scopes: string[];
  supportsMediaUpload?: boolean;
  mediaAccept?: string[];
  mediaMaxSize?: string;
}

export const DISCOVERY_REVISION = ${JSON.stringify(discovery.revision)};
export const BASE_PATH = ${JSON.stringify(discovery.servicePath ?? "")};

/** OAuth2 scopes declared by the service. */
export const SCOPES = ${JSON.stringify(Object.keys(discovery.auth?.oauth2?.scopes ?? {}).sort(), null, 2)} as const;

/** Query parameters accepted by every method (Google API system parameters). */
export const GLOBAL_PARAMS: Record<string, ParamDef> = ${JSON.stringify(globalParams, null, 2)};

export const ROUTES: RouteDef[] = ${JSON.stringify(routes, null, 2)};
`;

await Bun.write(join(ROOT, "src/generated/types.ts"), typesOut);
await Bun.write(join(ROOT, "src/generated/routes.ts"), routesOut);

console.log(
  `generated ${schemaNames.length} schemas, ${routes.length} routes (revision ${discovery.revision})`,
);
