//! Machine-sent mail for the stacks: receipts, deliveries, newsletters, developer notifications,
//! promotions and social. All senders are invented.

use super::html::{self, Story};
use crate::model::{Address, Body, Category};
use crate::random::Random;
use crate::time::{DAY_MS, LocalClock};

pub(crate) struct AutoMessage {
    pub from: Address,
    pub body: Body,
    pub files: Vec<(String, u64)>,
}

pub(crate) struct AutoThread {
    pub account: &'static str,
    pub category: Category,
    pub subject: String,
    pub messages: Vec<AutoMessage>,
    /// A folder account's folder; "archive" keeps it out of the inbox.
    pub folder: Option<&'static str>,
    pub labels: Vec<&'static str>,
}

fn addr(name: &str, email: &str) -> Address {
    Address { name: name.into(), email: email.into() }
}

fn one(account: &'static str, category: Category, subject: String, from: Address, body: Body) -> AutoThread {
    AutoThread { account, category, subject, messages: vec![AutoMessage { from, body, files: Vec::new() }], folder: None, labels: Vec::new() }
}

struct Merchant {
    name: &'static str,
    color: &'static str,
    email: &'static str,
    account: &'static str,
    items: &'static [(&'static str, u32, f64)],
}

const MERCHANTS: [Merchant; 8] = [
    Merchant { name: "Harbor Coffee Co.", color: "#6b4423", email: "receipts@harborcoffee.example", account: "personal",
        items: &[("Flat white", 2, 3.4), ("Cardamom bun", 1, 3.2), ("House blend, 250 g", 1, 9.5), ("Oat cortado", 1, 3.1)] },
    Merchant { name: "Northwind Grocer", color: "#2f6b3a", email: "orders@northwind.example", account: "family",
        items: &[("Sourdough loaf", 1, 3.8), ("Free-range eggs, 12", 1, 4.2), ("Whole milk, 2 l", 2, 1.65), ("Apples, 1 kg", 1, 2.4), ("Basmati rice, 1 kg", 1, 3.1), ("Tinned tomatoes", 4, 0.85)] },
    Merchant { name: "Pinecone Books", color: "#1f5f5b", email: "hello@pineconebooks.example", account: "personal",
        items: &[("Salt and Distance (paperback)", 1, 10.99), ("The Lighthouse Keeper's Almanac", 1, 14.99), ("Gift wrap", 1, 2.0)] },
    Merchant { name: "Kiln Hardware", color: "#9a3d12", email: "orders@kilnhardware.example", account: "family",
        items: &[("Wood screws, 200 pack", 1, 6.5), ("Wall plugs, mixed", 1, 3.2), ("Sanding block", 2, 2.75), ("Exterior paint, 2.5 l", 1, 28.0)] },
    Merchant { name: "Tandem Rides", color: "#1b1f24", email: "receipts@tandemrides.example", account: "personal",
        items: &[("Ride, 6.2 km", 1, 11.4), ("Booking fee", 1, 1.5)] },
    Merchant { name: "Pagewell", color: "#0f766e", email: "billing@pagewell.example", account: "studio",
        items: &[("Studio plan, monthly", 1, 18.0), ("Extra site", 2, 4.0)] },
    Merchant { name: "Skyway Rail", color: "#a31d3a", email: "tickets@skywayrail.example", account: "work",
        items: &[("Off-peak return", 1, 46.3), ("Seat reservation", 1, 0.0)] },
    Merchant { name: "Driftwood Hotels", color: "#0e6a80", email: "stay@driftwoodhotels.example", account: "work",
        items: &[("Standard double, 2 nights", 1, 178.0), ("Breakfast", 2, 14.0)] },
];

const BILLS: [(&str, &str, &str, &str); 3] = [
    ("Lumen Energy", "statements@lumenenergy.example", "family", "energy statement"),
    ("Cobalt Mobile", "billing@cobaltmobile.example", "personal", "phone bill"),
    ("Sparrow Streaming", "account@sparrowstreaming.example", "personal", "membership receipt"),
];

fn receipts(rnd: &mut Random, count: usize, clock: &LocalClock) -> Vec<AutoThread> {
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        if i % 4 == 3 {
            let (name, email, account, what) = BILLS[(i >> 2) % BILLS.len()];
            let amount = 20.0 + rnd.int(0, 9000) as f64 / 100.0;
            let month = clock.month_name(clock.now_ms - rnd.int(0, 50) * DAY_MS);
            let text = format!("Hi Jordan,\n\nYour {month} {what} is ready. The total is £{amount:.2} and will be collected by direct debit on the 1st.\n\nYou can see the full breakdown in your account.\n\n{name}");
            let file = format!("{}-{}.pdf", name.to_lowercase().replace(' ', "-"), month.to_lowercase());
            let mut t = one(account, Category::Receipts, format!("Your {month} {what}"), addr(name, email), Body::Plain(text));
            t.messages[0].files.push((file, rnd.int(60, 220) as u64));
            out.push(t);
            continue;
        }
        let m = &MERCHANTS[i % MERCHANTS.len()];
        let n = rnd.int(1, 4.min(m.items.len() as i64)) as usize;
        let start = rnd.int(0, (m.items.len() - n) as i64) as usize;
        let items = &m.items[start..start + n];
        let reference = format!("Order {}", rnd.int(10000, 99999));
        let subject = if rnd.chance(0.5) { format!("Your receipt from {}", m.name) } else { format!("{reference} confirmed") };
        let date = clock.long_date(clock.now_ms - rnd.int(0, 1) * DAY_MS);
        let body = html::receipt(&html::Receipt {
            merchant: m.name,
            color: m.color,
            reference: &reference,
            date: &date,
            items,
            shipping: (m.account == "family").then_some(3.5),
            dark_styles: m.name == "Harbor Coffee Co." || m.name == "Pagewell",
        });
        out.push(one(m.account, Category::Receipts, subject, addr(m.name, m.email), Body::Html(body)));
    }
    out
}

const COURIERS: [(&str, &str, &str, &str); 2] =
    [("Parcelpath", "P", "#c2410c", "updates@parcelpath.example"), ("Swift Courier", "S", "#0369a1", "tracking@swiftcourier.example")];
const SHIPPED: [&str; 5] = ["Pinecone Books", "Kiln Hardware", "Atlas Outdoor", "Harbor Coffee Co.", "Brightloom Textiles"];

fn deliveries(rnd: &mut Random, count: usize) -> Vec<AutoThread> {
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let (courier, initial, color, email) = COURIERS[i % COURIERS.len()];
        let shop = *rnd.pick(&SHIPPED);
        let step = *rnd.pick(&[1usize, 2, 2, 3, 3]);
        let tracking = format!("{initial}{}", rnd.int(100_000_000, 999_999_999));
        let window = format!("{} and {}", rnd.pick(&["8:00", "10:00", "12:00", "14:00"]), rnd.pick(&["14:00", "16:00", "18:00"]));
        let (headline, detail, subject) = match step {
            1 => (
                format!("Your {shop} order has shipped"),
                "It should arrive within 2 working days. We'll email you on the day with a delivery window.".to_owned(),
                format!("Shipped: your {shop} order"),
            ),
            2 => ("Your parcel is out for delivery".to_owned(), format!("Your parcel from {shop} will arrive today between {window}."), format!("Arriving today between {window}")),
            _ => {
                let place = rnd.pick(&["with a neighbour at number 12", "in your safe place", "at the front door", "in the porch"]);
                ("Delivered".to_owned(), format!("Your parcel from {shop} was left {place}."), format!("Delivered: your parcel from {shop}"))
            }
        };
        let body = if rnd.chance(0.75) {
            Body::Html(html::delivery(&html::Delivery { courier, color, headline: &headline, detail: &detail, step, tracking: &tracking }))
        } else {
            Body::Plain(format!("{headline}\n\n{detail}\n\nTracking number: {tracking}\nhttps://{}/track/{tracking}\n\n{courier}", email.split_once('@').map_or("track.example", |(_, d)| d)))
        };
        out.push(one(if i % 5 == 4 { "family" } else { "personal" }, Category::Deliveries, subject, addr(courier, email), body));
    }
    out
}

#[derive(Clone, Copy, PartialEq)]
enum Look {
    White,
    Warm,
    Dark,
    Plain,
    Tide,
}

struct Publication {
    name: &'static str,
    email: &'static str,
    account: &'static str,
    look: Look,
    slug: &'static str,
    intro: &'static [&'static str],
    stories: &'static [Story],
}

const PUBLICATIONS: [Publication; 6] = [
    Publication {
        name: "The Weekly Loom", email: "letters@weeklyloom.example", account: "studio", look: Look::White, slug: "weeklyloom",
        intro: &["This week: tools that last, a studio built from shipping crates, and why the best signage says less.", "A short one this week, with three things worth your time.", "Notes on making things slowly, and well."],
        stories: &[
            Story { title: "The case for boring tools", text: "A furniture maker on why she has used the same hand plane for twenty years, and what it taught her about software she doesn't have to think about." },
            Story { title: "Signs that say less", text: "A transit authority cut the words on its station signs by half. Journey times to the right platform dropped, and complaints did too." },
            Story { title: "A studio made of crates", text: "Two illustrators built a workspace out of reclaimed shipping crates. The floor plan, the light, and the one thing they'd change." },
            Story { title: "Drawing every day for a year", text: "What a daily sketch habit does to your line after 365 days, with a page from every month." },
            Story { title: "Margins are a feature", text: "Book designers have argued about margins for centuries. A short history of why the empty space is doing most of the work." },
            Story { title: "The quiet return of letterpress", text: "Small print shops are busier than they have been in decades. We visited three of them." },
        ],
    },
    Publication {
        name: "Morning Tide", email: "digest@morningtide.example", account: "personal", look: Look::Tide, slug: "morningtide",
        intro: &["Good morning. Here's what you need to know today.", "Good morning. Five minutes, five stories.", "Good morning. A calmer news day, for once."],
        stories: &[
            Story { title: "River path reopens after repairs", text: "The towpath between the old mill and the boathouse is open again after eight weeks of flood repairs, with a new surface and better lighting." },
            Story { title: "Night buses to run all week", text: "The council confirmed night buses will run seven days a week from January, after a trial on weekends doubled late-evening ridership." },
            Story { title: "Library extends weekend hours", text: "The central library will open until 8 pm on Saturdays from next month, funded by a local trust." },
            Story { title: "A record year for the allotments", text: "The waiting list for allotments is the shortest in a decade after the town opened forty new plots by the railway." },
            Story { title: "Winter markets return", text: "The covered market will host food and craft stalls every Sunday in December, with a new section for local makers." },
            Story { title: "School streets scheme expands", text: "Six more streets near primary schools will close to through traffic at drop-off and pick-up times from the spring." },
        ],
    },
    Publication {
        name: "The Long Table", email: "kitchen@longtable.example", account: "personal", look: Look::Warm, slug: "longtable",
        intro: &["Soup season is here. Three recipes and one strong opinion about bread.", "This week's table: cheap, warming, and mostly one pot.", "A menu for eight people that you can mostly make the day before."],
        stories: &[
            Story { title: "White bean and greens soup", text: "Twenty-five minutes, one pot, and better the next day. The secret is a parmesan rind and more olive oil than you think." },
            Story { title: "Bread you can make on a weeknight", text: "No starter, no kneading, no stand mixer. Mix it before work, bake it when you get home." },
            Story { title: "The only roast potato method", text: "Parboil, rough them up, and get the fat hotter than feels reasonable. Everything else is commentary." },
            Story { title: "A winter salad that isn't sad", text: "Shaved fennel, blood orange, toasted hazelnuts and a sharp dressing. It makes the rest of the meal feel lighter." },
            Story { title: "Lentils, three ways", text: "One bag of lentils, three dinners: a dal, a warm salad, and a ragù that no one will guess is vegetarian." },
            Story { title: "Hosting without the panic", text: "A make-ahead plan for a dinner for eight, with a timeline you can stick on the fridge." },
        ],
    },
    Publication {
        name: "Typeset", email: "issue@typeset.example", account: "studio", look: Look::Dark, slug: "typeset",
        intro: &["Issue notes on letters, spacing and screens.", "This week we look at numerals, and why yours might be lying.", "Three typefaces, one question: what makes text feel calm?"],
        stories: &[
            Story { title: "Tabular or proportional?", text: "Columns of numbers want every digit the same width. Paragraphs don't. A field guide to choosing per context." },
            Story { title: "The trouble with all caps", text: "Mixed case is read by word shape. Capitals turn every word into a rectangle, which is why road signs stopped using them." },
            Story { title: "Line length, measured", text: "We set the same essay at 45, 65 and 95 characters per line and asked 200 readers which they finished." },
            Story { title: "Optical sizes explained", text: "Why the same typeface looks different at 9 px and 72 px, and how variable fonts finally made it easy." },
            Story { title: "Underlines that respect descenders", text: "Skip-ink, offsets and thickness from the font's own metrics. Small details, large difference." },
            Story { title: "Designing for low vision", text: "Character shapes that can't be confused, generous spacing, and text that grows when someone asks it to." },
        ],
    },
    Publication {
        name: "Quiet Hours", email: "essay@quiethours.example", account: "personal", look: Look::Plain, slug: "quiethours",
        intro: &[""],
        stories: &[
            Story { title: "On leaving things unfinished", text: "There is a drawer in my kitchen that has been broken for two years. I have decided this is fine. Not every broken thing is a task; some are just part of the house now, like the stair that creaks or the window that sticks in August. The trick, I think, is knowing which ones are which." },
            Story { title: "The walk to the station", text: "For six years I walked the same twelve minutes to the station. I knew which gate the cat sat on, which house had the loud dog, and the exact puddle that formed after rain. When we moved, I missed the walk more than the house." },
            Story { title: "Letters I didn't send", text: "I found a box of letters I wrote at nineteen and never posted. Reading them now is like overhearing a stranger who happens to have my handwriting. I've decided to post one of them, thirty years late." },
            Story { title: "A small defence of routine", text: "People talk about routine as if it were a cage. Mine feels more like a handrail. On the days when everything else is uncertain, I still know what I'll have for breakfast." },
        ],
    },
    Publication {
        name: "Ferrous Weekly", email: "news@ferrousweekly.example", account: "work", look: Look::White, slug: "ferrousweekly",
        intro: &["The week in systems programming, compiled by volunteers.", "Releases, talks and a few good long reads.", "A quieter week, with one big release."],
        stories: &[
            Story { title: "Async cancellation without tears", text: "A walkthrough of structured concurrency patterns that make cancelling a task safe by construction, with examples from three production codebases." },
            Story { title: "Faster builds with smaller crates", text: "One team split a 200,000-line crate into twenty and cut incremental build times by 60%. What worked, and what didn't." },
            Story { title: "Sans-I/O state machines", text: "Why protocol code is easier to test when it never touches a socket, and how to structure it that way from the start." },
            Story { title: "Error types people can read", text: "A proposal for error enums that carry enough context to act on, without a stack of wrappers." },
            Story { title: "Profiling allocation in a mail parser", text: "Tracking down a 3x slowdown to a single clone inside a hot loop, with flame graphs." },
            Story { title: "Release notes: the year in review", text: "Twelve months of language and tooling improvements, summarised in one page." },
        ],
    },
];

fn newsletters(rnd: &mut Random, count: usize, clock: &LocalClock) -> Vec<AutoThread> {
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let p = &PUBLICATIONS[i % PUBLICATIONS.len()];
        let number = 140 + i / PUBLICATIONS.len();
        let first = rnd.int(0, p.stories.len() as i64 - 1) as usize;
        let picked: Vec<&Story> = (0..3).map(|k| &p.stories[(first + k * 2) % p.stories.len()]).collect();
        let lead = picked[0];
        let from = addr(p.name, p.email);
        if p.look == Look::Plain {
            let text = format!(
                "{}\n\n{}\n\nThanks for reading. If someone forwarded this to you, you can subscribe at https://{}.example.\n\n—\n{}, issue {number}",
                lead.title, lead.text, p.slug, p.name
            );
            out.push(one(p.account, Category::Newsletters, lead.title.into(), from, Body::Plain(text)));
            continue;
        }
        let (background, ink, accent) = match p.look {
            Look::Warm => ("#f4eee3", "#2b2118", "#9a3412"),
            Look::Dark => ("#16181b", "#ecebe8", "#f0b45a"),
            Look::Tide => ("#ffffff", "#16212c", "#0b63b5"),
            _ => ("#ffffff", "#1b1b1b", "#1d5fbf"),
        };
        let issue = format!("Issue {number} · {}", clock.long_date(clock.now_ms - (i as f64 * 1.6 * DAY_MS as f64) as i64));
        let intro = *rnd.pick(p.intro);
        let body = html::newsletter(&html::Newsletter { name: p.name, issue: &issue, background, ink, accent, intro, stories: &picked, slug: p.slug });
        let subject = if p.look == Look::Tide { format!("{}, and more", lead.title) } else { format!("{} {number}: {}", p.name, lead.title) };
        out.push(one(p.account, Category::Newsletters, subject, from, Body::Html(body)));
    }
    out
}

const REPOS: [&str; 4] = ["fieldnote/atlas", "fieldnote/atlas-android", "fieldnote/sync-core", "fieldnote/web"];
const PULLS: [(&str, &str); 8] = [
    ("Fix flaky offline merge test", "Pins the clock in the merge fixture and removes the retry wrapper that was hiding the failure."),
    ("Batch sync uploads in groups of 50", "Cuts round trips for large notebooks. Median sync time drops from 2.1 s to 1.4 s in staging."),
    ("Show conflict markers in the editor", "First pass at inline conflict markers. Uses an icon and a label as well as colour."),
    ("Drop support for Android 9", "Usage is under 0.4% and it blocks the new storage API."),
    ("Retry uploads with backoff", "Replaces the fixed 5 s retry with exponential backoff and jitter."),
    ("Export notebooks as CSV", "Adds CSV export behind a flag. Dates are written as ISO 8601."),
    ("Fix date parsing in export", "Exports were shifting dates by one day for people west of UTC."),
    ("Upgrade the HTTP client", "Routine upgrade. No behaviour change expected."),
];
const DEVS: [&str; 5] = ["Marcus Bell", "Tomás Ortega", "Hana Sato", "Olu Adeyemi", "Priya Raman"];
const ERRORS: [&str; 7] = [
    "NullPointerException in SyncQueue.flush",
    "Timeout in NotebookStore.load",
    "IllegalStateException: cursor closed",
    "OutOfMemoryError in ImageCache",
    "SQLiteFullException in AttachmentStore",
    "SocketTimeoutException in UploadWorker",
    "ConcurrentModificationException in EntryList",
];

fn notifications(rnd: &mut Random, count: usize) -> Vec<AutoThread> {
    let forge = |name: &str| addr(&format!("{name} (Forgeline)"), "notifications@forgeline.example");
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let kind = i % 9;
        let repo = *rnd.pick(&REPOS);
        let (title, summary) = *rnd.pick(&PULLS);
        let num = rnd.int(380, 520);
        let who = *rnd.pick(&DEVS);
        let url = format!("https://forgeline.example/{repo}/pull/{num}");
        let short = repo.split('/').nth(1).unwrap_or(repo);
        if kind <= 2 {
            let files = rnd.int(1, 9);
            let (added, removed) = (rnd.int(4, 240), rnd.int(0, 120));
            let text = format!("{who} requested your review on {repo}#{num}.\n\n{title}\n\n{summary}\n\n{files} files changed, +{added} −{removed}\n\nView it on Forgeline:\n{url}\n\nYou are receiving this because your review was requested.");
            let mut messages = vec![AutoMessage { from: forge(who), body: Body::Plain(text), files: Vec::new() }];
            if rnd.chance(0.5) {
                let others: Vec<&str> = DEVS.iter().copied().filter(|p| *p != who).collect();
                let other = *rnd.pick(&others);
                let line = rnd.pick(&["Looks good to me. One nit inline about naming.", "Can we add a test for the empty notebook case?", "Approved. Nice cleanup.", "I'd hold this until after the freeze."]);
                messages.push(AutoMessage { from: forge(other), body: Body::Plain(format!("{line}\n\n—\nReply to this email directly or view it on Forgeline:\n{url}")), files: Vec::new() });
            }
            if rnd.chance(0.3) {
                messages.push(AutoMessage { from: forge(who), body: Body::Plain(format!("Merged #{num} into main.\n\n—\nView it on Forgeline:\n{url}")), files: Vec::new() });
            }
            out.push(AutoThread { account: "work", category: Category::Notifications, subject: format!("[{repo}] {title} (#{num})"), messages, folder: None, labels: Vec::new() });
        } else if kind <= 4 {
            let failed = kind == 3 || rnd.chance(0.3);
            let build = rnd.int(3000, 3300);
            let folder = if rnd.chance(0.5) { Some("builds") } else { None };
            let (minutes, seconds) = (rnd.int(3, 14), rnd.int(0, 59));
            let step = if failed { format!("Failed step: {}\n", rnd.pick(&["test:android", "test:sync-core", "lint", "build:web"])) } else { String::new() };
            let commit = format!("{:x}", rnd.int(0x100_0000, 0xfff_ffff));
            let text = format!(
                "{repo} · build #{build} {} in {minutes}m {seconds}s\n\n{step}Commit: {commit} {title} ({who})\n\nView build:\nhttps://relayci.example/{repo}/builds/{build}",
                if failed { "failed" } else { "passed" }
            );
            let subject = if failed { format!("Build failed: {short} · main") } else { format!("Build passed: {short} · release/4.13") };
            let mut t = one("work", Category::Notifications, subject, addr("Relay CI", "builds@relayci.example"), Body::Plain(text));
            t.folder = folder;
            out.push(t);
        } else if kind == 5 {
            let err = *rnd.pick(&ERRORS);
            let text = format!(
                "A new issue was seen in atlas-android (production).\n\n{err}\n\nFirst seen: version 4.12.{}\nEvents in the last hour: {}\nUsers affected: {}\n\nView issue:\nhttps://sentinel.example/fieldnote/atlas-android/issues/{}",
                rnd.int(0, 4),
                rnd.int(3, 140),
                rnd.int(2, 60),
                rnd.int(10000, 99999)
            );
            out.push(one("work", Category::Notifications, format!("New issue in atlas-android: {err}"), addr("Sentinel", "alerts@sentinel.example"), Body::Plain(text)));
        } else if kind == 6 {
            let site = *rnd.pick(&["brandtcycles-preview", "wrenandfox", "nwosu-architects"]);
            let text = format!("Your site {site} was deployed successfully.\n\nBuild time: {} s\nPreview: https://{site}.pagewell.example\n\nPagewell", rnd.int(12, 80));
            out.push(one("studio", Category::Notifications, format!("Deploy succeeded: {site}"), addr("Pagewell", "deploys@pagewell.example"), Body::Plain(text)));
        } else if kind == 7 {
            let place = *rnd.pick(&["Firefox on Linux", "Safari on iPhone", "Chrome on Windows", "the Postbox app on Android"]);
            let account = *rnd.pick(&["personal", "work", "studio"]);
            let sender = match account {
                "work" => "Fieldnote IT",
                "studio" => "Nightmail",
                _ => "Postbox",
            };
            let text = format!("We noticed a new sign-in to your account from {place}.\n\nIf this was you, you don't need to do anything. If not, change your password and review your devices.\n\nSecurity team");
            out.push(one(account, Category::Notifications, "New sign-in to your account".into(), addr(sender, "security@accounts.example"), Body::Plain(text)));
        } else {
            let line = rnd.pick(&[
                "I tried this on a slow connection and the progress bar never reaches 100%. Can you take a look?",
                "Can we split the migration into its own pull request?",
                "This fixes the duplicate entries Inês mentioned. Confirmed against the support logs.",
                "Let's pair on this tomorrow morning.",
            ]);
            let text = format!("{who} commented on {repo}#{num}:\n\n{line}\n\n—\nView it on Forgeline:\n{url}");
            out.push(one("work", Category::Notifications, format!("{who} commented on \"{title}\""), forge(who), Body::Plain(text)));
        }
    }
    out
}

struct Brand {
    name: &'static str,
    email: &'static str,
    slug: &'static str,
    account: &'static str,
    hero: &'static str,
    headlines: &'static [(&'static str, &'static str)],
    products: &'static [(&'static str, f64)],
}

const BRANDS: [Brand; 5] = [
    Brand { name: "Kiln Hardware", email: "offers@kilnhardware.example", slug: "kilnhardware", account: "family", hero: "#1f3a2e",
        headlines: &[("Winter sale: 25% off tools", "This weekend only, in store and online."), ("Everything for the garden shed", "Storage, shelving and hooks, from £4."), ("Get your home ready for winter", "Draught excluders, radiator keys and more."), ("New in: hand tools that last", "Forged steel, lifetime guarantee.")],
        products: &[("Cordless drill", 64.0), ("Work boots", 48.0), ("Toolbox", 29.0)] },
    Brand { name: "Atlas Outdoor", email: "news@atlasoutdoor.example", slug: "atlasoutdoor", account: "personal", hero: "#e8efe6",
        headlines: &[("Layers for colder mornings", "New merino base layers, made to last."), ("Up to 40% off last season", "Jackets, boots and packs while stocks last."), ("Repair, don't replace", "Free repairs on any jacket we've sold."), ("Gift ideas under £50", "For walkers, climbers and people who just like pockets.")],
        products: &[("Merino crew", 55.0), ("Trail boot", 120.0), ("Head torch", 32.0)] },
    Brand { name: "Harbor Coffee Co.", email: "news@harborcoffee.example", slug: "harborcoffee", account: "personal", hero: "#3b2417",
        headlines: &[("The winter blend is back", "Dark chocolate, dried cherry, a little spice."), ("Free mug with any subscription", "This month only."), ("Meet the farmers behind your coffee", "A short film from our trip to the highlands.")],
        products: &[("Winter blend, 250 g", 9.5), ("Stoneware mug", 14.0), ("Pour-over kit", 38.0)] },
    Brand { name: "Pinecone Books", email: "picks@pineconebooks.example", slug: "pineconebooks", account: "personal", hero: "#f3efe6",
        headlines: &[("Staff picks for winter", "Twelve books we can't stop recommending."), ("Gift cards, delivered instantly", "For the reader who has everything."), ("Signed copies, while they last", "Six authors signed stock for us this month.")],
        products: &[("Salt and Distance", 10.99), ("A Year of Small Rooms", 12.99), ("Reading lamp", 34.0)] },
    Brand { name: "Sparrow Streaming", email: "hello@sparrowstreaming.example", slug: "sparrowstreaming", account: "personal", hero: "#1d1530",
        headlines: &[("New this month on Sparrow", "Three new series and a documentary about lighthouses."), ("Your year on Sparrow", "Forty-one films and one very long series.")],
        products: &[("The Keeper", 0.0), ("Harbour Lights", 0.0), ("Small Rooms", 0.0)] },
];

fn promotions(rnd: &mut Random, count: usize) -> Vec<AutoThread> {
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let b = &BRANDS[i % BRANDS.len()];
        let (headline, subline) = *rnd.pick(b.headlines);
        let cta = if b.name == "Sparrow Streaming" { "Start watching" } else { "Shop now" };
        let body = html::promo(&html::Promo { brand: b.name, hero: b.hero, headline, subline, cta, slug: b.slug, products: b.products });
        out.push(one(b.account, Category::Promotions, headline.into(), addr(b.name, b.email), Body::Html(body)));
    }
    out
}

fn social(rnd: &mut Random, count: usize) -> Vec<AutoThread> {
    const FRIENDS: [&str; 6] = ["Kofi Mensah", "Maya Chen", "Ana Ruiz", "Sam Whitaker", "Rowan Park", "Leah Goldberg"];
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let friend = *rnd.pick(&FRIENDS);
        if i % 3 == 2 {
            let searches = rnd.int(4, 30);
            let options = [
                (format!("You appeared in {searches} searches this week"), "See who's looking", None),
                ("Congratulate Grace Liu on 3 years at Fieldnote".to_owned(), "Say congrats", None),
                (format!("{friend} shared a post about offline-first apps"), "Read post", Some("We tried five sync engines so you don't have to. Here's what we learned.")),
            ];
            let (subject, cta, quote) = rnd.pick(&options);
            let body = html::social("Linkwise", "#0a5c8a", subject, *quote, cta);
            out.push(one("work", Category::Social, subject.clone(), addr("Linkwise", "updates@linkwise.example"), Body::Html(body)));
            continue;
        }
        let reply = *rnd.pick(&["Ha, the reservoir trail is the best one.", "Save me a seat next time!", "That cake looks incredible."]);
        let followers = rnd.int(2, 9);
        let options = [
            (format!("{friend} replied to you"), Some(reply)),
            (format!("{friend} tagged you in a photo"), None),
            (format!("You have {followers} new followers"), None),
            (format!("{friend} mentioned you in a comment"), Some("@jordan you need to see this.")),
        ];
        let (subject, quote) = rnd.pick(&options);
        let body = if rnd.chance(0.7) {
            Body::Html(html::social("Murmur", "#d0434b", subject, *quote, "Open Murmur"))
        } else {
            let quoted = quote.map_or(".".to_owned(), |q| format!(":\n\n“{q}”"));
            Body::Plain(format!("{subject}{quoted}\n\nOpen Murmur to reply.\nhttps://murmur.example/notifications"))
        };
        out.push(one("personal", Category::Social, subject.clone(), addr("Murmur", "notify@murmur.example"), body));
    }
    out
}

/// Every machine-sent conversation, `scale` times the standard mailbox's count.
pub(crate) fn automated(rnd: &mut Random, clock: &LocalClock, scale: usize) -> Vec<AutoThread> {
    let scale = scale.max(1);
    let mut out = receipts(rnd, 32 * scale, clock);
    out.extend(deliveries(rnd, 22 * scale));
    out.extend(newsletters(rnd, 36 * scale, clock));
    out.extend(notifications(rnd, 63 * scale));
    out.extend(promotions(rnd, 30 * scale));
    out.extend(social(rnd, 24 * scale));
    out
}
