import { describe, expect, test } from "bun:test"
import {
  extractOtpCode,
  fuzzyScore,
  isValidMailbox,
  keywordScore,
  normalizeCid,
  normalizeSenderAlias,
  safeRemoteImageUrl,
  parseRecipientInput,
  senderAliasKind,
  senderAliasMatches,
} from "../src/sanitize"

describe("sanitize pure helpers", () => {
  test("extractOtpCode requires sign-in intent and ignores own/impostor/year", () => {
    expect(extractOtpCode("Your verification code", "Use code 482910 to sign in.", false, null)).toBe("482910")
    expect(extractOtpCode("Your verification code", "Use code 482910 to sign in.", true, null)).toBeNull()
    expect(extractOtpCode("Your verification code", "Use code 482910 to sign in.", false, { kind: "spoof" })).toBeNull()
    expect(extractOtpCode("Invoice", "Total 482910 due in 2026.", false, null)).toBeNull()
  })

  test("mailbox and sender alias helpers", () => {
    expect(isValidMailbox("alice+1@example.com")).toBe(true)
    expect(isValidMailbox("bad..dot@example.com")).toBe(false)
    expect(isValidMailbox("no-at")).toBe(false)
    expect(normalizeSenderAlias("  Alice@Example.COM ")).toBe("alice@example.com")
    expect(normalizeSenderAlias("*@example.com")).toBe("*@example.com")
    expect(normalizeSenderAlias("*@*.example.com")).toBe("*@*.example.com")
    expect(normalizeSenderAlias("*@localhost")).toBeNull()
    expect(senderAliasKind("a@b.co")).toBe("Exact alias")
    expect(senderAliasKind("*@b.co")).toBe("Domain catch-all")
    expect(senderAliasKind("*@*.b.co")).toBe("Subdomain wildcard")
    expect(senderAliasMatches("*@example.com", "foo@example.com")).toBe(true)
    expect(senderAliasMatches("*@example.com", "foo@sub.example.com")).toBe(false)
    expect(senderAliasMatches("*@*.example.com", "foo@sub.example.com")).toBe(true)
    expect(senderAliasMatches("*@*.example.com", "foo@example.com")).toBe(false)
  })

  test("parseRecipientInput and fuzzy/keyword scoring", () => {
    expect(parseRecipientInput("a@b.co, c@d.co; e@f.co").length).toBe(3)
    expect(fuzzyScore("arc", "Archive")).not.toBeNull()
    expect(fuzzyScore("xyz", "Archive")).toBeNull()
    expect(keywordScore("done", "archive done")).not.toBeNull()
  })

  test("recipient input preserves quoted display names and splits only between recipients", () => {
    const first = '"Rossi, Mario" <mario@example.invalid>'
    const second = '"Support; Italy" <support@example.invalid>'
    expect(parseRecipientInput(`${first}, ${second};\r\nanna@example.invalid`)).toEqual([
      first, second, "anna@example.invalid",
    ])
    expect(parseRecipientInput([first, second].join(", "))).toEqual([first, second])
  })

  test("recipient input respects quoted escapes and literal separators within angles", () => {
    const escaped = '"Rossi, \\"M.\\"" <mario@example.invalid>'
    const slash = '"Team \\\\ Finance, Europe" <finance@example.invalid>'
    const literal = '<"a,b"@example.invalid>'
    expect(parseRecipientInput(`${escaped}, ${slash}, ${literal}`)).toEqual([escaped, slash, literal])
  })

  test("recipient input canonicalizes valid trailing comments as display names", () => {
    expect(parseRecipientInput('mario@example.invalid (Rossi, Mario); anna@example.invalid')).toEqual([
      '"Rossi, Mario" <mario@example.invalid>', "anna@example.invalid",
    ])
    expect(parseRecipientInput('team@example.invalid (Team (EU, IT); \\) Ops), second@example.invalid')).toEqual([
      '"Team (EU, IT); ) Ops" <team@example.invalid>', "second@example.invalid",
    ])
    expect(parseRecipientInput('team@example.invalid (Support)')).toEqual([
      "Support <team@example.invalid>",
    ])
  })

  test("recipient input normalizes comments around a valid angle address without changing its mailbox", () => {
    expect(parseRecipientInput('Mario (Team, Italy) <mario@example.invalid>')).toEqual([
      "Mario <mario@example.invalid>",
    ])
    expect(parseRecipientInput('"Rossi, Mario" <mario@example.invalid> (Team, Italy)')).toEqual([
      '"Rossi, Mario" <mario@example.invalid>',
    ])
    expect(parseRecipientInput('(Team, IT) <team@example.invalid>')).toEqual([
      '"Team, IT" <team@example.invalid>',
    ])
    expect(parseRecipientInput('mário@example.invalid (Rossi, Mario)')).toEqual([
      '"Rossi, Mario" <mário@example.invalid>',
    ])
    const malformed = 'other@example.invalid (Team, IT) <mario@example.invalid>'
    expect(parseRecipientInput(malformed)).toEqual([malformed])
    const invisible = 'mar\u200bio@example.invalid (Team, IT)'
    expect(parseRecipientInput(invisible)).toEqual([invisible])
  })

  test("recipient normalization does not trim invisible characters into a valid mailbox", () => {
    for (const entry of [
      '<mario@example.invalid\uFEFF> (Team, IT)',
      'mario@example.invalid\uFEFF (Team, IT)',
      'Mario (Team, IT) <mario@example.invalid>\uFEFF',
      '\uFEFFmario@example.invalid (Team, IT)',
    ]) expect(parseRecipientInput(entry)).toEqual([entry])
  })

  test("recipient input keeps malformed and incomplete entries intact for correction", () => {
    const unfinished = '"Rossi, Mario <mario@example.invalid>'
    expect(parseRecipientInput(`anna@example.invalid, ${unfinished}`)).toEqual(["anna@example.invalid", unfinished])
    const incompleteComment = 'mario@example.invalid (Rossi, Mario'
    expect(parseRecipientInput(incompleteComment)).toEqual([incompleteComment])
    const badAddress = 'not-an-address (Team, IT)'
    expect(parseRecipientInput(badAddress)).toEqual([badAddress])
    expect(parseRecipientInput('a@example.invalid), b@example.invalid')).toEqual([
      "a@example.invalid)", "b@example.invalid",
    ])
  })

  test("recipient input retains ordinary comma, semicolon and line separators", () => {
    expect(parseRecipientInput(' ,  a@example.invalid;\r\nb@example.invalid\rc@example.invalid,  ')).toEqual([
      "a@example.invalid", "b@example.invalid", "c@example.invalid",
    ])
    expect(parseRecipientInput(' , ;\t\r\n ')).toEqual([])
  })

  test("safeRemoteImageUrl and normalizeCid enforce proxy boundaries", () => {
    expect(safeRemoteImageUrl("https://example.com/a.png?w=1")).toBe("https://example.com/a.png?w=1")
    expect(safeRemoteImageUrl("https://example.com:443/a.png")).toBe("https://example.com/a.png")
    expect(safeRemoteImageUrl("http://example.com/a.png")).toBeNull()
    expect(safeRemoteImageUrl("https://example.com:8443/a.png")).toBeNull()
    expect(safeRemoteImageUrl("https://user:pass@example.com/a.png")).toBeNull()
    expect(safeRemoteImageUrl("javascript:alert(1)")).toBeNull()

    expect(normalizeCid("cid:Pic%40Example.COM")).toBe("pic@example.com")
    expect(normalizeCid("CID:<img1@host>")).toBe("img1@host")
    expect(normalizeCid("cid:")).toBeNull()
    expect(normalizeCid("cid:%ZZ")).toBeNull()
    expect(normalizeCid("cid:bad space")).toBeNull()
    expect(normalizeCid("https://example.com/a.png")).toBeNull()
  })
})
