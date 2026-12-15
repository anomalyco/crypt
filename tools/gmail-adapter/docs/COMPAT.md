# Compatibility notes vs live Gmail

Target: Gmail API v1, discovery revision pinned in `spec/gmail-v1-discovery.json`.
Everything in the discovery document is routed, typed, validated, and scope-
enforced. The differences below are semantic and deliberate; each one is the
pragmatic choice for a non-Google mail provider. PRs that shrink this list
should come with tests.

## Behavioral divergences

| Area | Live Gmail | gmail-adapter |
|---|---|---|
| ID format | opaque hex (messages/threads), `r-...` (drafts) | same shapes, generated locally; do not parse ids |
| `resultSizeEstimate` | estimate | exact match count |
| Search relevance | Google's index (stemming, synonyms) | literal substring semantics per operator; all documented operators supported |
| Categories (`CATEGORY_*`) | ML-assigned on delivery | labels exist and are fully usable/searchable, but nothing auto-assigns them (use filters) |
| `IMPORTANT` | ML-assigned | never auto-assigned; users/filters can set it |
| SPAM classification | Google spam verdicts | nothing auto-assigns SPAM; your provider's verdict can (`deliver(..., { labelIds: ["SPAM"] })`) |
| History retention | ~1 week, then 404 | unlimited (store-bound); 404 only for future ids |
| `sendAs`/forwarding/delegate verification | email challenge, `pending` status | created as `accepted` — your provider already verifies domain ownership out of band |
| `smimeInfo` | parses PKCS#12, extracts issuer/expiration | stores material, echoes metadata; no certificate parsing |
| CSE (`cse.*`) | Workspace-only, KACL integration | full CRUD state machine (enable/disable/obliterate) without external key-service calls |
| `watch` | Cloud Pub/Sub, label filtering | pluggable `NotificationSink`; label filters stored but notifications fire on all changes |
| Vacation auto-reply | Gmail sends replies | settings stored & served; wire your own responder if wanted (hook available in `deliver`) |
| Rate limits / quota units | per-user quotas, 429s | none built in — enforce at your gateway |
| `uploadType=resumable` | supported | not implemented (simple + multipart uploads are) |
| Message immutability | messages immutable post-insert | same |
| Snippet | ~200 chars, entity-escaped | same algorithm, minor whitespace differences possible |
| Thread subject matching | send with `threadId` requires matching Subject/References | `threadId` validated for existence; header match not enforced |

## Endpoints that intentionally 501

None. All 79 methods return real implementations. `users.watch` and send
paths return 501 **only if** the driver omits `notifications`/`transport`.

## Wire-format notes

- Success bodies are pretty-printed JSON (Google uses `prettyPrint=true` by
  default too); key order may differ — compliant clients must not care.
- Error envelope matches Google's current shape including `status` (canonical
  gRPC code). Some very old Gmail error responses omit `status`; modern ones
  include it.
- `Content-ID` handling in `/batch/gmail/v1` follows Google's
  `response-<id>` convention; parts without Content-ID get positional ids.
