/**
 * Surface conformance: the adapter must expose every method in the Gmail v1
 * discovery document, enforce auth + scopes, and speak Google's error
 * envelope. This suite is generated from the route table, so it cannot drift
 * from the spec.
 */

import { describe, expect, test } from "bun:test";
import { ROUTES } from "../../src/generated/routes";
import { HANDLERS } from "../../src/core/handlers";
import { FULL_SCOPE, TOKEN, USER, call, makeAdapter } from "../helpers";

describe("route table", () => {
  test("all 79 discovery methods are present", () => {
    expect(ROUTES.length).toBe(79);
  });

  test("every discovery method has a handler", () => {
    const missing = ROUTES.filter((r) => !HANDLERS[r.id]).map((r) => r.id);
    expect(missing).toEqual([]);
  });

  test("every handler corresponds to a discovery method", () => {
    const ids = new Set(ROUTES.map((r) => r.id));
    const extra = Object.keys(HANDLERS).filter((id) => !ids.has(id));
    expect(extra).toEqual([]);
  });
});

function samplePath(route: (typeof ROUTES)[number]): string {
  let path = "/" + route.path;
  const fill: Record<string, string> = {
    userId: "me",
    id: "nonexistent123",
    messageId: "nonexistent123",
    sendAsEmail: "alias@example.com",
    forwardingEmail: "fwd@example.com",
    delegateEmail: "delegate@example.com",
    cseEmailAddress: "cse@example.com",
    emailAddress: "cse@example.com",
    keyPairId: "kp123",
  };
  for (const [name, value] of Object.entries(fill)) {
    path = path.replaceAll(`{${name}}`, value);
  }
  // Required query params
  const query = new URLSearchParams();
  for (const [pname, p] of Object.entries(route.params)) {
    if (p.location === "query" && p.required) query.set(pname, "1");
  }
  const qs = query.toString();
  return qs ? `${path}?${qs}` : path;
}

describe("every route dispatches (no 404-route / 501-unhandled)", () => {
  for (const route of ROUTES) {
    test(`${route.httpMethod} ${route.path} (${route.id})`, async () => {
      const { adapter } = makeAdapter();
      const needsBody = !["GET", "DELETE"].includes(route.httpMethod);
      const { status, json } = await call(
        adapter,
        route.httpMethod,
        samplePath(route),
        needsBody ? {} : undefined,
      );
      // Never: unmatched route (404 with HTML-ish message), 405, 500, 501.
      expect(status).not.toBe(405);
      expect(status).not.toBe(500);
      expect(status).not.toBe(501);
      if (status === 404) {
        // Must be an entity-not-found, not a route-not-found.
        expect(json.error.message).toBe("Requested entity was not found.");
      }
    });
  }
});

describe("auth and scopes", () => {
  test("missing bearer token -> 401 with Google envelope", async () => {
    const { adapter } = makeAdapter();
    const { status, json } = await call(adapter, "GET", "/gmail/v1/users/me/profile", undefined, {
      token: null,
    });
    expect(status).toBe(401);
    expect(json.error.code).toBe(401);
    expect(json.error.status).toBe("UNAUTHENTICATED");
    expect(json.error.errors[0].reason).toBe("authError");
  });

  test("unknown token -> 401", async () => {
    const { adapter } = makeAdapter();
    const { status } = await call(adapter, "GET", "/gmail/v1/users/me/profile", undefined, {
      token: "wrong",
    });
    expect(status).toBe(401);
  });

  test("insufficient scopes -> 403 insufficientPermissions", async () => {
    const { adapter } = makeAdapter(["https://www.googleapis.com/auth/gmail.readonly"]);
    const { status, json } = await call(adapter, "POST", "/gmail/v1/users/me/messages/send", {
      raw: "aGVsbG8=",
    });
    expect(status).toBe(403);
    expect(json.error.errors[0].reason).toBe("insufficientPermissions");
    expect(json.error.message).toBe("Request had insufficient authentication scopes.");
  });

  test("readonly scope allows reads", async () => {
    const { adapter } = makeAdapter(["https://www.googleapis.com/auth/gmail.readonly"]);
    const { status } = await call(adapter, "GET", "/gmail/v1/users/me/profile");
    expect(status).toBe(200);
  });

  test("full scope string works for everything", async () => {
    const { adapter } = makeAdapter([FULL_SCOPE]);
    const { status } = await call(adapter, "GET", "/gmail/v1/users/me/settings/imap");
    expect(status).toBe(200);
  });

  test("acting on another user's mailbox -> 403 delegation denied", async () => {
    const { adapter } = makeAdapter();
    const { status, json } = await call(
      adapter,
      "GET",
      "/gmail/v1/users/someoneelse@example.com/profile",
    );
    expect(status).toBe(403);
    expect(json.error.message).toContain("Delegation denied");
  });

  test("explicit own address works like 'me'", async () => {
    const { adapter } = makeAdapter();
    const { status, json } = await call(adapter, "GET", `/gmail/v1/users/${USER}/profile`);
    expect(status).toBe(200);
    expect(json.emailAddress).toBe(USER);
  });
});

describe("parameter validation", () => {
  test("invalid enum value -> 400 invalidArgument", async () => {
    const { adapter } = makeAdapter();
    const { status, json } = await call(
      adapter,
      "GET",
      "/gmail/v1/users/me/messages/x123?format=bogus",
    );
    expect(status).toBe(400);
    expect(json.error.status).toBe("INVALID_ARGUMENT");
  });

  test("invalid integer -> 400", async () => {
    const { adapter } = makeAdapter();
    const { status } = await call(adapter, "GET", "/gmail/v1/users/me/messages?maxResults=abc");
    expect(status).toBe(400);
  });

  test("invalid pageToken -> 400", async () => {
    const { adapter } = makeAdapter();
    const { status } = await call(adapter, "GET", "/gmail/v1/users/me/messages?pageToken=%25%25");
    expect(status).toBe(400);
  });

  test("unknown route -> 404", async () => {
    const { adapter } = makeAdapter();
    const { status } = await call(adapter, "GET", "/gmail/v1/users/me/bogusresource");
    expect(status).toBe(404);
  });

  test("wrong method on known path -> 405", async () => {
    const { adapter } = makeAdapter();
    const { status } = await call(adapter, "PUT", "/gmail/v1/users/me/profile", {});
    expect(status).toBe(405);
  });
});

describe("error envelope", () => {
  test("404 matches Gmail's canonical shape", async () => {
    const { adapter } = makeAdapter();
    const { json } = await call(adapter, "GET", "/gmail/v1/users/me/messages/doesnotexist");
    expect(json).toEqual({
      error: {
        code: 404,
        message: "Requested entity was not found.",
        errors: [
          { message: "Requested entity was not found.", domain: "global", reason: "notFound" },
        ],
        status: "NOT_FOUND",
      },
    });
  });
});
