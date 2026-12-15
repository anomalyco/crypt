/**
 * Google API error envelope, byte-compatible with what Gmail v1 returns.
 *
 * Shape:
 * {
 *   "error": {
 *     "code": 404,
 *     "message": "Requested entity was not found.",
 *     "errors": [{ "message": "...", "domain": "global", "reason": "notFound" }],
 *     "status": "NOT_FOUND"
 *   }
 * }
 */

const STATUS_BY_CODE: Record<number, string> = {
  400: "INVALID_ARGUMENT",
  401: "UNAUTHENTICATED",
  403: "PERMISSION_DENIED",
  404: "NOT_FOUND",
  409: "ABORTED",
  412: "FAILED_PRECONDITION",
  413: "PAYLOAD_TOO_LARGE",
  429: "RESOURCE_EXHAUSTED",
  500: "INTERNAL",
  501: "NOT_IMPLEMENTED",
  503: "UNAVAILABLE",
};

export interface ErrorItem {
  message: string;
  domain: string;
  reason: string;
  location?: string;
  locationType?: string;
}

export class GmailApiError extends Error {
  readonly code: number;
  readonly reason: string;
  readonly errors: ErrorItem[];
  readonly status?: string;

  constructor(code: number, reason: string, message: string, extra?: Partial<ErrorItem>) {
    super(message);
    this.code = code;
    this.reason = reason;
    this.errors = [{ message, domain: extra?.domain ?? "global", reason, ...extra }];
    this.status = STATUS_BY_CODE[code];
  }

  toBody(): unknown {
    return {
      error: {
        code: this.code,
        message: this.message,
        errors: this.errors,
        ...(this.status ? { status: this.status } : {}),
      },
    };
  }

  toResponse(): Response {
    return new Response(JSON.stringify(this.toBody(), null, 2), {
      status: this.code,
      headers: {
        "content-type": "application/json; charset=UTF-8",
        vary: "Origin, X-Origin, Referer",
      },
    });
  }
}

// -- Canonical errors (messages mirror live Gmail responses) -----------------

export const notFound = (message = "Requested entity was not found.") =>
  new GmailApiError(404, "notFound", message);

export const invalidArgument = (message: string) =>
  new GmailApiError(400, "invalidArgument", message);

export const badRequest = (message: string) => new GmailApiError(400, "badRequest", message);

export const failedPrecondition = (message: string) =>
  new GmailApiError(400, "failedPrecondition", message);

export const unauthenticated = () =>
  Object.assign(
    new GmailApiError(
      401,
      "authError",
      "Request had invalid authentication credentials. Expected OAuth 2 access token, login cookie or other valid authentication credential. See https://developers.google.com/identity/sign-in/web/devconsole-project.",
      { location: "Authorization", locationType: "header" },
    ),
  );

export const insufficientScopes = () =>
  new GmailApiError(
    403,
    "insufficientPermissions",
    "Request had insufficient authentication scopes.",
  );

export const forbidden = (message: string) => new GmailApiError(403, "forbidden", message);

export const internalError = () =>
  new GmailApiError(500, "backendError", "Internal error encountered.");

export const notImplemented = (what: string) =>
  new GmailApiError(501, "notImplemented", `${what} is not implemented by this backend.`);
