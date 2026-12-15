/**
 * Gmail search query (`q=`) parser and matcher.
 *
 * Supported grammar (matches documented Gmail search operators):
 *   term        := negation | group | orGroup | operator | word | phrase
 *   negation    := "-" term
 *   group       := "(" expr ")"
 *   orGroup     := "{" term* "}"          (any-of)
 *   expr        := term (("OR"|"AND") term | term)*   (adjacent terms AND)
 *   operator    := name ":" value
 *
 * Operators: from to cc bcc subject label in is has filename rfc822msgid
 *            deliveredto list after before older newer older_than newer_than
 *            larger smaller size category
 */

export type QueryNode =
  | { kind: "and"; children: QueryNode[] }
  | { kind: "or"; children: QueryNode[] }
  | { kind: "not"; child: QueryNode }
  | { kind: "op"; op: string; value: string }
  | { kind: "text"; value: string; phrase: boolean };

// ---------------------------------------------------------------------------
// Tokenizer
// ---------------------------------------------------------------------------

type Token =
  | { t: "lparen" }
  | { t: "rparen" }
  | { t: "lbrace" }
  | { t: "rbrace" }
  | { t: "or" }
  | { t: "and" }
  | { t: "neg" }
  | { t: "word"; v: string }
  | { t: "phrase"; v: string }
  | { t: "op"; name: string; v: string; phrase: boolean };

const OPERATORS = new Set([
  "from",
  "to",
  "cc",
  "bcc",
  "subject",
  "label",
  "in",
  "is",
  "has",
  "filename",
  "rfc822msgid",
  "deliveredto",
  "list",
  "after",
  "before",
  "older",
  "newer",
  "older_than",
  "newer_than",
  "larger",
  "smaller",
  "size",
  "category",
]);

function tokenize(q: string): Token[] {
  const tokens: Token[] = [];
  let i = 0;
  const n = q.length;

  const readQuoted = (): string => {
    // assumes q[i] === '"'
    i++;
    let out = "";
    while (i < n && q[i] !== '"') {
      out += q[i++];
    }
    if (i < n) i++; // closing quote
    return out;
  };

  const readBare = (): string => {
    let out = "";
    while (i < n && !/[\s(){}]/.test(q[i]!)) out += q[i++];
    return out;
  };

  while (i < n) {
    const c = q[i]!;
    if (/\s/.test(c)) {
      i++;
      continue;
    }
    if (c === "(") {
      tokens.push({ t: "lparen" });
      i++;
      continue;
    }
    if (c === ")") {
      tokens.push({ t: "rparen" });
      i++;
      continue;
    }
    if (c === "{") {
      tokens.push({ t: "lbrace" });
      i++;
      continue;
    }
    if (c === "}") {
      tokens.push({ t: "rbrace" });
      i++;
      continue;
    }
    if (c === "-") {
      tokens.push({ t: "neg" });
      i++;
      continue;
    }
    if (c === '"') {
      tokens.push({ t: "phrase", v: readQuoted() });
      continue;
    }
    // word, operator, OR/AND
    let word = "";
    while (i < n && !/[\s(){}]/.test(q[i]!)) {
      if (q[i] === ":" ) break;
      if (q[i] === '"') break;
      word += q[i++];
    }
    if (q[i] === ":" && OPERATORS.has(word.toLowerCase())) {
      i++; // consume ':'
      let value: string;
      let phrase = false;
      if (q[i] === '"') {
        value = readQuoted();
        phrase = true;
      } else if (q[i] === "(") {
        // from:(a OR b) — treat parenthesized value as group scoped to op.
        // Tokenize as op with special marker; simplest: expand recursively.
        // We emit lparen-scoped tokens by re-tokenizing inside and mapping.
        // For simplicity, read balanced parens and recurse in parser.
        let depth = 0;
        let inner = "";
        do {
          const ch = q[i]!;
          if (ch === "(") depth++;
          if (ch === ")") depth--;
          inner += ch;
          i++;
        } while (i < n && depth > 0);
        tokens.push({ t: "op", name: word.toLowerCase(), v: inner, phrase: false });
        continue;
      } else {
        value = readBare();
      }
      tokens.push({ t: "op", name: word.toLowerCase(), v: value, phrase });
      continue;
    }
    // Not an operator; finish reading the bare word (may contain ':').
    word += readBare();
    if (word === "OR" || word === "|") tokens.push({ t: "or" });
    else if (word === "AND") tokens.push({ t: "and" });
    else if (word.length > 0) tokens.push({ t: "word", v: word });
  }
  return tokens;
}

// ---------------------------------------------------------------------------
// Parser
// ---------------------------------------------------------------------------

export function parseQuery(q: string): QueryNode {
  const tokens = tokenize(q);
  let pos = 0;

  const peek = () => tokens[pos];
  const next = () => tokens[pos++];

  function parseExpr(stopAt?: "rparen" | "rbrace"): QueryNode {
    const terms: QueryNode[] = [];
    const ors: QueryNode[][] = [terms];

    while (pos < tokens.length) {
      const tok = peek()!;
      if (stopAt === "rparen" && tok.t === "rparen") break;
      if (stopAt === "rbrace" && tok.t === "rbrace") break;
      if (tok.t === "rparen" || tok.t === "rbrace") {
        pos++; // stray closer: skip
        continue;
      }
      if (tok.t === "or") {
        pos++;
        ors.push([]);
        continue;
      }
      if (tok.t === "and") {
        pos++;
        continue;
      }
      const term = parseTerm(stopAt);
      if (term) ors[ors.length - 1]!.push(term);
    }

    const groups = ors
      .filter((g) => g.length > 0)
      .map((g) => (g.length === 1 ? g[0]! : { kind: "and" as const, children: g }));
    if (groups.length === 0) return { kind: "and", children: [] };
    if (groups.length === 1) return groups[0]!;
    return { kind: "or", children: groups };
  }

  function parseTerm(stopAt?: "rparen" | "rbrace"): QueryNode | null {
    const tok = next();
    if (!tok) return null;
    switch (tok.t) {
      case "neg": {
        const child = parseTerm(stopAt);
        return child ? { kind: "not", child } : null;
      }
      case "lparen": {
        const node = parseExpr("rparen");
        if (peek()?.t === "rparen") pos++;
        return node;
      }
      case "lbrace": {
        // { a b c } == a OR b OR c
        const items: QueryNode[] = [];
        while (pos < tokens.length && peek()!.t !== "rbrace") {
          const t = parseTerm("rbrace");
          if (t) items.push(t);
        }
        if (peek()?.t === "rbrace") pos++;
        if (items.length === 0) return null;
        if (items.length === 1) return items[0]!;
        return { kind: "or", children: items };
      }
      case "word":
        return { kind: "text", value: tok.v, phrase: false };
      case "phrase":
        return { kind: "text", value: tok.v, phrase: true };
      case "op": {
        if (tok.v.startsWith("(")) {
          // Scoped group: from:(a OR b) — parse inner and rewrite text terms as op terms.
          const inner = parseQuery(tok.v.slice(1, -1));
          return rewriteScoped(inner, tok.name);
        }
        return { kind: "op", op: tok.name, value: tok.v };
      }
      default:
        return null;
    }
  }

  function rewriteScoped(node: QueryNode, op: string): QueryNode {
    switch (node.kind) {
      case "text":
        return { kind: "op", op, value: node.value };
      case "not":
        return { kind: "not", child: rewriteScoped(node.child, op) };
      case "and":
        return { kind: "and", children: node.children.map((c) => rewriteScoped(c, op)) };
      case "or":
        return { kind: "or", children: node.children.map((c) => rewriteScoped(c, op)) };
      case "op":
        return node;
    }
  }

  return parseExpr();
}

// ---------------------------------------------------------------------------
// Matcher
// ---------------------------------------------------------------------------

/** Everything the matcher needs to know about a message. Precomputed by the engine. */
export interface SearchableMessage {
  from: string[]; // "name <addr>" lowercased fragments
  to: string[];
  cc: string[];
  bcc: string[];
  deliveredTo: string[];
  listId: string[];
  subject: string;
  bodyText: string;
  labelIds: string[];
  labelNamesLower: string[]; // resolved label names, lowercased
  filenames: string[];
  hasAttachment: boolean;
  rfc822MsgId: string;
  internalDate: number; // ms
  sizeEstimate: number; // bytes
}

const SYSTEM_LABEL_FOR_IN: Record<string, string> = {
  inbox: "INBOX",
  sent: "SENT",
  draft: "DRAFT",
  drafts: "DRAFT",
  trash: "TRASH",
  spam: "SPAM",
  snoozed: "SNOOZED",
  unread: "UNREAD",
  starred: "STARRED",
  important: "IMPORTANT",
  chats: "CHAT",
  chat: "CHAT",
};

function parseSize(v: string): number | null {
  const m = v.toLowerCase().match(/^(\d+(?:\.\d+)?)([km]b?|b)?$/);
  if (!m) return null;
  const n = parseFloat(m[1]!);
  const unit = m[2]?.[0];
  if (unit === "k") return Math.round(n * 1024);
  if (unit === "m") return Math.round(n * 1024 * 1024);
  return Math.round(n);
}

function parseDateOperand(v: string): number | null {
  // epoch seconds
  if (/^\d{9,}$/.test(v)) return parseInt(v, 10) * 1000;
  // yyyy/mm/dd or yyyy-mm-dd or mm/dd/yyyy
  let m = v.match(/^(\d{4})[/-](\d{1,2})[/-](\d{1,2})$/);
  if (m) return Date.UTC(+m[1]!, +m[2]! - 1, +m[3]!);
  m = v.match(/^(\d{1,2})[/-](\d{1,2})[/-](\d{4})$/);
  if (m) return Date.UTC(+m[3]!, +m[1]! - 1, +m[2]!);
  return null;
}

function parseRelativeAge(v: string): number | null {
  const m = v.toLowerCase().match(/^(\d+)([dmy])$/);
  if (!m) return null;
  const n = parseInt(m[1]!, 10);
  const ms = { d: 86400000, m: 86400000 * 30, y: 86400000 * 365 }[m[2] as "d" | "m" | "y"];
  return Date.now() - n * ms;
}

function anyIncludes(haystacks: string[], needle: string): boolean {
  const lower = needle.toLowerCase();
  return haystacks.some((h) => h.includes(lower));
}

export function matchQuery(node: QueryNode, msg: SearchableMessage): boolean {
  switch (node.kind) {
    case "and":
      return node.children.every((c) => matchQuery(c, msg));
    case "or":
      return node.children.some((c) => matchQuery(c, msg));
    case "not":
      return !matchQuery(node.child, msg);
    case "text": {
      const needle = node.value.toLowerCase();
      return (
        msg.subject.toLowerCase().includes(needle) ||
        msg.bodyText.toLowerCase().includes(needle) ||
        anyIncludes(msg.from, needle) ||
        anyIncludes(msg.to, needle)
      );
    }
    case "op":
      return matchOp(node.op, node.value, msg);
  }
}

function matchOp(op: string, value: string, msg: SearchableMessage): boolean {
  const v = value.toLowerCase();
  switch (op) {
    case "from":
      return anyIncludes(msg.from, v);
    case "to":
      return anyIncludes(msg.to, v);
    case "cc":
      return anyIncludes(msg.cc, v);
    case "bcc":
      return anyIncludes(msg.bcc, v);
    case "deliveredto":
      return anyIncludes(msg.deliveredTo, v);
    case "list":
      return anyIncludes(msg.listId, v);
    case "subject":
      return msg.subject.toLowerCase().includes(v);
    case "label": {
      // label:some-label — Gmail lowercases and dashes user label names.
      const norm = v.replace(/[-_]/g, " ");
      if (msg.labelNamesLower.some((n) => n === v || n === norm)) return true;
      const sys = SYSTEM_LABEL_FOR_IN[v];
      return sys ? msg.labelIds.includes(sys) : msg.labelIds.includes(value);
    }
    case "in": {
      if (v === "anywhere") return true;
      const sys = SYSTEM_LABEL_FOR_IN[v];
      return sys ? msg.labelIds.includes(sys) : msg.labelNamesLower.includes(v);
    }
    case "is": {
      switch (v) {
        case "unread":
          return msg.labelIds.includes("UNREAD");
        case "read":
          return !msg.labelIds.includes("UNREAD");
        case "starred":
          return msg.labelIds.includes("STARRED");
        case "important":
          return msg.labelIds.includes("IMPORTANT");
        default:
          return false;
      }
    }
    case "has": {
      switch (v) {
        case "attachment":
          return msg.hasAttachment;
        case "userlabels":
          return msg.labelIds.some((l) => l.startsWith("Label_"));
        case "nouserlabels":
          return !msg.labelIds.some((l) => l.startsWith("Label_"));
        default:
          return false;
      }
    }
    case "filename": {
      return msg.filenames.some((f) => f.toLowerCase().includes(v));
    }
    case "rfc822msgid": {
      const norm = value.replace(/^<|>$/g, "");
      return msg.rfc822MsgId.replace(/^<|>$/g, "") === norm;
    }
    case "category": {
      const label = `CATEGORY_${v.toUpperCase()}`;
      return msg.labelIds.includes(label);
    }
    case "after":
    case "newer": {
      const t = parseDateOperand(value);
      return t === null ? true : msg.internalDate >= t;
    }
    case "before":
    case "older": {
      const t = parseDateOperand(value);
      return t === null ? true : msg.internalDate < t;
    }
    case "newer_than": {
      const t = parseRelativeAge(value);
      return t === null ? true : msg.internalDate >= t;
    }
    case "older_than": {
      const t = parseRelativeAge(value);
      return t === null ? true : msg.internalDate < t;
    }
    case "larger":
    case "size": {
      const s = parseSize(value);
      return s === null ? true : msg.sizeEstimate > s;
    }
    case "smaller": {
      const s = parseSize(value);
      return s === null ? true : msg.sizeEstimate < s;
    }
    default:
      return true;
  }
}
