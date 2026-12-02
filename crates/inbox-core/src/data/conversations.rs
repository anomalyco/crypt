//! Conversations between people. Invented names, places and products.

#[derive(Clone, Copy)]
pub(crate) struct InviteSeed {
    pub title: &'static str,
    pub in_days: i64,
    pub hour: u32,
    pub minute: u32,
    pub minutes: i64,
    pub location: &'static str,
}

/// One message of a script. Senders and recipients are directory ids, or "me".
#[derive(Clone, Copy)]
pub(crate) struct Msg {
    pub from: &'static str,
    /// Recipients other than the sender; everyone else in the conversation when None.
    pub to: Option<&'static [&'static str]>,
    pub cc: &'static [&'static str],
    pub text: &'static str,
    pub html: Option<&'static str>,
    pub files: &'static [(&'static str, u64)],
    pub invite: Option<InviteSeed>,
    /// Sent with Auto-Submitted, as a help desk's software marks its replies.
    pub auto: bool,
}

impl Msg {
    const fn text(from: &'static str, text: &'static str) -> Msg {
        Msg { from, to: None, cc: &[], text, html: None, files: &[], invite: None, auto: false }
    }
    const fn html(from: &'static str, html: &'static str) -> Msg {
        Msg { html: Some(html), ..Msg::text(from, "") }
    }
    const fn to(self, to: &'static [&'static str]) -> Msg {
        Msg { to: Some(to), ..self }
    }
    const fn cc(self, cc: &'static [&'static str]) -> Msg {
        Msg { cc, ..self }
    }
    const fn files(self, files: &'static [(&'static str, u64)]) -> Msg {
        Msg { files, ..self }
    }
    const fn invite(self, invite: InviteSeed) -> Msg {
        Msg { invite: Some(invite), ..self }
    }
    const fn auto(self) -> Msg {
        Msg { auto: true, ..self }
    }
}

pub(crate) struct Script {
    pub account: &'static str,
    pub subject: &'static str,
    /// Hours ago of the newest message.
    pub at: f64,
    /// How many of its newest messages are unread (0: read).
    pub unread: usize,
    pub starred: bool,
    /// The folder of a folder account, or "archive" to keep a label account's out of the inbox.
    pub folder: Option<&'static str>,
    pub labels: &'static [&'static str],
    pub msgs: &'static [Msg],
    /// Hours between each message and the next, when the script sets them (else drawn from the
    /// seed).
    pub gaps: Option<&'static [f64]>,
    /// Made after the rest of the mailbox, so adding it moves no other conversation's id,
    /// dates or place (it needs its own gaps).
    pub late: bool,
    /// See `own_quotes`.
    pub own_quotes: bool,
}

impl Script {
    const fn new(account: &'static str, subject: &'static str, at: f64, msgs: &'static [Msg]) -> Script {
        Script { account, subject, at, unread: 0, starred: false, folder: None, labels: &[], msgs, gaps: None, late: false, own_quotes: false }
    }
    /// Its own gaps, made after the rest (see `late`).
    const fn late(self, gaps: &'static [f64]) -> Script {
        Script { gaps: Some(gaps), late: true, ..self }
    }
    const fn unread(self) -> Script {
        Script { unread: 1, ..self }
    }
    /// Its newest `n` messages unread: "New" over the first of them.
    const fn unread_last(self, n: usize) -> Script {
        Script { unread: n, ..self }
    }
    /// Its messages carry their own quoted history in their HTML (a help desk's), so none gets
    /// the demo's quote of the one before.
    const fn own_quotes(self) -> Script {
        Script { own_quotes: true, ..self }
    }
    const fn starred(self) -> Script {
        Script { starred: true, ..self }
    }
    const fn folder(self, folder: &'static str) -> Script {
        Script { folder: Some(folder), ..self }
    }
    const fn labels(self, labels: &'static [&'static str]) -> Script {
        Script { labels, ..self }
    }
}

const APPLE_CAKE: &str = r#"<div style="font-family:Georgia,serif;font-size:16px;line-height:1.5;color:#222">
<p>Here's the apple cake you asked for. It's the one from Pip's birthday last year.</p>
<p><b>Use cooking apples</b>, not eating ones, or it goes soggy.</p>
<ul>
<li>3 large cooking apples, peeled and sliced</li>
<li>200 g butter, soft</li>
<li>200 g light brown sugar</li>
<li>3 eggs</li>
<li>250 g self-raising flour</li>
<li>1 tsp cinnamon</li>
</ul>
<p>Cream the butter and sugar, beat in the eggs, fold in the flour and cinnamon, then layer with the apples. 50 minutes at 170.</p>
<p>Love,<br>Ruth</p>
</div>"#;

pub(crate) static SCRIPTS: &[Script] = &[
    Script::new("family", "Sunday afternoon", 0.3, &[
        Msg::text("sasha", "Mum says she can take Pip on Sunday afternoon if we want to go to the cinema. Anything you want to see?\n\nIf not, we could just go for a long lunch instead."),
    ]).unread(),
    Script::new("work", "Lunch?", 0.6, &[Msg::text("marcus", "Thai place or the new ramen counter? I can do 12:30.")]).unread(),
    Script::new("work", "Q1 planning doc, your section", 1.2, &[
        Msg::text("priya", "Hi Jordan,\n\nI've started the Q1 planning doc and left a section for sync reliability. Could you fill in the goals and rough sizing by Thursday? Two or three bullets each is plenty.\n\nI'd especially like your view on whether offline edits should ship before or after the conflict viewer.\n\nThanks,\nPriya"),
    ]).unread(),
    Script::new("work", "Flaky sync test on CI", 2.5, &[
        Msg::text("marcus", "The offline merge test failed three times this morning on CI but passes locally every time. I think it's the clock mocking: the test assumes the device clock and the server clock agree to the second.\n\nAnyone mind if I pin the clock in the fixture?").to(&["me", "tomas"]),
        Msg::text("tomas", "Go for it. I saw the same thing last week and assumed it was the runner. If you pin it, can you also drop the retry wrapper? It's been hiding this."),
        Msg::text("marcus", "Pinned and removed the retry. Twelve green runs in a row. The pull request is up if either of you has ten minutes."),
    ]).unread(),
    Script::new("personal", "Saturday?", 3.0, &[
        Msg::text("ana", "Are we still on for Saturday? I found a trail near the reservoir that's about 9 km with a café at the end, which feels like the right ratio."),
        Msg::text("me", "Yes! What time were you thinking? I need to be back by 1 to help with Pip's party."),
        Msg::text("ana", "Let's leave at 9. I'll drive. Bring the good thermos."),
        Msg::text("ana", "Actually the forecast says rain until 10, so maybe 10 instead? I'll text you on Saturday morning either way."),
    ]).unread(),
    Script::new("family", "Pip's party on Saturday", 4.0, &[
        Msg::text("sasha", "Can you pick up the cake on Saturday morning? It's at the bakery on Mill Road, ready from 9. I've paid already, it's under Ellis."),
        Msg::text("me", "Yes, after my walk with Ana. I'll be back by 1."),
        Msg::text("sasha", "Perfect. The party starts at 4 so that's plenty of time. Can you also grab candles? We have none, and seven is the number this year."),
    ]).unread(),
    Script::new("work", "New empty states for the notebook view", 5.0, &[
        Msg::text("hana", "Here are the revised empty states. I took out the illustrations and kept one line of text and the action. Page 3 has the version for people who haven't synced yet.\n\nWould love your eyes on the sync copy before Friday's review.").files(&[("notebook-empty-states.pdf", 2400)]),
        Msg::text("me", "These are much better. On page 3, \"Waiting for your first sync\" might read as stuck. What about \"Nothing here yet\" plus the sync button? Otherwise ship it."),
        Msg::text("hana", "Good call. Updated in the same file, and I matched the tablet layout too."),
    ]).starred(),
    Script::new("studio", "Wren & Fox menu boards", 6.0, &[
        Msg::text("juliet", "Hi Jordan,\n\nWe love the new menu boards! Two small things: could the prices be a touch bigger, and could we swap the cinnamon bun drawing for the sourdough? The bun isn't on the winter menu.\n\nWould it be possible to have the files by the 5th? We're printing on the 8th.\n\nThanks so much,\nJuliet").files(&[("menu-board-v2.png", 1600)]),
    ]).unread().starred().labels(&["clients"]),
    Script::new("personal", "Climbing gym membership", 8.0, &[
        Msg::text("sam", "The gym is doing two-for-one on annual memberships until the end of the month. Want to split one? Works out to about 30 a month each, and they've finally fixed the showers."),
    ]),
    Script::new("work", "Conflict viewer design review", 9.0, &[
        Msg::text("priya", "Booking an hour to go through the conflict viewer before we build it. Hana will walk us through the three options, and I'd like us to leave with one.\n\nPlease skim the doc beforehand if you can.")
            .to(&["me", "hana", "tomas"])
            .invite(InviteSeed { title: "Conflict viewer design review", in_days: 1, hour: 14, minute: 0, minutes: 60, location: "Room 2 and video call" }),
    ]).unread(),
    Script::new("club", "Crew list for Sunday", 12.0, &[
        Msg::text("fergus", "Morning all,\n\nCrews for Sunday's outing:\n\nEight: Doyle, Ellis, Brennan, Aas, Moreau, Kim, Shah, Novak. Cox: Rita.\nFour: Patel, Lowe, Grant, Ito.\n\nBoats on the water at 8:00. Please be at the boathouse by 7:30 to rig.\n\nFergus").cc(&["henrik"]),
    ]).unread(),
    Script::new("work", "Code freeze for 4.13", 16.0, &[
        Msg::text("tomas", "Reminder that we freeze 4.13 on Monday. If you have anything that needs to go in, get it reviewed by Friday.\n\nRelease notes are in the usual doc. Please add a line for anything user-facing."),
    ]),
    Script::new("personal", "Book club: December pick", 20.0, &[
        Msg::text("leah", "Hi all,\n\nIt's my turn to pick for December. The shortlist:\n\n1. The Lighthouse Keeper's Almanac\n2. Salt and Distance\n3. A Year of Small Rooms\n\nVote by Sunday? We're at mine on the 14th. I'll make soup.").to(&["me", "maya", "ana"]),
        Msg::text("maya", "Salt and Distance, no question. I've heard the ending is something else."),
    ]).unread(),
    Script::new("work", "Your laptop refresh", 26.0, &[
        Msg::text("grace", "Hi Jordan,\n\nYour laptop is due for a refresh this quarter, and the new ones arrived on Monday. Could you pick a 30-minute slot next week for the handover? IT will move your files across while you wait.\n\nSlots are Tuesday to Thursday, 10:00 to 16:00.\n\nGrace"),
    ]).unread(),
    Script::new("family", "Class trip consent form", 28.0, &[
        Msg::text("anjali", "Dear parents and carers,\n\nClass 3 will visit the Riverside Museum on Wednesday 10 December. Please complete the attached consent form and return it by Friday 5 December. The trip costs 8, payable through the school payments page.\n\nChildren will need a packed lunch and a waterproof coat.\n\nKind regards,\nMrs Patel\nHillside Primary").files(&[("trip-consent-form.pdf", 180)]),
    ]).unread().folder("school"),
    Script::new("work", "All hands moved to Friday", 30.0, &[
        Msg::text("dev", "Hi all,\n\nWe're moving this month's all hands to Friday so the Larkspur team can join for the first half. Same time, same link. Updated invite attached.\n\nDev")
            .invite(InviteSeed { title: "All hands", in_days: 2, hour: 16, minute: 0, minutes: 60, location: "Main room and video call" }),
    ]),
    Script::new("studio", "Website quote for Brandt Cycles", 32.0, &[
        Msg::text("theo", "Hi Jordan,\n\nJuliet at Wren & Fox recommended you. We're a small bike repair shop and our website dates from 2014. We'd like something simple: opening hours, services and prices, and a way to book a repair.\n\nCould you give us a rough quote?\n\nTheo Brandt"),
    ]).unread(),
    Script::new("personal", "Your check-up on Tuesday", 36.0, &[
        Msg::text("tara", "Hi Jordan,\n\nJust a reminder of your check-up on Tuesday 2 December at 09:40. Reply to this email if you need to change it.\n\nTara\nElm Street Dental"),
    ]),
    Script::new("personal", "Christmas plans", 44.0, &[
        Msg::text("carol", "Hello love,\n\nYour dad and I were wondering about Christmas. Would you all like to come to us this year, or shall we come to you? Either is fine, we just need to know before your dad books the train.\n\nLove, Mum"),
        Msg::text("me", "Hi Mum, we'd love to come to you. We'll drive up on the 23rd and stay until the 27th if that's alright. Pip is already asking about the dog."),
        Msg::text("carol", "Wonderful! The dog will be thrilled. I'll make up the spare room. Does Sasha still not eat mushrooms?"),
    ]).starred().labels(&["family"]),
    Script::new("work", "Larkspur rollout: field teams in March", 50.0, &[
        Msg::text("kemi", "Hi Jordan,\n\nThanks for the call on Tuesday. As promised, attached is our rollout plan for the field teams. We're planning 140 devices in March, mostly in areas with patchy coverage, which is why offline sync matters so much to us.\n\nTwo questions:\n\n1. Can a notebook be edited on two devices while both are offline?\n2. Is there a way to see who changed what after they reconnect?\n\nBest,\nKemi Adebayo\nOperations, Larkspur Research")
            .cc(&["priya"])
            .files(&[("larkspur-rollout-plan.xlsx", 88)]),
    ]).unread().starred().folder("larkspur"),
    Script::new("family", "No training this week", 52.0, &[
        Msg::text("danny", "Hi all, the pitch is closed for resurfacing so there's no training on Thursday. Back to normal next week.\n\nSaturday's match is still on: 10:00 kick-off, please arrive by 9:30.\n\nDanny"),
    ]),
    Script::new("personal", "Boiler service on the 4th", 60.0, &[
        Msg::text("nora", "Hi Jordan,\n\nThe annual boiler service is booked for Thursday the 4th between 8 and 12. The engineer will need access to the kitchen cupboard and the airing cupboard upstairs. If that doesn't work, let me know and I'll rebook.\n\nThanks,\nNora"),
        Msg::text("me", "Thursday works, someone will be home. Thanks for sorting it."),
    ]).labels(&["home"]),
    Script::new("club", "Subscriptions for 2027", 70.0, &[
        Msg::text("rita", "Jordan, as secretary could you send the subscription reminder to the full list this week? The rates are the same as last year. I've attached the updated member list.").files(&[("members-2027.xlsx", 64)]),
        Msg::text("me", "Will do. I'll send it on Wednesday evening."),
    ]).folder("committee"),
    Script::new("work", "Three tickets about duplicate entries", 74.0, &[
        Msg::text("ines", "We've had three tickets this week about duplicate entries after reconnecting. All three are on Android, all three on version 4.12. I've attached the logs from the clearest one.\n\nNot urgent, but it's the same pattern each time.").files(&[("support-logs-4.12.zip", 1300)]),
        Msg::text("me", "Thanks Inês. This looks like the retry issue Marcus just fixed. I'll confirm against the logs today and reply on the tickets."),
    ]),
    Script::new("studio", "Proof for Wren & Fox", 76.0, &[
        Msg::text("oskar", "Hi Jordan,\n\nProof attached for the menu boards. Please check the colours on page 2: the green has come out a little darker on our press.\n\nReply with approval or changes and we'll print.\n\nOskar\nInkwell Print").files(&[("proof-wren-and-fox.pdf", 5200)]),
    ]),
    Script::new("club", "Joining the club", 90.0, &[
        Msg::text("lucy", "Hello,\n\nI rowed at university but haven't been in a boat for about six years. Is there a way to come along to a session before joining properly? I'm happy to start in the novice group.\n\nThanks,\nLucy Brennan"),
        Msg::text("me", "Hi Lucy, welcome! Come along on Sunday at 7:30 and we'll put you in a four with others getting back into it. Bring warm layers."),
        Msg::text("lucy", "Brilliant, see you Sunday."),
    ]),
    Script::new("work", "Sync latency numbers for October", 98.0, &[
        Msg::text("olu", "October numbers are in. Median sync time dropped from 2.1 s to 1.4 s after the batching change. The 95th percentile barely moved though, still around 9 s, and it's almost all from devices that were offline for more than a day.\n\nCSV attached if you want to dig in.").files(&[("sync-latency-october.csv", 412)]),
    ]),
    Script::new("personal", "Long time!", 100.0, &[
        Msg::text("kofi", "Jordan! It's been far too long. I'm in town for a conference the week of the 8th. Dinner one night? I want to hear everything about the new job.\n\nKofi"),
    ]),
    Script::new("work", "Following up on Thursday's interview", 120.0, &[
        Msg::text("noor", "Hi Jordan,\n\nThank you for taking the time on Thursday. I enjoyed the conversation about conflict resolution, and I've kept thinking about the question on merging edits to the same paragraph. I wrote up a short note on how I'd approach it, attached in case it's useful.\n\nLooking forward to hearing from you.\n\nNoor Haddad").files(&[("merge-approach-note.pdf", 210)]),
    ]).folder("hiring"),
    Script::new("personal", "Photos from the wedding", 130.0, &[
        Msg::text("maya", "Finally got through all the photos. Here are a few of you two; the full album is coming once I've finished editing. The one by the lake is my favourite.")
            .files(&[("lake.jpg", 3800), ("dancing.jpg", 2900), ("cake.jpg", 2100)]),
    ]).labels(&["family"]),
    Script::new("studio", "Invoice 2026-031", 140.0, &[
        Msg::text("me", "Hi Amara,\n\nPlease find attached invoice 2026-031 for the drawings package. Payment terms are 30 days.\n\nThank you!\nJordan").to(&["amara"]).files(&[("invoice-2026-031.pdf", 96)]),
        Msg::text("amara", "Thanks Jordan, paid this morning. The drawings went down well with the planning committee."),
    ]).labels(&["invoices"]).folder("archive"),
    Script::new("personal", "Dad's 70th", 150.0, &[
        Msg::text("ben", "We should start planning Dad's 70th. I was thinking a lunch somewhere near them, maybe 20 people. Can you handle the guest list and I'll find a venue?"),
        Msg::text("me", "Deal. I'll get addresses from Mum without giving it away. Budget?"),
        Msg::text("ben", "Let's say 60 a head and see. I've got three places to call this week."),
    ]).starred().labels(&["family"]),
    Script::new("work", "Larkspur contract, two comments", 170.0, &[
        Msg::text("felix", "Jordan,\n\nI've reviewed the Larkspur agreement. Two comments, both in section 7:\n\n- The uptime commitment is written as 99.95%. Our standard is 99.9%. Worth confirming that's intended.\n- The data residency clause names a region we don't currently host in.\n\nOtherwise it's fine to sign.\n\nFelix Brandauer\nQuarry Legal"),
        Msg::text("me", "Thanks Felix. The 99.95% was a typo on their side; I'll ask them to fix it. The residency clause is real, and Priya is checking with our hosting provider."),
    ]).folder("larkspur"),
    Script::new("work", "1:1 notes", 190.0, &[
        Msg::text("priya", "Quick notes from today so we both have them:\n\n- You'll own the conflict viewer through launch.\n- We'll revisit the on-call rotation in January.\n- Conference talk: yes, submit it.\n\nAnything I missed?"),
        Msg::text("me", "That's everything. Thanks for pushing on the talk."),
    ]).folder("archive"),
    Script::new("family", "Apple cake", 200.0, &[Msg::html("ruth", APPLE_CAKE)]),
    Script::new("family", "Car insurance renewal", 220.0, &[
        Msg::text("sasha", "Insurance renewal came through and it's up 18% on last year. I got two other quotes, both cheaper with the same cover. Shall I switch?").files(&[("renewal-quote.pdf", 240)]),
        Msg::text("me", "Switch. The first one looks better, and the excess is lower."),
    ]).folder("house"),
    Script::new("club", "Winter training plan", 300.0, &[
        Msg::text("henrik", "Attached is the winter plan. Ergs on Tuesday and Thursday evenings from December, water sessions on Sunday when the river allows. The head race is in March, so we'll build distance through January.").files(&[("winter-plan.pdf", 320)]),
    ]),
    Script::new("work", "Design review notes", 340.0, &[
        Msg::text("hana", "Notes from today's review:\n\n- Keep the sync status in the toolbar, not a banner.\n- Conflict markers need a second cue besides colour.\n- Next review in two weeks with the tablet layouts.").to(&["me", "priya"]),
        Msg::text("priya", "Thanks Hana. Agree on all three."),
    ]).folder("archive"),
    Script::new("personal", "Weekend away dates", 400.0, &[
        Msg::text("yusuf", "Okay, poll results are in: the weekend of the 17th wins. The cabin's booked. I'll send the money split once everyone's confirmed."),
        Msg::text("me", "I'm in. Send me the details whenever."),
    ]).folder("archive").labels(&["travel"]),
    Script::new("personal", "That dal recipe", 600.0, &[
        Msg::text("ana", "Here's the dal from Sunday. The trick is frying the spices separately and pouring them over at the end.\n\n- 250 g red lentils, rinsed\n- 1 onion, 3 garlic cloves, a thumb of ginger\n- 1 tsp each cumin seeds, mustard seeds, turmeric\n- 1 tin tomatoes\n\nSimmer the lentils with the turmeric for 20 minutes. Fry the onion, garlic and ginger, add the tomatoes, stir into the lentils. Fry the seeds in hot oil until they pop and tip it all over the top."),
    ]).folder("archive").labels(&["home"]),
    Script::new("personal", "Climbing on Thursday?", 700.0, &[
        Msg::text("sam", "Thursday after work? I want to try the new overhang."),
        Msg::text("me", "Yes, 6:30?"),
        Msg::text("sam", "See you there."),
    ]).folder("archive"),
    Script::new("work", "Welcome to Fieldnote", 1350.0, &[
        Msg::text("dev", "Jordan,\n\nWelcome aboard. Priya will get you set up this week; the first few days are mostly reading and meeting people. Don't feel you need to ship anything yet.\n\nGlad you're here.\n\nDev"),
    ]).folder("archive"),
    // Two conversations between people for the reader's turns, kept out of the inboxes (archived,
    // under Clients) so every list keeps its counts and order: a small order negotiated over six
    // messages (a double send, quoted history, phone signatures, a one-line reply, four photos)
    // and a ten-message print run (long enough for "So far").
    Script::new("studio", "A hanging sign for Castell Bakehouse", 0.8, &[
        Msg::text("mira", "Hi Jordan,\n\nJuliet at Wren & Fox gave me your name. We're opening Castell Bakehouse on Mill Lane next month and we'd love a proper hanging sign for the iron bracket above the door, something like the one outside their café.\n\nIs that something you make? Double-sided, painted, roughly 60 cm wide. We'd need it up before we open on the 12th.\n\nThanks,\nMira\n\nSent from my iPhone"),
        Msg::text("me", "Hi Mira,\n\nThanks for thinking of me, and congratulations on the opening. Yes, I can make that: a double-sided sign in painted oak, cut to an oval about 60 × 45 cm, with your name and a simple wheat mark on both faces, sealed for outdoors and hung on two short chains.\n\nBallpark is £380 to £450, depending on how much lettering and detail you'd like. That includes the design, two rounds of changes, the fixings and delivery in town.\n\nTo get the size right, could you send:\n\n1. A photo of the bracket and the shopfront, straight on if you can.\n2. The length of the bracket arm and the gap between its hooks.\n3. Your old sign or logo, if you have one.\n\nOnce I have those I'll send a sketch and a fixed price before cutting anything.\n\nBest,\nJordan\nEllis Studio"),
        Msg::text("mira", "Thanks Jordan, that sounds lovely. It's more than we'd planned though: we had about £250 set aside for the sign. Would single-sided, or a cheaper wood, bring it closer to that?\n\nSent from my iPhone"),
        Msg::text("mira", "Sorry, forgot to say: the bracket is only seen from the street side, so single-sided would be fine for us.\n\nSent from my iPhone"),
        Msg::text("me", "Hi Mira, fair enough. Single-sided in painted pine comes to £260 with the sketch and fixings, and the 12th is no problem if I have the photos and measurements by Friday."),
        Msg::text("mira", "Perfect, let's do that. Photos attached: the shopfront, the bracket with the tape measure on it, the old sign the last owners left (the size is about right) and one from across the street in the evening. The arm is 64 cm from the wall and the hooks are 52 cm apart.\n\nCould you send me the sketch before you start cutting? My partner wants a say in the lettering.\n\nThanks!\nMira\n\nSent from my iPhone")
            .files(&[("IMG_2041.jpeg", 124), ("IMG_2042.jpeg", 155), ("IMG_2043.jpeg", 136), ("IMG_2047.jpeg", 99)]),
    ]).folder("archive").labels(&["clients"]).late(&[3.2, 1.6, 0.05, 0.9, 17.5]),
    Script::new("studio", "Print run for the Wren & Fox menu boards", 300.0, &[
        Msg::text("oskar", "Hi Jordan,\n\nWe've got the final files, thanks. Before we print: matte or satin for the menu boards? Matte hides fingerprints better in a café.\n\nOskar\nInkwell Print"),
        Msg::text("me", "Matte, please. And could you print one test board first? I'd like to check the green on the real stock."),
        Msg::text("oskar", "The test board is done. The green is close but a shade darker than your proof, as before.").files(&[("test-board.jpg", 820)]),
        Msg::text("me", "That's darker than I'd like. Could you lift it by about five percent? Same as we did for the spring flyers."),
        Msg::text("oskar", "Lifted by five. A new test tomorrow morning."),
        Msg::text("oskar", "Test two is better: it matches the proof in daylight. Under the café's warm bulbs it reads a little brown, though."),
        Msg::text("me", "Warm light is how most people will see it. Can you lift it another three percent and we'll call it there?"),
        Msg::text("oskar", "Done. Test three is on its way to you by courier; it should reach you before noon."),
        Msg::text("me", "Got it, and that's the one. Go ahead with all six boards, matte, as test three."),
        Msg::text("oskar", "Printing tonight. They'll be ready on Thursday afternoon, and the invoice will come with them.\n\nOskar"),
    ]).folder("archive").labels(&["clients"]).late(&[5.0, 3.0, 20.0, 2.0, 16.0, 1.5, 18.0, 4.0, 2.0]),
    // A help desk's thread (the shape of a real one the reader was hard to read on): the person
    // asks a shop for a return, an automatic acknowledgement and an agent's reply each quote
    // everything above them in their HTML, with the desk's bold and underlined boilerplate, and
    // its software marks both Auto-Submitted; both replies are new. Archived, so no inbox changes.
    Script::new("personal", "Return request: order #48213", 0.15, &[
        Msg::text("me", "Hi Northlight team,\n\nI received order #48213 on 24 November: a mirrorless body, a 35 mm f/2 lens and two spare batteries. The shoot they were for has been cancelled, so I won't be using them. All three are new and still in their sealed boxes; only the shipping box has been opened.\n\nI know your policy is exchanges, but would you consider a refund (or store credit) for unopened items? I'm happy to pay return shipping.\n\nThanks,\nJordan"),
        Msg::html("northlight", "<div dir=\"ltr\"><p>Thanks! We've received your request. We'll get back to you as soon as possible. Please do not reply to this email or send in a new ticket by email or social media. <b>Starting another ticket or messaging us on social media will move you to the end of the line, because all emails are answered in the order they are received.</b></p><p>We'll be happy to help you very soon! Cheers!</p></div><div>On {when:0}, Jordan Ellis &lt;<a href=\"mailto:{me}\">{me}</a>&gt; wrote:</div><blockquote style=\"margin:0 0 0 .8ex;border-left:1px solid #ccc;padding-left:1ex\">Hi Northlight team,<br><br>I received order #48213 on 24 November: a mirrorless body, a 35 mm f/2 lens and two spare batteries. The shoot they were for has been cancelled, so I won't be using them. All three are new and still in their sealed boxes; only the shipping box has been opened.<br><br>I know your policy is exchanges, but would you consider a refund (or store credit) for unopened items? I'm happy to pay return shipping.<br><br>Thanks,<br>Jordan</blockquote>").auto(),
        Msg::html("northlight", "<div dir=\"ltr\"><p>Hello Jordan,</p><p>I'm happy to take any unopened item as a return. Just send me a photo of the items showing them still sealed and I can approve the return for you. We look forward to your response!</p><p><a href=\"https://northlightcameras.example/help\" style=\"color:#e8590c\"><u>Contact Us &amp; FAQ</u></a><br><i>If you have any questions or if there is anything else we can do for you, please let us know by responding directly to this email. <b><u>Starting a new ticket will not share your information with the agent who responds</u></b>, <u>and will delay the resolution of your issue.</u></i></p><p><b>Thank you for your support,</b></p><p>Sam Okafor<br><b>Northlight Customer Service Agent</b></p></div><div>On {when:1}, Northlight Cameras Support &lt;<a href=\"mailto:support@northlightcameras.example\">support@northlightcameras.example</a>&gt; wrote:</div><blockquote style=\"margin:0 0 0 .8ex;border-left:1px solid #ccc;padding-left:1ex\"><p>Thanks! We've received your request. We'll get back to you as soon as possible. Please do not reply to this email or send in a new ticket by email or social media. <b>Starting another ticket or messaging us on social media will move you to the end of the line, because all emails are answered in the order they are received.</b></p><p>We'll be happy to help you very soon! Cheers!</p><div>On {when:0}, Jordan Ellis &lt;<a href=\"mailto:{me}\">{me}</a>&gt; wrote:</div><blockquote style=\"margin:0 0 0 .8ex;border-left:1px solid #ccc;padding-left:1ex\">Hi Northlight team,<br><br>I received order #48213 on 24 November: a mirrorless body, a 35 mm f/2 lens and two spare batteries. The shoot they were for has been cancelled, so I won't be using them. All three are new and still in their sealed boxes; only the shipping box has been opened.<br><br>I know your policy is exchanges, but would you consider a refund (or store credit) for unopened items? I'm happy to pay return shipping.<br><br>Thanks,<br>Jordan</blockquote></blockquote>").auto(),
    ]).folder("archive").unread_last(2).own_quotes().late(&[0.01, 0.3]),
];
