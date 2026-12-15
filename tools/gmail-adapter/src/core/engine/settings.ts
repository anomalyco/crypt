/**
 * users.settings.* semantics: imap, pop, vacation, language, autoForwarding,
 * sendAs (+ smimeInfo), filters, forwardingAddresses, delegates, cse.
 *
 * All state is stored generically through the driver's Store, so every
 * provider gets working settings endpoints for free.
 */

import type {
  AutoForwarding,
  CseIdentity,
  CseKeyPair,
  Delegate,
  Filter,
  ForwardingAddress,
  ImapSettings,
  LanguageSettings,
  PopSettings,
  SendAs,
  SmimeInfo,
  VacationSettings,
} from "../../generated/types";
import type { Doc, Store } from "../../driver";
import * as err from "../errors";
import { newOpaqueId } from "../ids";

const IMAP_DEFAULTS: ImapSettings = {
  enabled: false,
  autoExpunge: true,
  expungeBehavior: "archive",
  maxFolderSize: 0,
};

const POP_DEFAULTS: PopSettings = {
  accessWindow: "disabled",
  disposition: "leaveInInbox",
};

const VACATION_DEFAULTS: VacationSettings = {
  enableAutoReply: false,
  responseSubject: "",
  responseBodyPlainText: "",
  responseBodyHtml: "",
  restrictToContacts: false,
  restrictToDomain: false,
};

const LANGUAGE_DEFAULTS: LanguageSettings = { displayLanguage: "en" };

const AUTO_FORWARDING_DEFAULTS: AutoForwarding = { enabled: false };

function pick<T extends object>(obj: unknown, keys: (keyof T)[]): Partial<T> {
  const out: Partial<T> = {};
  const source = (obj ?? {}) as Record<string, unknown>;
  for (const k of keys) {
    if (source[k as string] !== undefined) out[k] = source[k as string] as T[keyof T];
  }
  return out;
}

export class SettingsEngine {
  constructor(
    private readonly store: Store,
    private readonly mailbox: string,
  ) {}

  private async getDoc<T>(collection: string, id: string, defaults: T): Promise<T> {
    const doc = await this.store.get(this.mailbox, collection, id);
    return doc ? ({ ...defaults, ...doc } as T) : defaults;
  }

  // -- simple settings ---------------------------------------------------------

  async getImap(): Promise<ImapSettings> {
    return this.getDoc("settings", "imap", IMAP_DEFAULTS);
  }

  async updateImap(body: unknown): Promise<ImapSettings> {
    const update = pick<ImapSettings>(body, [
      "enabled",
      "autoExpunge",
      "expungeBehavior",
      "maxFolderSize",
    ]);
    const merged = { ...(await this.getImap()), ...update };
    await this.store.put(this.mailbox, "settings", "imap", { id: "imap", ...merged });
    return merged;
  }

  async getPop(): Promise<PopSettings> {
    return this.getDoc("settings", "pop", POP_DEFAULTS);
  }

  async updatePop(body: unknown): Promise<PopSettings> {
    const update = pick<PopSettings>(body, ["accessWindow", "disposition"]);
    const merged = { ...(await this.getPop()), ...update };
    await this.store.put(this.mailbox, "settings", "pop", { id: "pop", ...merged });
    return merged;
  }

  async getVacation(): Promise<VacationSettings> {
    return this.getDoc("settings", "vacation", VACATION_DEFAULTS);
  }

  async updateVacation(body: unknown): Promise<VacationSettings> {
    const update = pick<VacationSettings>(body, [
      "enableAutoReply",
      "responseSubject",
      "responseBodyPlainText",
      "responseBodyHtml",
      "restrictToContacts",
      "restrictToDomain",
      "startTime",
      "endTime",
    ]);
    const merged = { ...(await this.getVacation()), ...update };
    await this.store.put(this.mailbox, "settings", "vacation", { id: "vacation", ...merged });
    return merged;
  }

  async getLanguage(): Promise<LanguageSettings> {
    return this.getDoc("settings", "language", LANGUAGE_DEFAULTS);
  }

  async updateLanguage(body: unknown): Promise<LanguageSettings> {
    const update = pick<LanguageSettings>(body, ["displayLanguage"]);
    if (!update.displayLanguage) {
      throw err.invalidArgument("Display language is empty or not supported.");
    }
    const merged = { ...(await this.getLanguage()), ...update };
    await this.store.put(this.mailbox, "settings", "language", { id: "language", ...merged });
    return merged;
  }

  async getAutoForwarding(): Promise<AutoForwarding> {
    return this.getDoc("settings", "autoForwarding", AUTO_FORWARDING_DEFAULTS);
  }

  async updateAutoForwarding(body: unknown): Promise<AutoForwarding> {
    const update = pick<AutoForwarding>(body, ["enabled", "emailAddress", "disposition"]);
    if (update.enabled) {
      if (!update.emailAddress) {
        throw err.invalidArgument("Auto-forwarding cannot be enabled without a forwarding address");
      }
      const fwd = await this.store.get(this.mailbox, "forwarding", update.emailAddress);
      if (!fwd) {
        throw err.failedPrecondition(
          "Auto-forwarding address must be a verified forwarding address",
        );
      }
    }
    const merged = { ...(await this.getAutoForwarding()), ...update };
    await this.store.put(this.mailbox, "settings", "autoForwarding", {
      id: "autoForwarding",
      ...merged,
    });
    return merged;
  }

  // -- sendAs --------------------------------------------------------------------

  private primarySendAs(): SendAs {
    return {
      sendAsEmail: this.mailbox,
      displayName: "",
      replyToAddress: "",
      signature: "",
      isPrimary: true,
      isDefault: true,
      treatAsAlias: false,
    };
  }

  async listSendAs(): Promise<SendAs[]> {
    const stored = await this.store.list(this.mailbox, "sendAs");
    const primaryOverride = await this.store.get(this.mailbox, "sendAs", this.mailbox);
    const primary = { ...this.primarySendAs(), ...(primaryOverride ?? {}) };
    delete (primary as Doc).id;
    const others = stored
      .filter((d) => d.sendAsEmail !== this.mailbox)
      .map((d) => {
        const { id: _id, ...rest } = d;
        return rest as SendAs;
      });
    return [primary as SendAs, ...others];
  }

  async getSendAs(sendAsEmail: string): Promise<SendAs> {
    const all = await this.listSendAs();
    const found = all.find((s) => s.sendAsEmail === sendAsEmail);
    if (!found) throw err.notFound();
    return found;
  }

  async createSendAs(body: unknown): Promise<SendAs> {
    const input = pick<SendAs>(body, [
      "sendAsEmail",
      "displayName",
      "replyToAddress",
      "signature",
      "isDefault",
      "treatAsAlias",
      "smtpMsa",
    ]);
    if (!input.sendAsEmail) throw err.invalidArgument("Invalid sendAsEmail address");
    if (input.sendAsEmail === this.mailbox) {
      throw err.invalidArgument("Cannot create a send-as alias for the primary address");
    }
    const existing = await this.store.get(this.mailbox, "sendAs", input.sendAsEmail);
    if (existing) {
      throw new err.GmailApiError(409, "aborted", "SendAs alias already exists");
    }
    const doc: SendAs & { id: string } = {
      id: input.sendAsEmail,
      sendAsEmail: input.sendAsEmail,
      displayName: input.displayName ?? "",
      replyToAddress: input.replyToAddress ?? "",
      signature: input.signature ?? "",
      isPrimary: false,
      isDefault: false,
      treatAsAlias: input.treatAsAlias ?? false,
      verificationStatus: "accepted",
      ...(input.smtpMsa ? { smtpMsa: input.smtpMsa } : {}),
    };
    await this.store.put(this.mailbox, "sendAs", doc.id, doc as unknown as Doc);
    const { id: _id, ...rest } = doc;
    return rest;
  }

  async updateSendAs(sendAsEmail: string, body: unknown, patch: boolean): Promise<SendAs> {
    const current = await this.getSendAs(sendAsEmail);
    const input = pick<SendAs>(body, [
      "displayName",
      "replyToAddress",
      "signature",
      "isDefault",
      "treatAsAlias",
      "smtpMsa",
    ]);
    void patch; // PUT and PATCH behave identically for the mutable field set
    const merged: SendAs = { ...current, ...input, sendAsEmail };
    await this.store.put(this.mailbox, "sendAs", sendAsEmail, {
      id: sendAsEmail,
      ...merged,
    } as unknown as Doc);
    if (input.isDefault === true) {
      // Only one default: clear others.
      for (const s of await this.listSendAs()) {
        if (s.sendAsEmail !== sendAsEmail && s.isDefault) {
          await this.store.put(this.mailbox, "sendAs", s.sendAsEmail!, {
            id: s.sendAsEmail,
            ...s,
            isDefault: false,
          } as unknown as Doc);
        }
      }
    }
    return merged;
  }

  async deleteSendAs(sendAsEmail: string): Promise<void> {
    if (sendAsEmail === this.mailbox) {
      throw err.invalidArgument("Cannot delete the primary send-as address");
    }
    const existing = await this.store.get(this.mailbox, "sendAs", sendAsEmail);
    if (!existing) throw err.notFound();
    await this.store.delete(this.mailbox, "sendAs", sendAsEmail);
  }

  async verifySendAs(sendAsEmail: string): Promise<void> {
    await this.getSendAs(sendAsEmail); // 404 if missing
    // Verification email flow is provider-specific; our aliases are created
    // as "accepted" (providers verify domain ownership out of band).
  }

  // -- smimeInfo -------------------------------------------------------------------

  private smimeKey(sendAsEmail: string, id: string): string {
    return `${encodeURIComponent(sendAsEmail)}/${id}`;
  }

  async listSmime(sendAsEmail: string): Promise<SmimeInfo[]> {
    await this.getSendAs(sendAsEmail);
    const docs = await this.store.list(this.mailbox, "smime");
    return docs
      .filter((d) => d.sendAsEmail === sendAsEmail)
      .map((d) => {
        const { id, isDefault, issuerCn, expiration, pem } = d as Doc & SmimeInfo;
        return {
          id: String(id).split("/").pop(),
          isDefault,
          ...(issuerCn ? { issuerCn } : {}),
          ...(expiration ? { expiration } : {}),
          ...(pem ? { pem } : {}),
        } as SmimeInfo;
      });
  }

  async getSmime(sendAsEmail: string, id: string): Promise<SmimeInfo> {
    const all = await this.listSmime(sendAsEmail);
    const found = all.find((s) => s.id === id);
    if (!found) throw err.notFound();
    return found;
  }

  async insertSmime(sendAsEmail: string, body: unknown): Promise<SmimeInfo> {
    await this.getSendAs(sendAsEmail);
    const input = pick<SmimeInfo>(body, ["pkcs12", "pem", "isDefault", "encryptedKeyPassword"]);
    if (!input.pkcs12 && !input.pem) {
      throw err.invalidArgument("Missing S/MIME certificate (pkcs12 or pem required)");
    }
    const id = newOpaqueId();
    await this.store.put(this.mailbox, "smime", this.smimeKey(sendAsEmail, id), {
      id: this.smimeKey(sendAsEmail, id),
      sendAsEmail,
      isDefault: input.isDefault ?? false,
      ...(input.pem ? { pem: input.pem } : {}),
      ...(input.pkcs12 ? { pkcs12: input.pkcs12 } : {}),
    });
    return { id, isDefault: input.isDefault ?? false, ...(input.pem ? { pem: input.pem } : {}) };
  }

  async deleteSmime(sendAsEmail: string, id: string): Promise<void> {
    await this.getSmime(sendAsEmail, id);
    await this.store.delete(this.mailbox, "smime", this.smimeKey(sendAsEmail, id));
  }

  async setDefaultSmime(sendAsEmail: string, id: string): Promise<void> {
    await this.getSmime(sendAsEmail, id);
    const docs = await this.store.list(this.mailbox, "smime");
    for (const d of docs) {
      if (d.sendAsEmail !== sendAsEmail) continue;
      const isTarget = String(d.id).endsWith(`/${id}`);
      await this.store.put(this.mailbox, "smime", String(d.id), { ...d, isDefault: isTarget });
    }
  }

  // -- filters ---------------------------------------------------------------------

  async listFilters(): Promise<Filter[]> {
    const docs = await this.store.list(this.mailbox, "filters");
    return docs.map((d) => {
      const { id, criteria, action } = d as Doc & Filter;
      return { id: String(id), criteria, action } as Filter;
    });
  }

  async getFilter(id: string): Promise<Filter> {
    const doc = await this.store.get(this.mailbox, "filters", id);
    if (!doc) throw err.notFound();
    return { id, criteria: doc.criteria, action: doc.action } as Filter;
  }

  async createFilter(body: unknown, labelExists: (id: string) => Promise<boolean>): Promise<Filter> {
    const input = (body ?? {}) as Filter;
    const criteria = input.criteria ?? {};
    const action = input.action ?? {};
    if (Object.keys(criteria).length === 0) {
      throw err.invalidArgument("Filter must have some criteria");
    }
    if (Object.keys(action).length === 0) {
      throw err.invalidArgument("Filter must have some action");
    }
    for (const l of [...(action.addLabelIds ?? []), ...(action.removeLabelIds ?? [])]) {
      if (!(await labelExists(l))) throw err.invalidArgument(`Invalid label: ${l}`);
    }
    if (action.forward) {
      const fwd = await this.store.get(this.mailbox, "forwarding", action.forward);
      if (!fwd) {
        throw err.invalidArgument("Unverified forwarding address");
      }
    }
    const id = `ANe1Bmj${newOpaqueId()}`;
    await this.store.put(this.mailbox, "filters", id, {
      id,
      criteria: criteria as Doc,
      action: action as Doc,
    });
    return { id, criteria, action };
  }

  async deleteFilter(id: string): Promise<void> {
    const doc = await this.store.get(this.mailbox, "filters", id);
    if (!doc) throw err.notFound();
    await this.store.delete(this.mailbox, "filters", id);
  }

  // -- forwardingAddresses ------------------------------------------------------------

  async listForwarding(): Promise<ForwardingAddress[]> {
    const docs = await this.store.list(this.mailbox, "forwarding");
    return docs.map((d) => ({
      forwardingEmail: String(d.forwardingEmail),
      verificationStatus: (d.verificationStatus ?? "accepted") as ForwardingAddress["verificationStatus"],
    }));
  }

  async getForwarding(email: string): Promise<ForwardingAddress> {
    const doc = await this.store.get(this.mailbox, "forwarding", email);
    if (!doc) throw err.notFound();
    return {
      forwardingEmail: email,
      verificationStatus: (doc.verificationStatus ?? "accepted") as ForwardingAddress["verificationStatus"],
    };
  }

  async createForwarding(body: unknown): Promise<ForwardingAddress> {
    const input = (body ?? {}) as ForwardingAddress;
    if (!input.forwardingEmail || !input.forwardingEmail.includes("@")) {
      throw err.invalidArgument("Invalid forwarding address");
    }
    await this.store.put(this.mailbox, "forwarding", input.forwardingEmail, {
      id: input.forwardingEmail,
      forwardingEmail: input.forwardingEmail,
      verificationStatus: "accepted",
    });
    return { forwardingEmail: input.forwardingEmail, verificationStatus: "accepted" };
  }

  async deleteForwarding(email: string): Promise<void> {
    const doc = await this.store.get(this.mailbox, "forwarding", email);
    if (!doc) throw err.notFound();
    await this.store.delete(this.mailbox, "forwarding", email);
  }

  // -- delegates -----------------------------------------------------------------------

  async listDelegates(): Promise<Delegate[]> {
    const docs = await this.store.list(this.mailbox, "delegates");
    return docs.map((d) => ({
      delegateEmail: String(d.delegateEmail),
      verificationStatus: (d.verificationStatus ?? "accepted") as Delegate["verificationStatus"],
    }));
  }

  async getDelegate(email: string): Promise<Delegate> {
    const doc = await this.store.get(this.mailbox, "delegates", email);
    if (!doc) throw err.notFound();
    return {
      delegateEmail: email,
      verificationStatus: (doc.verificationStatus ?? "accepted") as Delegate["verificationStatus"],
    };
  }

  async createDelegate(body: unknown): Promise<Delegate> {
    const input = (body ?? {}) as Delegate;
    if (!input.delegateEmail || !input.delegateEmail.includes("@")) {
      throw err.invalidArgument("Invalid delegate address");
    }
    if (input.delegateEmail === this.mailbox) {
      throw err.invalidArgument("Cannot delegate to self");
    }
    const existing = await this.store.get(this.mailbox, "delegates", input.delegateEmail);
    if (existing) {
      throw new err.GmailApiError(409, "alreadyExists", "Delegate already exists");
    }
    await this.store.put(this.mailbox, "delegates", input.delegateEmail, {
      id: input.delegateEmail,
      delegateEmail: input.delegateEmail,
      verificationStatus: "accepted",
    });
    return { delegateEmail: input.delegateEmail, verificationStatus: "accepted" };
  }

  async deleteDelegate(email: string): Promise<void> {
    const doc = await this.store.get(this.mailbox, "delegates", email);
    if (!doc) throw err.notFound();
    await this.store.delete(this.mailbox, "delegates", email);
  }

  // -- CSE (client-side encryption) ------------------------------------------------------

  async listCseIdentities(): Promise<CseIdentity[]> {
    const docs = await this.store.list(this.mailbox, "cseIdentities");
    return docs.map((d) => {
      const { id: _id, ...rest } = d;
      return rest as CseIdentity;
    });
  }

  async getCseIdentity(emailAddress: string): Promise<CseIdentity> {
    const doc = await this.store.get(this.mailbox, "cseIdentities", emailAddress);
    if (!doc) throw err.notFound();
    const { id: _id, ...rest } = doc;
    return rest as CseIdentity;
  }

  async createCseIdentity(body: unknown): Promise<CseIdentity> {
    const input = pick<CseIdentity>(body, ["emailAddress", "primaryKeyPairId", "signAndEncryptKeyPairs"]);
    if (!input.emailAddress) throw err.invalidArgument("Invalid emailAddress");
    await this.store.put(this.mailbox, "cseIdentities", input.emailAddress, {
      id: input.emailAddress,
      ...input,
    } as Doc);
    return input as CseIdentity;
  }

  async patchCseIdentity(emailAddress: string, body: unknown): Promise<CseIdentity> {
    const current = await this.getCseIdentity(emailAddress);
    const input = pick<CseIdentity>(body, ["primaryKeyPairId", "signAndEncryptKeyPairs"]);
    const merged = { ...current, ...input, emailAddress };
    await this.store.put(this.mailbox, "cseIdentities", emailAddress, {
      id: emailAddress,
      ...merged,
    } as Doc);
    return merged;
  }

  async deleteCseIdentity(emailAddress: string): Promise<void> {
    const doc = await this.store.get(this.mailbox, "cseIdentities", emailAddress);
    if (!doc) throw err.notFound();
    await this.store.delete(this.mailbox, "cseIdentities", emailAddress);
  }

  async listCseKeypairs(): Promise<CseKeyPair[]> {
    const docs = await this.store.list(this.mailbox, "cseKeypairs");
    return docs.map((d) => {
      const { id: _id, ...rest } = d;
      return rest as CseKeyPair;
    });
  }

  async getCseKeypair(keyPairId: string): Promise<CseKeyPair> {
    const doc = await this.store.get(this.mailbox, "cseKeypairs", keyPairId);
    if (!doc) throw err.notFound();
    const { id: _id, ...rest } = doc;
    return rest as CseKeyPair;
  }

  async createCseKeypair(body: unknown): Promise<CseKeyPair> {
    const input = pick<CseKeyPair>(body, ["pkcs7", "privateKeyMetadata"]);
    const keyPairId = newOpaqueId();
    const doc: CseKeyPair = {
      keyPairId,
      enablementState: "enabled",
      ...(input.pkcs7 ? { pkcs7: input.pkcs7 } : {}),
      ...(input.privateKeyMetadata ? { privateKeyMetadata: input.privateKeyMetadata } : {}),
    };
    await this.store.put(this.mailbox, "cseKeypairs", keyPairId, { id: keyPairId, ...doc } as Doc);
    return doc;
  }

  async setCseKeypairState(
    keyPairId: string,
    state: "enabled" | "disabled",
    now: number,
  ): Promise<CseKeyPair> {
    const current = await this.getCseKeypair(keyPairId);
    const updated: CseKeyPair = {
      ...current,
      enablementState: state,
      ...(state === "disabled" ? { disableTime: new Date(now).toISOString() } : {}),
    };
    if (state === "enabled") delete updated.disableTime;
    await this.store.put(this.mailbox, "cseKeypairs", keyPairId, {
      id: keyPairId,
      ...updated,
    } as Doc);
    return updated;
  }

  async obliterateCseKeypair(keyPairId: string): Promise<void> {
    const current = await this.getCseKeypair(keyPairId);
    if (current.enablementState !== "disabled") {
      throw err.failedPrecondition("Key pair must be disabled for 30 days before obliteration");
    }
    await this.store.delete(this.mailbox, "cseKeypairs", keyPairId);
  }
}
