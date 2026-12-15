import type { Account, Address, Attachment, Body, MailData, Message, Thread } from "../model/types";
import { automatedThreads } from "./automated";
import { scripts } from "./conversations";
import { accounts, mailboxes, mailboxId, owner, people } from "./directory";
import { createRandom } from "./random";

const HOUR = 3_600_000;

export function htmlToText(html: string): string {
  return html
    .replace(/<style[\s\S]*?<\/style>/gi, " ")
    .replace(/<br\s*\/?>/gi, "\n")
    .replace(/<\/(p|div|tr|h\d|li|ul|ol|table)>/gi, "\n")
    .replace(/<\/(td|th)>/gi, " ")
    .replace(/<[^>]+>/g, "")
    .replace(/&nbsp;/g, " ")
    .replace(/&amp;/g, "&")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&#39;/g, "'")
    .replace(/[ \t]+/g, " ")
    .replace(/\s*\n\s*/g, "\n")
    .trim();
}

function bodyText(body: Body): string {
  return body.kind === "plain" ? body.text : htmlToText(body.html);
}

function preview(body: Body): string {
  return bodyText(body).replace(/\s+/g, " ").slice(0, 220);
}

const domain = (email: string) => email.slice(email.indexOf("@") + 1);
const firstName = (name: string) => name.split(" ")[0] ?? name;

function attribution(date: number, from: Address): string {
  const day = new Date(date).toLocaleDateString("en-GB", { day: "numeric", month: "short" });
  return `On ${day}, ${firstName(from.name)} wrote:`;
}

function mailboxesFor(account: Account, box: string | undefined, labels: string[] | undefined): string[] {
  if (account.filing === "folders") return [mailboxId(account.id, box ?? "inbox")];
  const ids = box === "archive" ? [] : [mailboxId(account.id, "inbox")];
  for (const label of labels ?? []) ids.push(mailboxId(account.id, label));
  return ids;
}

function files(threadId: string, index: number, list: Array<[string, number]> | undefined): Attachment[] {
  return (list ?? []).map(([name, kb], i) => ({ id: `${threadId}-m${index}-a${i}`, name, size: kb * 1024 }));
}

/**
 * Builds the synthetic mailbox. Content and order are fixed by the seed;
 * dates are offsets from `now` so "Today" always has mail in it.
 */
export function generateMail(now: number, seed = 20261125): MailData {
  const rnd = createRandom(seed);
  const accountById = new Map(accounts.map((a) => [a.id, a]));
  const threads: Thread[] = [];
  let counter = 0;

  for (const script of scripts) {
    const account = accountById.get(script.account)!;
    const me: Address = { name: owner, email: account.address };
    const id = `t${String(++counter).padStart(3, "0")}`;
    const resolve = (p: string): Address => (p === "me" ? me : people[p as keyof typeof people]);
    const everyone = new Set<string>();
    for (const m of script.msgs) {
      everyone.add(m.from);
      for (const t of m.to ?? []) everyone.add(t);
    }
    everyone.add("me");

    const dates: number[] = [];
    let t = now - script.at * HOUR;
    for (let i = script.msgs.length - 1; i >= 0; i--) {
      dates[i] = t;
      t -= (script.at > 48 ? rnd.int(2, 30) : rnd.int(1, 6) * 0.35) * HOUR;
    }

    const messages: Message[] = script.msgs.map((m, i) => {
      const from = resolve(m.from);
      const to = (m.to ?? [...everyone].filter((p) => p !== m.from)).filter((p) => p !== m.from).map(resolve);
      const body: Body = m.html ? { kind: "html", html: m.html } : { kind: "plain", text: m.text ?? "" };
      const prev = i > 0 ? script.msgs[i - 1] : undefined;
      const date = dates[i]!;
      const message: Message = {
        id: `${id}-m${i}`,
        from,
        to,
        cc: (m.cc ?? []).map(resolve),
        date,
        body,
        attachments: files(id, i, m.files),
        preview: preview(body),
      };
      if (prev) {
        const prevFrom = resolve(prev.from);
        message.quoted = { attribution: attribution(dates[i - 1]!, prevFrom), text: prev.text ?? htmlToText(prev.html ?? "") };
      }
      if (m.invite) {
        const day = new Date(now);
        day.setHours(0, 0, 0, 0);
        day.setDate(day.getDate() + m.invite.inDays);
        day.setHours(m.invite.hour, m.invite.minute);
        message.invite = {
          title: m.invite.title,
          start: day.getTime(),
          end: day.getTime() + m.invite.minutes * 60_000,
          location: m.invite.location,
        };
        message.attachments.push({ id: `${id}-m${i}-ics`, name: "invite.ics", size: 2048 });
      }
      return message;
    });

    const ownDomain = domain(account.address);
    threads.push({
      id,
      accountId: account.id,
      subject: script.subject,
      messages,
      mailboxIds: mailboxesFor(account, script.box, script.labels),
      category: "people",
      team: messages.some((m) => m.from.email !== me.email && domain(m.from.email) === ownDomain),
      unread: script.unread ?? false,
      starred: script.starred ?? false,
      lastDate: messages[messages.length - 1]!.date,
      hasAttachments: messages.some((m) => m.attachments.length > 0),
      hasInvite: messages.some((m) => m.invite),
    });
  }

  // Ages are drawn per category and handed out in generation order, so a
  // sender that repeats (weekly promotions, daily digests) is spread over time.
  const autos = automatedThreads(rnd, now);
  const ages = new Map<string, number[]>();
  for (const auto of autos) {
    const list = ages.get(auto.category) ?? [];
    list.push(Math.max(0.15, 1440 * rnd.next() ** 1.6));
    ages.set(auto.category, list);
  }
  for (const list of ages.values()) list.sort((a, b) => a - b);
  const taken = new Map<string, number>();

  for (const auto of autos) {
    const account = accountById.get(auto.account)!;
    const id = `t${String(++counter).padStart(3, "0")}`;
    const n = taken.get(auto.category) ?? 0;
    taken.set(auto.category, n + 1);
    const ageHours = ages.get(auto.category)![n]!;
    const me: Address = { name: owner, email: account.address };
    let t = now - ageHours * HOUR;
    const dates: number[] = [];
    for (let i = auto.messages.length - 1; i >= 0; i--) {
      dates[i] = t;
      t -= rnd.int(1, 12) * 0.5 * HOUR;
    }
    const messages: Message[] = auto.messages.map((m, i) => ({
      id: `${id}-m${i}`,
      from: m.from,
      to: [me],
      cc: [],
      date: dates[i]!,
      body: m.body,
      attachments: files(id, i, m.files),
      preview: preview(m.body),
    }));
    const unreadChance = ageHours < 24 ? 0.75 : ageHours < 72 ? 0.5 : ageHours < 168 ? 0.3 : 0.06;
    let box = auto.box;
    if (!box || box === "inbox") {
      const archiveChance = ageHours > 336 ? 0.55 : ageHours > 72 ? 0.2 : 0.04;
      if (rnd.chance(archiveChance)) box = "archive";
    }
    const labels =
      account.filing === "labels" && auto.category === "receipts" && rnd.chance(0.5) ? ["money"] : auto.labels;
    threads.push({
      id,
      accountId: account.id,
      subject: auto.subject,
      messages,
      mailboxIds: mailboxesFor(account, box, account.id === "studio" && auto.category === "receipts" ? ["invoices"] : labels),
      category: auto.category,
      team: false,
      unread: rnd.chance(unreadChance),
      starred: rnd.chance(0.03),
      lastDate: messages[messages.length - 1]!.date,
      hasAttachments: messages.some((m) => m.attachments.length > 0),
      hasInvite: false,
    });
  }

  threads.sort((a, b) => b.lastDate - a.lastDate);
  return { accounts, mailboxes, threads, me: { name: owner, email: accounts[0]!.address } };
}
