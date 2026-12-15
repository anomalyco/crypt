import type { Address, Body, Category } from "../model/types";
import { deliveryHtml, newsletterHtml, promoHtml, receiptHtml, socialHtml, type Story } from "./html";
import type { Random } from "./random";

// Machine-sent mail for the stacks: receipts, deliveries, newsletters,
// developer notifications, promotions and social. All senders are invented.

export interface AutoMessage {
  from: Address;
  body: Body;
  files?: Array<[string, number]>;
}

export interface AutoThread {
  account: string;
  category: Category;
  subject: string;
  messages: AutoMessage[];
  /** Folder key for folder accounts; archive keeps it out of the inbox. */
  box?: string;
  labels?: string[];
}

const plain = (text: string): Body => ({ kind: "plain", text });
const html = (markup: string): Body => ({ kind: "html", html: markup });

function dateText(daysAgo: number, now: number): string {
  return new Date(now - daysAgo * 86_400_000).toLocaleDateString("en-GB", {
    day: "numeric",
    month: "long",
    year: "numeric",
  });
}

const merchants = [
  { name: "Harbor Coffee Co.", initial: "H", color: "#6b4423", email: "receipts@harborcoffee.example", account: "personal",
    items: [["Flat white", 2, 3.4], ["Cardamom bun", 1, 3.2], ["House blend, 250 g", 1, 9.5], ["Oat cortado", 1, 3.1]] as const },
  { name: "Northwind Grocer", initial: "N", color: "#2f6b3a", email: "orders@northwind.example", account: "family",
    items: [["Sourdough loaf", 1, 3.8], ["Free-range eggs, 12", 1, 4.2], ["Whole milk, 2 l", 2, 1.65], ["Apples, 1 kg", 1, 2.4], ["Basmati rice, 1 kg", 1, 3.1], ["Tinned tomatoes", 4, 0.85]] as const },
  { name: "Pinecone Books", initial: "P", color: "#1f5f5b", email: "hello@pineconebooks.example", account: "personal",
    items: [["Salt and Distance (paperback)", 1, 10.99], ["The Lighthouse Keeper's Almanac", 1, 14.99], ["Gift wrap", 1, 2]] as const },
  { name: "Kiln Hardware", initial: "K", color: "#9a3d12", email: "orders@kilnhardware.example", account: "family",
    items: [["Wood screws, 200 pack", 1, 6.5], ["Wall plugs, mixed", 1, 3.2], ["Sanding block", 2, 2.75], ["Exterior paint, 2.5 l", 1, 28]] as const },
  { name: "Tandem Rides", initial: "T", color: "#1b1f24", email: "receipts@tandemrides.example", account: "personal",
    items: [["Ride, 6.2 km", 1, 11.4], ["Booking fee", 1, 1.5]] as const },
  { name: "Pagewell", initial: "P", color: "#0f766e", email: "billing@pagewell.example", account: "studio",
    items: [["Studio plan, monthly", 1, 18], ["Extra site", 2, 4]] as const },
  { name: "Skyway Rail", initial: "S", color: "#a31d3a", email: "tickets@skywayrail.example", account: "work",
    items: [["Off-peak return", 1, 46.3], ["Seat reservation", 1, 0]] as const },
  { name: "Driftwood Hotels", initial: "D", color: "#0e6a80", email: "stay@driftwoodhotels.example", account: "work",
    items: [["Standard double, 2 nights", 1, 178], ["Breakfast", 2, 14]] as const },
];

const bills = [
  { name: "Lumen Energy", initial: "L", color: "#b45309", email: "statements@lumenenergy.example", account: "family", what: "energy statement" },
  { name: "Cobalt Mobile", initial: "C", color: "#1d4ed8", email: "billing@cobaltmobile.example", account: "personal", what: "phone bill" },
  { name: "Sparrow Streaming", initial: "S", color: "#6d28d9", email: "account@sparrowstreaming.example", account: "personal", what: "membership receipt" },
];

function receipts(rnd: Random, count: number, now: number): AutoThread[] {
  const out: AutoThread[] = [];
  for (let i = 0; i < count; i++) {
    if (i % 4 === 3) {
      const b = bills[(i >> 2) % bills.length]!;
      const amount = 20 + rnd.int(0, 9000) / 100;
      const month = new Date(now - rnd.int(0, 50) * 86_400_000).toLocaleDateString("en-GB", { month: "long" });
      out.push({
        account: b.account,
        category: "receipts",
        subject: `Your ${month} ${b.what}`,
        messages: [
          {
            from: { name: b.name, email: b.email },
            body: plain(
              `Hi Jordan,\n\nYour ${month} ${b.what} is ready. The total is £${amount.toFixed(2)} and will be collected by direct debit on the 1st.\n\nYou can see the full breakdown in your account.\n\n${b.name}`,
            ),
            files: [[`${b.name.toLowerCase().replaceAll(" ", "-")}-${month.toLowerCase()}.pdf`, rnd.int(60, 220)]],
          },
        ],
      });
      continue;
    }
    const m = merchants[i % merchants.length]!;
    const n = rnd.int(1, Math.min(4, m.items.length));
    const start = rnd.int(0, m.items.length - n);
    const items = m.items.slice(start, start + n).map(([name, qty, price]) => [name, qty, price] as [string, number, number]);
    const ref = `Order ${rnd.int(10000, 99999)}`;
    out.push({
      account: m.account,
      category: "receipts",
      subject: rnd.chance(0.5) ? `Your receipt from ${m.name}` : `${ref} confirmed`,
      messages: [
        {
          from: { name: m.name, email: m.email },
          body: html(
            receiptHtml({
              merchant: m.name,
              initial: m.initial,
              color: m.color,
              heading: "Thanks for your order",
              reference: ref,
              dateText: dateText(rnd.int(0, 1), now),
              items,
              ...(m.account === "family" ? { shipping: 3.5 } : {}),
              address: "Jordan Ellis<br>14 Alder Row<br>Northfield",
              darkStyles: m.name === "Harbor Coffee Co." || m.name === "Pagewell",
            }),
          ),
        },
      ],
    });
  }
  return out;
}

const couriers = [
  { name: "Parcelpath", initial: "P", color: "#c2410c", email: "updates@parcelpath.example" },
  { name: "Swift Courier", initial: "S", color: "#0369a1", email: "tracking@swiftcourier.example" },
];
const shipped = ["Pinecone Books", "Kiln Hardware", "Atlas Outdoor", "Harbor Coffee Co.", "Brightloom Textiles"];

function deliveries(rnd: Random, count: number): AutoThread[] {
  const out: AutoThread[] = [];
  for (let i = 0; i < count; i++) {
    const c = couriers[i % couriers.length]!;
    const shop = rnd.pick(shipped);
    const step = rnd.pick([1, 2, 2, 3, 3]);
    const tracking = `${c.initial}${rnd.int(100000000, 999999999)}`;
    const window = `${rnd.pick(["8:00", "10:00", "12:00", "14:00"])} and ${rnd.pick(["14:00", "16:00", "18:00"])}`;
    const headline =
      step === 1
        ? `Your ${shop} order has shipped`
        : step === 2
          ? "Your parcel is out for delivery"
          : "Delivered";
    const detail =
      step === 1
        ? `It should arrive within 2 working days. We'll email you on the day with a delivery window.`
        : step === 2
          ? `Your parcel from ${shop} will arrive today between ${window}.`
          : `Your parcel from ${shop} was left ${rnd.pick(["with a neighbour at number 12", "in your safe place", "at the front door", "in the porch"])}.`;
    const subject =
      step === 1 ? `Shipped: your ${shop} order` : step === 2 ? `Arriving today between ${window}` : `Delivered: your parcel from ${shop}`;
    out.push({
      account: i % 5 === 4 ? "family" : "personal",
      category: "deliveries",
      subject,
      messages: [
        {
          from: { name: c.name, email: c.email },
          body: rnd.chance(0.75)
            ? html(deliveryHtml({ courier: c.name, initial: c.initial, color: c.color, headline, detail, step, tracking }))
            : plain(`${headline}\n\n${detail}\n\nTracking number: ${tracking}\nhttps://track.example/${tracking}\n\n${c.name}`),
        },
      ],
    });
  }
  return out;
}

interface Publication {
  name: string;
  email: string;
  account: string;
  kind: "white" | "warm" | "dark" | "plain" | "tide";
  slug: string;
  intro: string[];
  stories: Story[];
}

const publications: Publication[] = [
  {
    name: "The Weekly Loom",
    email: "letters@weeklyloom.example",
    account: "studio",
    kind: "white",
    slug: "weeklyloom",
    intro: [
      "This week: tools that last, a studio built from shipping crates, and why the best signage says less.",
      "A short one this week, with three things worth your time.",
      "Notes on making things slowly, and well.",
    ],
    stories: [
      { title: "The case for boring tools", text: "A furniture maker on why she has used the same hand plane for twenty years, and what it taught her about software she doesn't have to think about." },
      { title: "Signs that say less", text: "A transit authority cut the words on its station signs by half. Journey times to the right platform dropped, and complaints did too." },
      { title: "A studio made of crates", text: "Two illustrators built a workspace out of reclaimed shipping crates. The floor plan, the light, and the one thing they'd change." },
      { title: "Drawing every day for a year", text: "What a daily sketch habit does to your line after 365 days, with a page from every month." },
      { title: "Margins are a feature", text: "Book designers have argued about margins for centuries. A short history of why the empty space is doing most of the work." },
      { title: "The quiet return of letterpress", text: "Small print shops are busier than they have been in decades. We visited three of them." },
    ],
  },
  {
    name: "Morning Tide",
    email: "digest@morningtide.example",
    account: "personal",
    kind: "tide",
    slug: "morningtide",
    intro: ["Good morning. Here's what you need to know today.", "Good morning. Five minutes, five stories.", "Good morning. A calmer news day, for once."],
    stories: [
      { title: "River path reopens after repairs", text: "The towpath between the old mill and the boathouse is open again after eight weeks of flood repairs, with a new surface and better lighting." },
      { title: "Night buses to run all week", text: "The council confirmed night buses will run seven days a week from January, after a trial on weekends doubled late-evening ridership." },
      { title: "Library extends weekend hours", text: "The central library will open until 8 pm on Saturdays from next month, funded by a local trust." },
      { title: "A record year for the allotments", text: "The waiting list for allotments is the shortest in a decade after the town opened forty new plots by the railway." },
      { title: "Winter markets return", text: "The covered market will host food and craft stalls every Sunday in December, with a new section for local makers." },
      { title: "School streets scheme expands", text: "Six more streets near primary schools will close to through traffic at drop-off and pick-up times from the spring." },
    ],
  },
  {
    name: "The Long Table",
    email: "kitchen@longtable.example",
    account: "personal",
    kind: "warm",
    slug: "longtable",
    intro: ["Soup season is here. Three recipes and one strong opinion about bread.", "This week's table: cheap, warming, and mostly one pot.", "A menu for eight people that you can mostly make the day before."],
    stories: [
      { title: "White bean and greens soup", text: "Twenty-five minutes, one pot, and better the next day. The secret is a parmesan rind and more olive oil than you think." },
      { title: "Bread you can make on a weeknight", text: "No starter, no kneading, no stand mixer. Mix it before work, bake it when you get home." },
      { title: "The only roast potato method", text: "Parboil, rough them up, and get the fat hotter than feels reasonable. Everything else is commentary." },
      { title: "A winter salad that isn't sad", text: "Shaved fennel, blood orange, toasted hazelnuts and a sharp dressing. It makes the rest of the meal feel lighter." },
      { title: "Lentils, three ways", text: "One bag of lentils, three dinners: a dal, a warm salad, and a ragù that no one will guess is vegetarian." },
      { title: "Hosting without the panic", text: "A make-ahead plan for a dinner for eight, with a timeline you can stick on the fridge." },
    ],
  },
  {
    name: "Typeset",
    email: "issue@typeset.example",
    account: "studio",
    kind: "dark",
    slug: "typeset",
    intro: ["Issue notes on letters, spacing and screens.", "This week we look at numerals, and why yours might be lying.", "Three typefaces, one question: what makes text feel calm?"],
    stories: [
      { title: "Tabular or proportional?", text: "Columns of numbers want every digit the same width. Paragraphs don't. A field guide to choosing per context." },
      { title: "The trouble with all caps", text: "Mixed case is read by word shape. Capitals turn every word into a rectangle, which is why road signs stopped using them." },
      { title: "Line length, measured", text: "We set the same essay at 45, 65 and 95 characters per line and asked 200 readers which they finished." },
      { title: "Optical sizes explained", text: "Why the same typeface looks different at 9 px and 72 px, and how variable fonts finally made it easy." },
      { title: "Underlines that respect descenders", text: "Skip-ink, offsets and thickness from the font's own metrics. Small details, large difference." },
      { title: "Designing for low vision", text: "Character shapes that can't be confused, generous spacing, and text that grows when someone asks it to." },
    ],
  },
  {
    name: "Quiet Hours",
    email: "essay@quiethours.example",
    account: "personal",
    kind: "plain",
    slug: "quiethours",
    intro: [""],
    stories: [
      { title: "On leaving things unfinished", text: "There is a drawer in my kitchen that has been broken for two years. I have decided this is fine. Not every broken thing is a task; some are just part of the house now, like the stair that creaks or the window that sticks in August. The trick, I think, is knowing which ones are which." },
      { title: "The walk to the station", text: "For six years I walked the same twelve minutes to the station. I knew which gate the cat sat on, which house had the loud dog, and the exact puddle that formed after rain. When we moved, I missed the walk more than the house." },
      { title: "Letters I didn't send", text: "I found a box of letters I wrote at nineteen and never posted. Reading them now is like overhearing a stranger who happens to have my handwriting. I've decided to post one of them, thirty years late." },
      { title: "A small defence of routine", text: "People talk about routine as if it were a cage. Mine feels more like a handrail. On the days when everything else is uncertain, I still know what I'll have for breakfast." },
    ],
  },
  {
    name: "Ferrous Weekly",
    email: "news@ferrousweekly.example",
    account: "work",
    kind: "white",
    slug: "ferrousweekly",
    intro: ["The week in systems programming, compiled by volunteers.", "Releases, talks and a few good long reads.", "A quieter week, with one big release."],
    stories: [
      { title: "Async cancellation without tears", text: "A walkthrough of structured concurrency patterns that make cancelling a task safe by construction, with examples from three production codebases." },
      { title: "Faster builds with smaller crates", text: "One team split a 200,000-line crate into twenty and cut incremental build times by 60%. What worked, and what didn't." },
      { title: "Sans-I/O state machines", text: "Why protocol code is easier to test when it never touches a socket, and how to structure it that way from the start." },
      { title: "Error types people can read", text: "A proposal for error enums that carry enough context to act on, without a stack of wrappers." },
      { title: "Profiling allocation in a mail parser", text: "Tracking down a 3x slowdown to a single clone inside a hot loop, with flame graphs." },
      { title: "Release notes: the year in review", text: "Twelve months of language and tooling improvements, summarised in one page." },
    ],
  },
];

function newsletters(rnd: Random, count: number, now: number): AutoThread[] {
  const out: AutoThread[] = [];
  for (let i = 0; i < count; i++) {
    const p = publications[i % publications.length]!;
    const number = 140 + Math.floor(i / publications.length);
    const first = rnd.int(0, p.stories.length - 1);
    const picked = [0, 1, 2].map((k) => p.stories[(first + k * 2) % p.stories.length]!);
    const lead = picked[0]!;
    const issue = `Issue ${number} · ${dateText(0, now - i * 86_400_000 * 1.6)}`;
    if (p.kind === "plain") {
      out.push({
        account: p.account,
        category: "newsletters",
        subject: lead.title,
        messages: [
          {
            from: { name: p.name, email: p.email },
            body: plain(`${lead.title}\n\n${lead.text}\n\nThanks for reading. If someone forwarded this to you, you can subscribe at https://${p.slug}.example.\n\n—\n${p.name}, issue ${number}`),
          },
        ],
      });
      continue;
    }
    const looks = {
      white: { background: "#ffffff", ink: "#1b1b1b", muted: "#6f6f6f", rule: "#e6e6e6", accent: "#1d5fbf", serif: p.slug === "weeklyloom" },
      warm: { background: "#f4eee3", ink: "#2b2118", muted: "#7a6a58", rule: "#e2d6c3", accent: "#9a3412", serif: true },
      dark: { background: "#16181b", ink: "#ecebe8", muted: "#9b9a96", rule: "#2c2e31", accent: "#f0b45a", serif: false },
      tide: { background: "#ffffff", ink: "#16212c", muted: "#5d6b78", rule: "#e3e8ec", accent: "#0b63b5", serif: false },
    }[p.kind];
    out.push({
      account: p.account,
      category: "newsletters",
      subject: p.kind === "tide" ? `${lead.title}, and more` : `${p.name} ${number}: ${lead.title}`,
      messages: [
        {
          from: { name: p.name, email: p.email },
          body: html(
            newsletterHtml({
              name: p.name,
              issue,
              ...looks,
              intro: rnd.pick(p.intro),
              stories: picked,
              slug: p.slug,
              darkStyles: p.kind === "tide",
            }),
          ),
        },
      ],
    });
  }
  return out;
}

const repos = ["fieldnote/atlas", "fieldnote/atlas-android", "fieldnote/sync-core", "fieldnote/web"];
const pulls = [
  ["Fix flaky offline merge test", "Pins the clock in the merge fixture and removes the retry wrapper that was hiding the failure."],
  ["Batch sync uploads in groups of 50", "Cuts round trips for large notebooks. Median sync time drops from 2.1 s to 1.4 s in staging."],
  ["Show conflict markers in the editor", "First pass at inline conflict markers. Uses an icon and a label as well as colour."],
  ["Drop support for Android 9", "Usage is under 0.4% and it blocks the new storage API."],
  ["Retry uploads with backoff", "Replaces the fixed 5 s retry with exponential backoff and jitter."],
  ["Export notebooks as CSV", "Adds CSV export behind a flag. Dates are written as ISO 8601."],
  ["Fix date parsing in export", "Exports were shifting dates by one day for people west of UTC."],
  ["Upgrade the HTTP client", "Routine upgrade. No behaviour change expected."],
] as const;
const people = ["Marcus Bell", "Tomás Ortega", "Hana Sato", "Olu Adeyemi", "Priya Raman"];

function notifications(rnd: Random, count: number): AutoThread[] {
  const out: AutoThread[] = [];
  const forge = (name: string): Address => ({ name: `${name} (Forgeline)`, email: "notifications@forgeline.example" });
  for (let i = 0; i < count; i++) {
    const kind = i % 9;
    const repo = rnd.pick(repos);
    const [title, summary] = rnd.pick(pulls);
    const num = rnd.int(380, 520);
    const who = rnd.pick(people);
    const url = `https://forgeline.example/${repo}/pull/${num}`;
    if (kind <= 2) {
      const messages: AutoMessage[] = [
        {
          from: forge(who),
          body: plain(`${who} requested your review on ${repo}#${num}.\n\n${title}\n\n${summary}\n\n${rnd.int(1, 9)} files changed, +${rnd.int(4, 240)} −${rnd.int(0, 120)}\n\nView it on Forgeline:\n${url}\n\nYou are receiving this because your review was requested.`),
        },
      ];
      if (rnd.chance(0.5)) {
        const other = rnd.pick(people.filter((p) => p !== who));
        messages.push({
          from: forge(other),
          body: plain(`${rnd.pick(["Looks good to me. One nit inline about naming.", "Can we add a test for the empty notebook case?", "Approved. Nice cleanup.", "I'd hold this until after the freeze."])}\n\n—\nReply to this email directly or view it on Forgeline:\n${url}`),
        });
      }
      if (rnd.chance(0.3)) {
        messages.push({ from: forge(who), body: plain(`Merged #${num} into main.\n\n—\nView it on Forgeline:\n${url}`) });
      }
      out.push({ account: "work", category: "notifications", subject: `[${repo}] ${title} (#${num})`, messages });
    } else if (kind <= 4) {
      const failed = kind === 3 || rnd.chance(0.3);
      const build = rnd.int(3000, 3300);
      out.push({
        account: "work",
        category: "notifications",
        box: rnd.chance(0.5) ? "builds" : "inbox",
        subject: failed ? `Build failed: ${repo.split("/")[1]} · main` : `Build passed: ${repo.split("/")[1]} · release/4.13`,
        messages: [
          {
            from: { name: "Relay CI", email: "builds@relayci.example" },
            body: plain(
              `${repo} · build #${build} ${failed ? "failed" : "passed"} in ${rnd.int(3, 14)}m ${rnd.int(0, 59)}s\n\n${failed ? `Failed step: ${rnd.pick(["test:android", "test:sync-core", "lint", "build:web"])}\n` : ""}Commit: ${rnd.int(0x1000000, 0xfffffff).toString(16)} ${title} (${who})\n\nView build:\nhttps://relayci.example/${repo}/builds/${build}`,
            ),
          },
        ],
      });
    } else if (kind === 5) {
      const errors = ["NullPointerException in SyncQueue.flush", "Timeout in NotebookStore.load", "IllegalStateException: cursor closed", "OutOfMemoryError in ImageCache", "SQLiteFullException in AttachmentStore", "SocketTimeoutException in UploadWorker", "ConcurrentModificationException in EntryList"];
      const err = rnd.pick(errors);
      out.push({
        account: "work",
        category: "notifications",
        subject: `New issue in atlas-android: ${err}`,
        messages: [
          {
            from: { name: "Sentinel", email: "alerts@sentinel.example" },
            body: plain(`A new issue was seen in atlas-android (production).\n\n${err}\n\nFirst seen: version 4.12.${rnd.int(0, 4)}\nEvents in the last hour: ${rnd.int(3, 140)}\nUsers affected: ${rnd.int(2, 60)}\n\nView issue:\nhttps://sentinel.example/fieldnote/atlas-android/issues/${rnd.int(10000, 99999)}`),
          },
        ],
      });
    } else if (kind === 6) {
      const site = rnd.pick(["brandtcycles-preview", "wrenandfox", "nwosu-architects"]);
      out.push({
        account: "studio",
        category: "notifications",
        subject: `Deploy succeeded: ${site}`,
        messages: [
          {
            from: { name: "Pagewell", email: "deploys@pagewell.example" },
            body: plain(`Your site ${site} was deployed successfully.\n\nBuild time: ${rnd.int(12, 80)} s\nPreview: https://${site}.pagewell.example\n\nPagewell`),
          },
        ],
      });
    } else if (kind === 7) {
      const where = rnd.pick(["Firefox on Linux", "Safari on iPhone", "Chrome on Windows", "the Postbox app on Android"]);
      const account = rnd.pick(["personal", "work", "studio"]);
      out.push({
        account,
        category: "notifications",
        subject: "New sign-in to your account",
        messages: [
          {
            from: { name: account === "work" ? "Fieldnote IT" : account === "studio" ? "Nightmail" : "Postbox", email: "security@accounts.example" },
            body: plain(`We noticed a new sign-in to your account from ${where}.\n\nIf this was you, you don't need to do anything. If not, change your password and review your devices.\n\nSecurity team`),
          },
        ],
      });
    } else {
      out.push({
        account: "work",
        category: "notifications",
        subject: `${who} commented on "${title}"`,
        messages: [
          {
            from: forge(who),
            body: plain(`${who} commented on ${repo}#${num}:\n\n${rnd.pick(["I tried this on a slow connection and the progress bar never reaches 100%. Can you take a look?", "Can we split the migration into its own pull request?", "This fixes the duplicate entries Inês mentioned. Confirmed against the support logs.", "Let's pair on this tomorrow morning."])}\n\n—\nView it on Forgeline:\n${url}`),
          },
        ],
      });
    }
  }
  return out;
}

const brands = [
  { brand: "Kiln Hardware", initial: "K", color: "#9a3d12", email: "offers@kilnhardware.example", slug: "kilnhardware", account: "family", heroBackground: "#1f3a2e", heroInk: "#fff7e8",
    headlines: [["Winter sale: 25% off tools", "This weekend only, in store and online."], ["Everything for the garden shed", "Storage, shelving and hooks, from £4."], ["Get your home ready for winter", "Draught excluders, radiator keys and more."], ["New in: hand tools that last", "Forged steel, lifetime guarantee."]],
    products: [["Cordless drill", 64, "#c7d2c0", "lamp"], ["Work boots", 48, "#d9c4b0", "boot"], ["Toolbox", 29, "#b9c6d6", "book"]] as const },
  { brand: "Atlas Outdoor", initial: "A", color: "#24543c", email: "news@atlasoutdoor.example", slug: "atlasoutdoor", account: "personal", heroBackground: "#e8efe6", heroInk: "#17301f",
    headlines: [["Layers for colder mornings", "New merino base layers, made to last."], ["Up to 40% off last season", "Jackets, boots and packs while stocks last."], ["Repair, don't replace", "Free repairs on any jacket we've sold."], ["Gift ideas under £50", "For walkers, climbers and people who just like pockets."]],
    products: [["Merino crew", 55, "#a9bfae", "circle"], ["Trail boot", 120, "#c9b39a", "boot"], ["Head torch", 32, "#9fb0c9", "lamp"]] as const },
  { brand: "Harbor Coffee Co.", initial: "H", color: "#6b4423", email: "news@harborcoffee.example", slug: "harborcoffee", account: "personal", heroBackground: "#3b2417", heroInk: "#f7ead9",
    headlines: [["The winter blend is back", "Dark chocolate, dried cherry, a little spice."], ["Free mug with any subscription", "This month only."], ["Meet the farmers behind your coffee", "A short film from our trip to the highlands."]],
    products: [["Winter blend, 250 g", 9.5, "#c9a98a", "mug"], ["Stoneware mug", 14, "#b7c4c9", "mug"], ["Pour-over kit", 38, "#d6c3a8", "circle"]] as const },
  { brand: "Pinecone Books", initial: "P", color: "#1f5f5b", email: "picks@pineconebooks.example", slug: "pineconebooks", account: "personal", heroBackground: "#f3efe6", heroInk: "#1d3b39",
    headlines: [["Staff picks for winter", "Twelve books we can't stop recommending."], ["Gift cards, delivered instantly", "For the reader who has everything."], ["Signed copies, while they last", "Six authors signed stock for us this month."]],
    products: [["Salt and Distance", 10.99, "#c6d4cf", "book"], ["A Year of Small Rooms", 12.99, "#e0cfc0", "book"], ["Reading lamp", 34, "#cfd6e4", "lamp"]] as const },
  { brand: "Sparrow Streaming", initial: "S", color: "#6d28d9", email: "hello@sparrowstreaming.example", slug: "sparrowstreaming", account: "personal", heroBackground: "#1d1530", heroInk: "#f1ecff",
    headlines: [["New this month on Sparrow", "Three new series and a documentary about lighthouses."], ["Your year on Sparrow", "Forty-one films and one very long series."]],
    products: [["The Keeper", 0, "#5b4b8a", "circle"], ["Harbour Lights", 0, "#3f5a7a", "lamp"], ["Small Rooms", 0, "#6a4a5a", "book"]] as const },
];

function promotions(rnd: Random, count: number): AutoThread[] {
  const out: AutoThread[] = [];
  for (let i = 0; i < count; i++) {
    const b = brands[i % brands.length]!;
    const [headline = "", subline = ""] = rnd.pick(b.headlines);
    out.push({
      account: b.account,
      category: "promotions",
      subject: headline,
      messages: [
        {
          from: { name: b.brand, email: b.email },
          body: html(
            promoHtml({
              brand: b.brand,
              initial: b.initial,
              color: b.color,
              heroBackground: b.heroBackground,
              heroInk: b.heroInk,
              headline,
              subline,
              cta: b.brand === "Sparrow Streaming" ? "Start watching" : "Shop now",
              slug: b.slug,
              products: b.products.map(([n, p, t, s]) => [n, p, t, s]),
            }),
          ),
        },
      ],
    });
  }
  return out;
}

function social(rnd: Random, count: number): AutoThread[] {
  const friends = ["Kofi Mensah", "Maya Chen", "Ana Ruiz", "Sam Whitaker", "Rowan Park", "Leah Goldberg"];
  const out: AutoThread[] = [];
  for (let i = 0; i < count; i++) {
    const friend = rnd.pick(friends);
    if (i % 3 === 2) {
      const subjects = [
        [`You appeared in ${rnd.int(4, 30)} searches this week`, "See who's looking", null],
        [`Congratulate Grace Liu on 3 years at Fieldnote`, "Say congrats", null],
        [`${friend} shared a post about offline-first apps`, "Read post", "We tried five sync engines so you don't have to. Here's what we learned."],
      ] as const;
      const [subject, cta, quote] = rnd.pick(subjects);
      out.push({
        account: "work",
        category: "social",
        subject,
        messages: [{ from: { name: "Linkwise", email: "updates@linkwise.example" }, body: html(socialHtml("Linkwise", "#0a5c8a", "L", subject, quote, cta)) }],
      });
      continue;
    }
    const subjects = [
      [`${friend} replied to you`, rnd.pick(["Ha, the reservoir trail is the best one.", "Save me a seat next time!", "That cake looks incredible."])],
      [`${friend} tagged you in a photo`, null],
      [`You have ${rnd.int(2, 9)} new followers`, null],
      [`${friend} mentioned you in a comment`, "@jordan you need to see this."],
    ] as const;
    const [subject, quote] = rnd.pick(subjects);
    out.push({
      account: "personal",
      category: "social",
      subject,
      messages: [
        {
          from: { name: "Murmur", email: "notify@murmur.example" },
          body: rnd.chance(0.7)
            ? html(socialHtml("Murmur", "#d0434b", "M", subject, quote, "Open Murmur"))
            : plain(`${subject}${quote ? `:\n\n“${quote}”` : "."}\n\nOpen Murmur to reply.\nhttps://murmur.example/notifications`),
        },
      ],
    });
  }
  return out;
}

export function automatedThreads(rnd: Random, now: number): AutoThread[] {
  return [
    ...receipts(rnd, 32, now),
    ...deliveries(rnd, 22),
    ...newsletters(rnd, 36, now),
    ...notifications(rnd, 63),
    ...promotions(rnd, 30),
    ...social(rnd, 24),
  ];
}
