//! A large synthetic profile for measuring scale: one local account with tens of thousands of
//! conversations, hundreds of thousands of messages, hundreds of nested labels, long threads,
//! realistic people, sizes and flags. Written through the store's own ingest (projection and
//! search index included), as a sync would. Deterministic for a seed.
use inbox_source as s;
use inbox_store::{Demo, Store};
use std::path::Path;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    fn chance(&mut self, per_mille: u64) -> bool {
        self.below(1000) < per_mille
    }
}
const WORDS: &[&str] = &[
    "project", "update", "meeting", "review", "budget", "launch", "draft", "invoice", "travel", "plan", "design", "notes", "release",
    "question", "schedule", "contract", "report", "team", "quarter", "customer", "feedback", "agenda", "deadline", "proposal", "summary",
    "photos", "dinner", "weekend", "flight", "hotel", "receipt", "order", "shipping", "account", "security", "password", "renewal",
    "café", "naïve", "résumé", "東京", "会議", "👍", "garden", "piano", "school", "doctor", "insurance", "taxes", "lease",
];
fn words(r: &mut Rng, n: usize) -> String {
    (0..n).map(|_| WORDS[r.below(WORDS.len() as u64) as usize]).collect::<Vec<_>>().join(" ")
}
pub fn build(dir: &Path, conversations: usize, messages: usize, labels: usize, seed: u64) -> Result<(), Box<dyn std::error::Error>> {
    let now = jiff::Timestamp::now().as_millisecond();
    // No demo row: only this account, never the demo's.
    let mut store = Store::create(dir, None, true)?;
    // As the engine does at start, so ingest keeps the list projection and search index current.
    store.init_credentials()?;
    store.init_google()?;
    store.init_outbox()?;
    store.init_submissions()?;
    store.init_attachments()?;
    store.init_search()?;
    store.enable_projection(0)?;
    let _ = Demo { seed: seed as u32, epoch_ms: now, offset_s: 0, scale: 1 };
    let a = "scale";
    let me = "me@scale.test";
    let mut collections = vec![
        s::Collection { key: "scale:INBOX".into(), name: "Inbox".into(), role: s::Role::Inbox },
        s::Collection { key: "scale:SENT".into(), name: "Sent".into(), role: s::Role::Sent },
        s::Collection { key: "scale:DRAFTS".into(), name: "Drafts".into(), role: s::Role::Drafts },
        s::Collection { key: "scale:ARCHIVE".into(), name: "Archive".into(), role: s::Role::Archive },
        s::Collection { key: "scale:TRASH".into(), name: "Trash".into(), role: s::Role::Trash },
        s::Collection { key: "scale:JUNK".into(), name: "Junk".into(), role: s::Role::Junk },
    ];
    // Labels: a few top-level groups with nested ones ("Projects/P12", "Clients/C3/2024").
    for i in 0..labels {
        let name = match i % 4 {
            0 => format!("Projects/P{i}"),
            1 => format!("Clients/C{}/{}", i % 40, 2015 + i % 12),
            2 => format!("Lists/L{i}"),
            _ => format!("Personal/{}", WORDS[i % WORDS.len()].to_owned() + &i.to_string()),
        };
        collections.push(s::Collection { key: format!("scale:L{i}"), name, role: s::Role::Custom });
    }
    // An IMAP account on a loopback port nothing listens on: measured with --offline, it never
    // connects, and the engine treats it as a real account (no demo seeding).
    let d = s::Discovery {
        account: a.into(),
        name: "Scale".into(),
        source_kind: "imap".into(),
        identity: s::Actor { name: "Me".into(), endpoint: Some(me.into()) },
        mark_hue: 210.0,
        filing: s::Filing::Folders,
        collections,
        capabilities: vec![(s::Feature::Archive, s::Support::Native), (s::Feature::Read, s::Support::Native), (s::Feature::Star, s::Support::Native)],
        stream: "scale".into(),
        label_colors: vec![],
    };
    let c = inbox_store::ImapAccount {
            writes: false,
            imap_public: false,
            smtp_public: false,
            name: a.into(),
            display: "Scale".into(),
            host: "127.0.0.1".into(),
            port: 9,
            tls: "implicit".into(),
            user: me.into(),
            ca: None,
            credential: format!("scale-{seed}"),
            file: true,
            caps: "IMAP4rev1 MOVE UIDPLUS".into(),
        oauth: None,
    };
    store.reserve_credential(&c)?;
    store.add_imap(&c, &d)?;
    // Writes on, as after a write policy: archive and undo can be measured (offline, they queue).
    let folders: Vec<s::WritableFolder> = ["INBOX", "SENT", "DRAFTS", "ARCHIVE", "TRASH", "JUNK"].iter().map(|k| s::WritableFolder { id: format!("scale:{k}"), read: true, star: true }).collect();
    store.set_write_folders(a, Some("scale:ARCHIVE"), Some("scale:TRASH"), &folders)?;
    let mut r = Rng(seed.max(1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let people: Vec<(String, String)> = (0..3000).map(|i| (format!("{} {}", ["Ann", "Bo", "Chen", "Dee", "Eli", "Fay", "Gus", "Hana", "Ivo", "Jun"][i % 10], ["Lee", "Kim", "Moss", "Novak", "Ortiz", "Park", "Quinn", "Rossi"][i % 8]), format!("p{i}@people{}.test", i % 50))).collect();
    // Thread sizes: most 1-4 messages, 2% 20-60, 0.2% 150-400; scaled to the total asked for.
    let mut sizes: Vec<usize> = (0..conversations)
        .map(|_| if r.chance(2) { 150 + r.below(250) as usize } else if r.chance(20) { 20 + r.below(40) as usize } else { 1 + r.below(4) as usize })
        .collect();
    let total: usize = sizes.iter().sum();
    let mut left = messages as i64 - total as i64;
    let mut i = 0;
    while left != 0 && !sizes.is_empty() {
        let k = i % sizes.len();
        if left > 0 {
            sizes[k] += 1;
            left -= 1;
        } else if sizes[k] > 1 {
            sizes[k] -= 1;
            left += 1;
        }
        i += 1;
    }
    let span = 5 * 365 * 86_400_000i64;
    let mut page = vec![];
    let mut written = 0usize;
    let started = std::time::Instant::now();
    for (c, size) in sizes.iter().enumerate() {
        let conv = format!("scale:t{c}");
        // Newer conversations get lower numbers: conversation 0 is the newest.
        let last = now - (c as i64 * span / conversations as i64) - r.below(3_600_000) as i64;
        let first = last - r.below(30 * 86_400_000) as i64 * (*size as i64 > 1) as i64;
        let n = 3 + r.below(6) as usize;
        let title = words(&mut r, n);
        let inbox = c < conversations / 25 || r.chance(5);
        let label = (labels > 0 && r.chance(400)).then(|| format!("scale:L{}", r.below(labels as u64)));
        let label2 = (labels > 0 && r.chance(100)).then(|| format!("scale:L{}", r.below(labels as u64)));
        let starred = r.chance(10);
        let bulk = r.chance(350);
        let sender = r.below(people.len() as u64) as usize;
        page.push(s::Change::Conversation(s::Conversation { key: conv.clone(), title: title.clone(), last_ms: last, category: if bulk { "Updates".into() } else { "People".into() }, team: false }));
        for m in 0..*size {
            let from_me = !bulk && m % 3 == 1;
            let who = if from_me { ("Me".to_string(), me.to_string()) } else if m == 0 { people[sender].clone() } else { people[r.below(people.len() as u64) as usize].clone() };
            let date = if *size == 1 { last } else { first + (last - first) * m as i64 / (*size as i64 - 1) };
            let mut boxes = vec![];
            if from_me {
                boxes.push("scale:SENT".to_string());
            } else if inbox {
                boxes.push("scale:INBOX".to_string());
            } else {
                boxes.push("scale:ARCHIVE".to_string());
            }
            boxes.extend(label.clone());
            boxes.extend(label2.clone().filter(|l| Some(l) != label.as_ref()));
            let attach = r.chance(80);
            let size_estimate = (2_000 + r.below(60_000) + if attach { 200_000 + r.below(3_000_000) } else { 0 }) as u32;
            let to: Vec<s::Actor> = (0..1 + r.below(if bulk { 1 } else { 4 }) as usize)
                .map(|_| {
                    let p = &people[r.below(people.len() as u64) as usize];
                    s::Actor { name: p.0.clone(), endpoint: Some(p.1.clone()) }
                })
                .chain((!from_me).then(|| s::Actor { name: "Me".into(), endpoint: Some(me.into()) }))
                .collect();
            let mut parts = vec![];
            if attach {
                parts.push(s::Part { charset: None, cid: None, key: "2".into(), media_type: "application/pdf".into(), filename: Some(format!("{}.pdf", words(&mut r, 2).replace(' ', "-"))), bytes: u64::from(size_estimate) - 2_000, size_estimated: false, downloadable: true });
            }
            page.push(s::Change::Entry(s::Entry {
                size_estimate: Some(size_estimate),
                // IMAP-shaped: folder:generation:uid, so actions find the folder.
                key: format!("{}:1:{}", boxes[0], written + 1),
                conversation: conv.clone(),
                author: s::Actor { name: who.0, endpoint: Some(who.1) },
                to,
                cc: vec![],
                date_ms: date,
                preview: {
                    let n = 20 + r.below(20) as usize;
                    words(&mut r, n)
                },
                unread: c < 400 && !from_me && r.chance(500) || r.chance(5),
                starred: starred && m == 0,
                collections: boxes,
                parts,
                quoted: None,
                invite: None,
            }));
            written += 1;
            if written % 2000 == 0 {
                store.ingest(a, "scale", s::ChangePage { changes: std::mem::take(&mut page), end: s::PageEnd::More(written.to_string()) })?;
                if written % 20_000 == 0 {
                    println!("written={written} s={:.1}", started.elapsed().as_secs_f64());
                }
            }
        }
    }
    store.ingest(a, "scale", s::ChangePage { changes: page, end: s::PageEnd::Complete("done".into()) })?;
    store.checkpoint()?;
    println!("built conversations={conversations} messages={written} labels={labels} s={:.1}", started.elapsed().as_secs_f64());
    Ok(())
}
