import type { Account, Address, Mailbox } from "../model/types";

// Everything here is invented. Domains use the reserved .example TLD.

export const owner = "Jordan Ellis";

export const accounts: Account[] = [
  {
    id: "personal",
    name: "Personal",
    address: "jordan.ellis@postbox.example",
    ownerName: owner,
    provider: "gmail",
    filing: "labels",
    mark: "#1a68bf",
  },
  {
    id: "work",
    name: "Work",
    address: "jordan@fieldnote.example",
    ownerName: owner,
    provider: "outlook",
    filing: "folders",
    mark: "#04764c",
  },
  {
    id: "family",
    name: "Family",
    address: "jellis@cloudbox.example",
    ownerName: owner,
    provider: "icloud",
    filing: "folders",
    mark: "#b03b72",
  },
  {
    id: "club",
    name: "Rowing club",
    address: "secretary@riverside-rowing.example",
    ownerName: owner,
    provider: "imap",
    filing: "folders",
    mark: "#a94620",
  },
  {
    id: "studio",
    name: "Studio",
    address: "jordan@ellis-studio.example",
    ownerName: owner,
    provider: "nightmail",
    filing: "labels",
    mark: "#5c5cbe",
  },
];

type MailboxSeed = [id: string, name: string, role: Mailbox["role"], color?: string];

const mailboxSeeds: Record<string, MailboxSeed[]> = {
  personal: [
    ["inbox", "Inbox", "inbox"],
    ["archive", "All mail", "archive"],
    ["trash", "Trash", "trash"],
    ["travel", "Travel", "custom", "#017382"],
    ["home", "Home", "custom", "#62691b"],
    ["family", "Family", "custom", "#b03b72"],
    ["money", "Money", "custom", "#a94620"],
  ],
  work: [
    ["inbox", "Inbox", "inbox"],
    ["archive", "Archive", "archive"],
    ["trash", "Deleted items", "trash"],
    ["hiring", "Hiring", "custom"],
    ["larkspur", "Larkspur", "custom"],
    ["builds", "Builds", "custom"],
  ],
  family: [
    ["inbox", "Inbox", "inbox"],
    ["archive", "Archive", "archive"],
    ["trash", "Trash", "trash"],
    ["school", "School", "custom"],
    ["house", "House", "custom"],
  ],
  club: [
    ["inbox", "INBOX", "inbox"],
    ["archive", "Archive", "archive"],
    ["trash", "Trash", "trash"],
    ["committee", "Committee", "custom"],
  ],
  studio: [
    ["inbox", "Inbox", "inbox"],
    ["archive", "All mail", "archive"],
    ["trash", "Trash", "trash"],
    ["clients", "Clients", "custom", "#5c5cbe"],
    ["invoices", "Invoices", "custom", "#04764c"],
  ],
};

export const mailboxes: Mailbox[] = Object.entries(mailboxSeeds).flatMap(([accountId, seeds]) =>
  seeds.map(([id, name, role, color]) => ({
    id: `${accountId}:${id}`,
    accountId,
    name: role === "inbox" ? "Inbox" : name,
    role,
    ...(color ? { color } : {}),
  })),
);

export function mailboxId(accountId: string, key: string): string {
  return `${accountId}:${key}`;
}

export const people = {
  // Work, Fieldnote
  priya: { name: "Priya Raman", email: "priya@fieldnote.example" },
  marcus: { name: "Marcus Bell", email: "marcus@fieldnote.example" },
  hana: { name: "Hana Sato", email: "hana@fieldnote.example" },
  tomas: { name: "Tomás Ortega", email: "tomas@fieldnote.example" },
  grace: { name: "Grace Liu", email: "grace@fieldnote.example" },
  dev: { name: "Dev Malhotra", email: "dev@fieldnote.example" },
  ines: { name: "Inês Duarte", email: "ines@fieldnote.example" },
  olu: { name: "Olu Adeyemi", email: "olu@fieldnote.example" },
  kemi: { name: "Kemi Adebayo", email: "kemi.adebayo@larkspur.example" },
  felix: { name: "Felix Brandauer", email: "felix@quarrylegal.example" },
  noor: { name: "Noor Haddad", email: "noor@haddad.example" },
  // Personal
  ana: { name: "Ana Ruiz", email: "ana.ruiz@postbox.example" },
  sam: { name: "Sam Whitaker", email: "samw@lumen.example" },
  leah: { name: "Leah Goldberg", email: "leah.goldberg@postbox.example" },
  kofi: { name: "Kofi Mensah", email: "kofi@mensah.example" },
  maya: { name: "Maya Chen", email: "maya.chen@postbox.example" },
  ben: { name: "Ben Ellis", email: "ben.ellis@postbox.example" },
  carol: { name: "Carol Ellis", email: "carol.ellis@oldmail.example" },
  nora: { name: "Nora Lindqvist", email: "nora@lindqvist-lettings.example" },
  yusuf: { name: "Yusuf Kaya", email: "yusuf.kaya@postbox.example" },
  tara: { name: "Tara Quinn", email: "frontdesk@elmstreetdental.example" },
  // Family
  sasha: { name: "Sasha Ellis", email: "sasha@cloudbox.example" },
  anjali: { name: "Anjali Patel", email: "office@hillside-primary.example" },
  danny: { name: "Danny Reyes", email: "danny.reyes@cloudbox.example" },
  ruth: { name: "Ruth Morgan", email: "ruth.morgan@oldmail.example" },
  // Rowing club
  fergus: { name: "Fergus Doyle", email: "captain@riverside-rowing.example" },
  rita: { name: "Rita Okoye", email: "treasurer@riverside-rowing.example" },
  henrik: { name: "Henrik Aas", email: "coach@riverside-rowing.example" },
  lucy: { name: "Lucy Brennan", email: "lucy.brennan@postbox.example" },
  // Studio clients
  juliet: { name: "Juliet Marsh", email: "juliet@wrenandfox.example" },
  theo: { name: "Theo Brandt", email: "theo@brandtcycles.example" },
  amara: { name: "Amara Nwosu", email: "amara@nwosu-architects.example" },
  oskar: { name: "Oskar Feld", email: "oskar@inkwellprint.example" },
} satisfies Record<string, Address>;

export type PersonId = keyof typeof people;
