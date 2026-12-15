// Provider-neutral mail model. Adapters for Gmail, Outlook, iCloud, IMAP and
// Nightmail map into these shapes; the UI never branches on provider.

export type Provider = "gmail" | "outlook" | "icloud" | "imap" | "nightmail";

/** How an account files mail: one folder per thread, or any number of labels. */
export type Filing = "folders" | "labels";

export interface Account {
  id: string;
  /** Name the person gave the account, shown in tooltips and the reader. */
  name: string;
  address: string;
  ownerName: string;
  provider: Provider;
  filing: Filing;
  /** Account mark fill; one of the eight marker colours. */
  mark: string;
}

export type MailboxRole = "inbox" | "archive" | "trash" | "custom";

export interface Mailbox {
  id: string;
  accountId: string;
  name: string;
  role: MailboxRole;
  /** Provider label colour, shown only as a small square inside the chip. */
  color?: string;
}

export interface Address {
  name: string;
  email: string;
}

export interface Attachment {
  id: string;
  name: string;
  size: number;
}

export interface Invite {
  title: string;
  start: number;
  end: number;
  location: string;
}

export type Body = { kind: "plain"; text: string } | { kind: "html"; html: string };

export interface Message {
  id: string;
  from: Address;
  to: Address[];
  cc: Address[];
  date: number;
  body: Body;
  /** Earlier message text quoted under this one, folded by default. */
  quoted?: { attribution: string; text: string };
  attachments: Attachment[];
  invite?: Invite;
  /** Plain-text preview, precomputed once. */
  preview: string;
}

/**
 * What kind of mail a thread is. In the real app the core classifies this;
 * views only ever query it.
 */
export type Category =
  | "people"
  | "receipts"
  | "deliveries"
  | "newsletters"
  | "notifications"
  | "promotions"
  | "social";

export interface Thread {
  id: string;
  accountId: string;
  subject: string;
  messages: Message[];
  /** Folder accounts hold exactly one mailbox id; label accounts any number. */
  mailboxIds: string[];
  category: Category;
  /** Colleague at the account's own organisation. */
  team: boolean;
  unread: boolean;
  starred: boolean;
  lastDate: number;
  hasAttachments: boolean;
  hasInvite: boolean;
}

export interface MailData {
  accounts: Account[];
  mailboxes: Mailbox[];
  threads: Thread[];
  me: Address;
}
