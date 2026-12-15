/**
 * Google API partial-response `fields` mask.
 * Syntax: "a,b", "a/b", "a(b,c)", wildcard "*", and nested star paths.
 */

type FieldTree = Map<string, FieldTree>;

export function parseFieldMask(mask: string): FieldTree {
  const tree: FieldTree = new Map();
  let pos = 0;

  function parseList(into: FieldTree): void {
    for (;;) {
      skipWs();
      const name = parsePath(into);
      skipWs();
      if (mask[pos] === ",") {
        pos++;
        continue;
      }
      if (mask[pos] === ")" || pos >= mask.length) return;
      if (name === null) return;
    }
  }

  function parsePath(into: FieldTree): string | null {
    skipWs();
    let name = "";
    while (pos < mask.length && !",/()".includes(mask[pos]!)) name += mask[pos++]!;
    name = name.trim();
    if (!name) return null;
    let node = into.get(name);
    if (!node) {
      node = new Map();
      into.set(name, node);
    }
    if (mask[pos] === "/") {
      pos++;
      parsePath(node);
    } else if (mask[pos] === "(") {
      pos++;
      parseList(node);
      if (mask[pos] === ")") pos++;
    }
    return name;
  }

  function skipWs(): void {
    while (pos < mask.length && /\s/.test(mask[pos]!)) pos++;
  }

  parseList(tree);
  return tree;
}

function applyTree(value: unknown, tree: FieldTree): unknown {
  if (tree.size === 0) return value;
  if (Array.isArray(value)) return value.map((v) => applyTree(v, tree));
  if (value === null || typeof value !== "object") return value;
  const obj = value as Record<string, unknown>;
  const out: Record<string, unknown> = {};
  const star = tree.get("*");
  for (const [key, sub] of tree) {
    if (key === "*") continue;
    if (key in obj) out[key] = applyTree(obj[key], sub);
  }
  if (star) {
    for (const key of Object.keys(obj)) {
      if (!(key in out)) out[key] = applyTree(obj[key], star);
    }
  }
  return out;
}

/** Filter a response body by a `fields` mask. Invalid masks return the body unchanged. */
export function applyFieldMask(body: unknown, mask: string | undefined): unknown {
  if (!mask || mask.trim() === "" || mask.trim() === "*") return body;
  try {
    const tree = parseFieldMask(mask);
    if (tree.size === 0) return body;
    return applyTree(body, tree);
  } catch {
    return body;
  }
}
