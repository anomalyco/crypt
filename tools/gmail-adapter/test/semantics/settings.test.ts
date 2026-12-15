/** users.settings.* semantics: imap/pop/vacation/language/autoForwarding,
 *  sendAs (+smime), filters (incl. application on delivery), forwarding, delegates, cse. */

import { describe, expect, test } from "bun:test";
import { USER, call, makeAdapter, sampleEmail } from "../helpers";

describe("simple settings", () => {
  test("imap defaults and update", async () => {
    const { adapter } = makeAdapter();
    const get = await call(adapter, "GET", "/gmail/v1/users/me/settings/imap");
    expect(get.json).toEqual({
      enabled: false,
      autoExpunge: true,
      expungeBehavior: "archive",
      maxFolderSize: 0,
    });
    const upd = await call(adapter, "PUT", "/gmail/v1/users/me/settings/imap", { enabled: true });
    expect(upd.json.enabled).toBe(true);
    expect(upd.json.autoExpunge).toBe(true);
  });

  test("pop defaults and update", async () => {
    const { adapter } = makeAdapter();
    const get = await call(adapter, "GET", "/gmail/v1/users/me/settings/pop");
    expect(get.json).toEqual({ accessWindow: "disabled", disposition: "leaveInInbox" });
    const upd = await call(adapter, "PUT", "/gmail/v1/users/me/settings/pop", {
      accessWindow: "allMail",
    });
    expect(upd.json.accessWindow).toBe("allMail");
  });

  test("vacation roundtrip", async () => {
    const { adapter } = makeAdapter();
    const upd = await call(adapter, "PUT", "/gmail/v1/users/me/settings/vacation", {
      enableAutoReply: true,
      responseSubject: "OOO",
      responseBodyPlainText: "back soon",
    });
    expect(upd.json.enableAutoReply).toBe(true);
    const get = await call(adapter, "GET", "/gmail/v1/users/me/settings/vacation");
    expect(get.json.responseSubject).toBe("OOO");
  });

  test("language update validates", async () => {
    const { adapter } = makeAdapter();
    const bad = await call(adapter, "PUT", "/gmail/v1/users/me/settings/language", {});
    expect(bad.status).toBe(400);
    const ok = await call(adapter, "PUT", "/gmail/v1/users/me/settings/language", {
      displayLanguage: "de",
    });
    expect(ok.json.displayLanguage).toBe("de");
  });

  test("autoForwarding requires a verified forwarding address", async () => {
    const { adapter } = makeAdapter();
    const bad = await call(adapter, "PUT", "/gmail/v1/users/me/settings/autoForwarding", {
      enabled: true,
      emailAddress: "elsewhere@x.test",
    });
    expect(bad.status).toBe(400);

    await call(adapter, "POST", "/gmail/v1/users/me/settings/forwardingAddresses", {
      forwardingEmail: "elsewhere@x.test",
    });
    const ok = await call(adapter, "PUT", "/gmail/v1/users/me/settings/autoForwarding", {
      enabled: true,
      emailAddress: "elsewhere@x.test",
      disposition: "leaveInInbox",
    });
    expect(ok.status).toBe(200);
    expect(ok.json.enabled).toBe(true);
  });
});

describe("sendAs", () => {
  test("primary alias always exists", async () => {
    const { adapter } = makeAdapter();
    const list = await call(adapter, "GET", "/gmail/v1/users/me/settings/sendAs");
    expect(list.json.sendAs).toHaveLength(1);
    expect(list.json.sendAs[0].sendAsEmail).toBe(USER);
    expect(list.json.sendAs[0].isPrimary).toBe(true);
    expect(list.json.sendAs[0].isDefault).toBe(true);
  });

  test("create, get, patch signature, setDefault, delete", async () => {
    const { adapter } = makeAdapter();
    const create = await call(adapter, "POST", "/gmail/v1/users/me/settings/sendAs", {
      sendAsEmail: "sales@example.com",
      displayName: "Sales",
    });
    expect(create.status).toBe(200);
    expect(create.json.verificationStatus).toBe("accepted");

    const patch = await call(
      adapter,
      "PATCH",
      "/gmail/v1/users/me/settings/sendAs/sales@example.com",
      { signature: "<b>Sales team</b>" },
    );
    expect(patch.json.signature).toBe("<b>Sales team</b>");

    const setDefault = await call(
      adapter,
      "PUT",
      "/gmail/v1/users/me/settings/sendAs/sales@example.com",
      { isDefault: true },
    );
    expect(setDefault.json.isDefault).toBe(true);

    const verify = await call(
      adapter,
      "POST",
      "/gmail/v1/users/me/settings/sendAs/sales@example.com/verify",
    );
    expect(verify.status).toBe(204);

    const del = await call(
      adapter,
      "DELETE",
      "/gmail/v1/users/me/settings/sendAs/sales@example.com",
    );
    expect(del.status).toBe(204);
  });

  test("cannot delete primary", async () => {
    const { adapter } = makeAdapter();
    const del = await call(adapter, "DELETE", `/gmail/v1/users/me/settings/sendAs/${USER}`);
    expect(del.status).toBe(400);
  });

  test("smimeInfo CRUD under a sendAs", async () => {
    const { adapter } = makeAdapter();
    await call(adapter, "POST", "/gmail/v1/users/me/settings/sendAs", {
      sendAsEmail: "secure@example.com",
    });
    const insert = await call(
      adapter,
      "POST",
      "/gmail/v1/users/me/settings/sendAs/secure@example.com/smimeInfo",
      { pkcs12: "AAAA", isDefault: true },
    );
    expect(insert.status).toBe(200);
    const id = insert.json.id;
    const list = await call(
      adapter,
      "GET",
      "/gmail/v1/users/me/settings/sendAs/secure@example.com/smimeInfo",
    );
    expect(list.json.smimeInfo).toHaveLength(1);
    const setDefault = await call(
      adapter,
      "POST",
      `/gmail/v1/users/me/settings/sendAs/secure@example.com/smimeInfo/${id}/setDefault`,
    );
    expect(setDefault.status).toBe(204);
    const del = await call(
      adapter,
      "DELETE",
      `/gmail/v1/users/me/settings/sendAs/secure@example.com/smimeInfo/${id}`,
    );
    expect(del.status).toBe(204);
  });
});

describe("filters", () => {
  test("CRUD + validation", async () => {
    const { adapter } = makeAdapter();
    const noCriteria = await call(adapter, "POST", "/gmail/v1/users/me/settings/filters", {
      action: { addLabelIds: ["STARRED"] },
    });
    expect(noCriteria.status).toBe(400);

    const badLabel = await call(adapter, "POST", "/gmail/v1/users/me/settings/filters", {
      criteria: { from: "x@y.z" },
      action: { addLabelIds: ["Label_404"] },
    });
    expect(badLabel.status).toBe(400);

    const create = await call(adapter, "POST", "/gmail/v1/users/me/settings/filters", {
      criteria: { from: "newsletter@spamco.test" },
      action: { addLabelIds: ["TRASH"], removeLabelIds: ["INBOX"] },
    });
    expect(create.status).toBe(200);
    const id = create.json.id;

    const list = await call(adapter, "GET", "/gmail/v1/users/me/settings/filters");
    expect(list.json.filter).toHaveLength(1);

    const get = await call(adapter, "GET", `/gmail/v1/users/me/settings/filters/${id}`);
    expect(get.json.criteria.from).toBe("newsletter@spamco.test");

    const del = await call(adapter, "DELETE", `/gmail/v1/users/me/settings/filters/${id}`);
    expect(del.status).toBe(204);
  });

  test("filters run on delivery", async () => {
    const { adapter } = makeAdapter();
    const label = await call(adapter, "POST", "/gmail/v1/users/me/labels", { name: "Newsletters" });
    await call(adapter, "POST", "/gmail/v1/users/me/settings/filters", {
      criteria: { from: "news@letters.test" },
      action: { addLabelIds: [label.json.id], removeLabelIds: ["INBOX"] },
    });
    const msg = await adapter.deliver(
      USER,
      sampleEmail({ from: "Daily News <news@letters.test>" }),
    );
    expect(msg.labelIds).toContain(label.json.id);
    expect(msg.labelIds).not.toContain("INBOX");

    const other = await adapter.deliver(USER, sampleEmail());
    expect(other.labelIds).toContain("INBOX");
  });
});

describe("forwardingAddresses and delegates", () => {
  test("forwarding CRUD", async () => {
    const { adapter } = makeAdapter();
    const create = await call(adapter, "POST", "/gmail/v1/users/me/settings/forwardingAddresses", {
      forwardingEmail: "archive@backup.test",
    });
    expect(create.json.verificationStatus).toBe("accepted");
    const list = await call(adapter, "GET", "/gmail/v1/users/me/settings/forwardingAddresses");
    expect(list.json.forwardingAddresses).toHaveLength(1);
    const get = await call(
      adapter,
      "GET",
      "/gmail/v1/users/me/settings/forwardingAddresses/archive@backup.test",
    );
    expect(get.status).toBe(200);
    const del = await call(
      adapter,
      "DELETE",
      "/gmail/v1/users/me/settings/forwardingAddresses/archive@backup.test",
    );
    expect(del.status).toBe(204);
  });

  test("delegates CRUD + duplicate -> 409", async () => {
    const { adapter } = makeAdapter();
    const create = await call(adapter, "POST", "/gmail/v1/users/me/settings/delegates", {
      delegateEmail: "assistant@example.com",
    });
    expect(create.status).toBe(200);
    const dup = await call(adapter, "POST", "/gmail/v1/users/me/settings/delegates", {
      delegateEmail: "assistant@example.com",
    });
    expect(dup.status).toBe(409);
    const del = await call(
      adapter,
      "DELETE",
      "/gmail/v1/users/me/settings/delegates/assistant@example.com",
    );
    expect(del.status).toBe(204);
  });
});

describe("cse", () => {
  test("keypair lifecycle: create -> disable -> obliterate", async () => {
    const { adapter } = makeAdapter();
    const create = await call(adapter, "POST", "/gmail/v1/users/me/settings/cse/keypairs", {
      pkcs7: "-----BEGIN PKCS7-----",
    });
    expect(create.json.enablementState).toBe("enabled");
    const kp = create.json.keyPairId;

    const early = await call(
      adapter,
      "POST",
      `/gmail/v1/users/me/settings/cse/keypairs/${kp}:obliterate`,
    );
    expect(early.status).toBe(400); // must be disabled first

    const disable = await call(
      adapter,
      "POST",
      `/gmail/v1/users/me/settings/cse/keypairs/${kp}:disable`,
    );
    expect(disable.json.enablementState).toBe("disabled");
    expect(disable.json.disableTime).toBeString();

    const obliterate = await call(
      adapter,
      "POST",
      `/gmail/v1/users/me/settings/cse/keypairs/${kp}:obliterate`,
    );
    expect(obliterate.status).toBe(204);
  });

  test("identity CRUD", async () => {
    const { adapter } = makeAdapter();
    const create = await call(adapter, "POST", "/gmail/v1/users/me/settings/cse/identities", {
      emailAddress: "cse@example.com",
      primaryKeyPairId: "kp1",
    });
    expect(create.status).toBe(200);
    const patch = await call(
      adapter,
      "PATCH",
      "/gmail/v1/users/me/settings/cse/identities/cse@example.com",
      { primaryKeyPairId: "kp2" },
    );
    expect(patch.json.primaryKeyPairId).toBe("kp2");
    const del = await call(
      adapter,
      "DELETE",
      "/gmail/v1/users/me/settings/cse/identities/cse@example.com",
    );
    expect(del.status).toBe(204);
  });
});
