import type { PersonId } from "./directory";

// Conversations between people. Invented names, places and products.

export interface ScriptMessage {
  from: PersonId | "me";
  /** Recipients other than the sender; defaults to everyone else in the thread. */
  to?: Array<PersonId | "me">;
  cc?: PersonId[];
  text?: string;
  html?: string;
  files?: Array<[name: string, kb: number]>;
  invite?: { title: string; inDays: number; hour: number; minute: number; minutes: number; location: string };
}

export interface Script {
  account: string;
  subject: string;
  /** Hours ago of the newest message. */
  at: number;
  unread?: boolean;
  starred?: boolean;
  /** Folder key for folder accounts, or "archive" for label accounts. */
  box?: string;
  labels?: string[];
  msgs: ScriptMessage[];
}

export const scripts: Script[] = [
  {
    account: "family",
    subject: "Sunday afternoon",
    at: 0.3,
    unread: true,
    msgs: [
      {
        from: "sasha",
        text: "Mum says she can take Pip on Sunday afternoon if we want to go to the cinema. Anything you want to see?\n\nIf not, we could just go for a long lunch instead.",
      },
    ],
  },
  {
    account: "work",
    subject: "Lunch?",
    at: 0.6,
    unread: true,
    msgs: [{ from: "marcus", text: "Thai place or the new ramen counter? I can do 12:30." }],
  },
  {
    account: "work",
    subject: "Q1 planning doc, your section",
    at: 1.2,
    unread: true,
    msgs: [
      {
        from: "priya",
        text: "Hi Jordan,\n\nI've started the Q1 planning doc and left a section for sync reliability. Could you fill in the goals and rough sizing by Thursday? Two or three bullets each is plenty.\n\nI'd especially like your view on whether offline edits should ship before or after the conflict viewer.\n\nThanks,\nPriya",
      },
    ],
  },
  {
    account: "work",
    subject: "Flaky sync test on CI",
    at: 2.5,
    unread: true,
    msgs: [
      {
        from: "marcus",
        to: ["me", "tomas"],
        text: "The offline merge test failed three times this morning on CI but passes locally every time. I think it's the clock mocking: the test assumes the device clock and the server clock agree to the second.\n\nAnyone mind if I pin the clock in the fixture?",
      },
      {
        from: "tomas",
        text: "Go for it. I saw the same thing last week and assumed it was the runner. If you pin it, can you also drop the retry wrapper? It's been hiding this.",
      },
      {
        from: "marcus",
        text: "Pinned and removed the retry. Twelve green runs in a row. The pull request is up if either of you has ten minutes.",
      },
    ],
  },
  {
    account: "personal",
    subject: "Saturday?",
    at: 3,
    unread: true,
    msgs: [
      {
        from: "ana",
        text: "Are we still on for Saturday? I found a trail near the reservoir that's about 9 km with a café at the end, which feels like the right ratio.",
      },
      {
        from: "me",
        text: "Yes! What time were you thinking? I need to be back by 1 to help with Pip's party.",
      },
      { from: "ana", text: "Let's leave at 9. I'll drive. Bring the good thermos." },
      {
        from: "ana",
        text: "Actually the forecast says rain until 10, so maybe 10 instead? I'll text you on Saturday morning either way.",
      },
    ],
  },
  {
    account: "family",
    subject: "Pip's party on Saturday",
    at: 4,
    unread: true,
    msgs: [
      {
        from: "sasha",
        text: "Can you pick up the cake on Saturday morning? It's at the bakery on Mill Road, ready from 9. I've paid already, it's under Ellis.",
      },
      { from: "me", text: "Yes, after my walk with Ana. I'll be back by 1." },
      {
        from: "sasha",
        text: "Perfect. The party starts at 4 so that's plenty of time. Can you also grab candles? We have none, and seven is the number this year.",
      },
    ],
  },
  {
    account: "work",
    subject: "New empty states for the notebook view",
    at: 5,
    starred: true,
    msgs: [
      {
        from: "hana",
        text: "Here are the revised empty states. I took out the illustrations and kept one line of text and the action. Page 3 has the version for people who haven't synced yet.\n\nWould love your eyes on the sync copy before Friday's review.",
        files: [["notebook-empty-states.pdf", 2400]],
      },
      {
        from: "me",
        text: "These are much better. On page 3, \"Waiting for your first sync\" might read as stuck. What about \"Nothing here yet\" plus the sync button? Otherwise ship it.",
      },
      { from: "hana", text: "Good call. Updated in the same file, and I matched the tablet layout too." },
    ],
  },
  {
    account: "studio",
    subject: "Wren & Fox menu boards",
    at: 6,
    unread: true,
    starred: true,
    labels: ["clients"],
    msgs: [
      {
        from: "juliet",
        text: "Hi Jordan,\n\nWe love the new menu boards! Two small things: could the prices be a touch bigger, and could we swap the cinnamon bun drawing for the sourdough? The bun isn't on the winter menu.\n\nWould it be possible to have the files by the 5th? We're printing on the 8th.\n\nThanks so much,\nJuliet",
        files: [["menu-board-v2.png", 1600]],
      },
    ],
  },
  {
    account: "personal",
    subject: "Climbing gym membership",
    at: 8,
    msgs: [
      {
        from: "sam",
        text: "The gym is doing two-for-one on annual memberships until the end of the month. Want to split one? Works out to about 30 a month each, and they've finally fixed the showers.",
      },
    ],
  },
  {
    account: "work",
    subject: "Conflict viewer design review",
    at: 9,
    unread: true,
    msgs: [
      {
        from: "priya",
        to: ["me", "hana", "tomas"],
        text: "Booking an hour to go through the conflict viewer before we build it. Hana will walk us through the three options, and I'd like us to leave with one.\n\nPlease skim the doc beforehand if you can.",
        invite: { title: "Conflict viewer design review", inDays: 1, hour: 14, minute: 0, minutes: 60, location: "Room 2 and video call" },
      },
    ],
  },
  {
    account: "club",
    subject: "Crew list for Sunday",
    at: 12,
    unread: true,
    msgs: [
      {
        from: "fergus",
        cc: ["henrik"],
        text: "Morning all,\n\nCrews for Sunday's outing:\n\nEight: Doyle, Ellis, Brennan, Aas, Moreau, Kim, Shah, Novak. Cox: Rita.\nFour: Patel, Lowe, Grant, Ito.\n\nBoats on the water at 8:00. Please be at the boathouse by 7:30 to rig.\n\nFergus",
      },
    ],
  },
  {
    account: "work",
    subject: "Code freeze for 4.13",
    at: 16,
    msgs: [
      {
        from: "tomas",
        text: "Reminder that we freeze 4.13 on Monday. If you have anything that needs to go in, get it reviewed by Friday.\n\nRelease notes are in the usual doc. Please add a line for anything user-facing.",
      },
    ],
  },
  {
    account: "personal",
    subject: "Book club: December pick",
    at: 20,
    unread: true,
    msgs: [
      {
        from: "leah",
        to: ["me", "maya", "ana"],
        text: "Hi all,\n\nIt's my turn to pick for December. The shortlist:\n\n1. The Lighthouse Keeper's Almanac\n2. Salt and Distance\n3. A Year of Small Rooms\n\nVote by Sunday? We're at mine on the 14th. I'll make soup.",
      },
      { from: "maya", text: "Salt and Distance, no question. I've heard the ending is something else." },
    ],
  },
  {
    account: "work",
    subject: "Your laptop refresh",
    at: 26,
    unread: true,
    msgs: [
      {
        from: "grace",
        text: "Hi Jordan,\n\nYour laptop is due for a refresh this quarter, and the new ones arrived on Monday. Could you pick a 30-minute slot next week for the handover? IT will move your files across while you wait.\n\nSlots are Tuesday to Thursday, 10:00 to 16:00.\n\nGrace",
      },
    ],
  },
  {
    account: "family",
    subject: "Class trip consent form",
    at: 28,
    unread: true,
    box: "school",
    msgs: [
      {
        from: "anjali",
        text: "Dear parents and carers,\n\nClass 3 will visit the Riverside Museum on Wednesday 10 December. Please complete the attached consent form and return it by Friday 5 December. The trip costs 8, payable through the school payments page.\n\nChildren will need a packed lunch and a waterproof coat.\n\nKind regards,\nMrs Patel\nHillside Primary",
        files: [["trip-consent-form.pdf", 180]],
      },
    ],
  },
  {
    account: "work",
    subject: "All hands moved to Friday",
    at: 30,
    msgs: [
      {
        from: "dev",
        text: "Hi all,\n\nWe're moving this month's all hands to Friday so the Larkspur team can join for the first half. Same time, same link. Updated invite attached.\n\nDev",
        invite: { title: "All hands", inDays: 2, hour: 16, minute: 0, minutes: 60, location: "Main room and video call" },
      },
    ],
  },
  {
    account: "studio",
    subject: "Website quote for Brandt Cycles",
    at: 32,
    unread: true,
    msgs: [
      {
        from: "theo",
        text: "Hi Jordan,\n\nJuliet at Wren & Fox recommended you. We're a small bike repair shop and our website dates from 2014. We'd like something simple: opening hours, services and prices, and a way to book a repair.\n\nCould you give us a rough quote?\n\nTheo Brandt",
      },
    ],
  },
  {
    account: "personal",
    subject: "Your check-up on Tuesday",
    at: 36,
    msgs: [
      {
        from: "tara",
        text: "Hi Jordan,\n\nJust a reminder of your check-up on Tuesday 2 December at 09:40. Reply to this email if you need to change it.\n\nTara\nElm Street Dental",
      },
    ],
  },
  {
    account: "personal",
    subject: "Christmas plans",
    at: 44,
    starred: true,
    labels: ["family"],
    msgs: [
      {
        from: "carol",
        text: "Hello love,\n\nYour dad and I were wondering about Christmas. Would you all like to come to us this year, or shall we come to you? Either is fine, we just need to know before your dad books the train.\n\nLove, Mum",
      },
      {
        from: "me",
        text: "Hi Mum, we'd love to come to you. We'll drive up on the 23rd and stay until the 27th if that's alright. Pip is already asking about the dog.",
      },
      {
        from: "carol",
        text: "Wonderful! The dog will be thrilled. I'll make up the spare room. Does Sasha still not eat mushrooms?",
      },
    ],
  },
  {
    account: "work",
    subject: "Larkspur rollout: field teams in March",
    at: 50,
    unread: true,
    starred: true,
    box: "larkspur",
    msgs: [
      {
        from: "kemi",
        cc: ["priya"],
        text: "Hi Jordan,\n\nThanks for the call on Tuesday. As promised, attached is our rollout plan for the field teams. We're planning 140 devices in March, mostly in areas with patchy coverage, which is why offline sync matters so much to us.\n\nTwo questions:\n\n1. Can a notebook be edited on two devices while both are offline?\n2. Is there a way to see who changed what after they reconnect?\n\nBest,\nKemi Adebayo\nOperations, Larkspur Research",
        files: [["larkspur-rollout-plan.xlsx", 88]],
      },
    ],
  },
  {
    account: "family",
    subject: "No training this week",
    at: 52,
    msgs: [
      {
        from: "danny",
        text: "Hi all, the pitch is closed for resurfacing so there's no training on Thursday. Back to normal next week.\n\nSaturday's match is still on: 10:00 kick-off, please arrive by 9:30.\n\nDanny",
      },
    ],
  },
  {
    account: "personal",
    subject: "Boiler service on the 4th",
    at: 60,
    labels: ["home"],
    msgs: [
      {
        from: "nora",
        text: "Hi Jordan,\n\nThe annual boiler service is booked for Thursday the 4th between 8 and 12. The engineer will need access to the kitchen cupboard and the airing cupboard upstairs. If that doesn't work, let me know and I'll rebook.\n\nThanks,\nNora",
      },
      { from: "me", text: "Thursday works, someone will be home. Thanks for sorting it." },
    ],
  },
  {
    account: "club",
    subject: "Subscriptions for 2027",
    at: 70,
    box: "committee",
    msgs: [
      {
        from: "rita",
        text: "Jordan, as secretary could you send the subscription reminder to the full list this week? The rates are the same as last year. I've attached the updated member list.",
        files: [["members-2027.xlsx", 64]],
      },
      { from: "me", text: "Will do. I'll send it on Wednesday evening." },
    ],
  },
  {
    account: "work",
    subject: "Three tickets about duplicate entries",
    at: 74,
    msgs: [
      {
        from: "ines",
        text: "We've had three tickets this week about duplicate entries after reconnecting. All three are on Android, all three on version 4.12. I've attached the logs from the clearest one.\n\nNot urgent, but it's the same pattern each time.",
        files: [["support-logs-4.12.zip", 1300]],
      },
      {
        from: "me",
        text: "Thanks Inês. This looks like the retry issue Marcus just fixed. I'll confirm against the logs today and reply on the tickets.",
      },
    ],
  },
  {
    account: "studio",
    subject: "Proof for Wren & Fox",
    at: 76,
    msgs: [
      {
        from: "oskar",
        text: "Hi Jordan,\n\nProof attached for the menu boards. Please check the colours on page 2: the green has come out a little darker on our press.\n\nReply with approval or changes and we'll print.\n\nOskar\nInkwell Print",
        files: [["proof-wren-and-fox.pdf", 5200]],
      },
    ],
  },
  {
    account: "club",
    subject: "Joining the club",
    at: 90,
    msgs: [
      {
        from: "lucy",
        text: "Hello,\n\nI rowed at university but haven't been in a boat for about six years. Is there a way to come along to a session before joining properly? I'm happy to start in the novice group.\n\nThanks,\nLucy Brennan",
      },
      {
        from: "me",
        text: "Hi Lucy, welcome! Come along on Sunday at 7:30 and we'll put you in a four with others getting back into it. Bring warm layers.",
      },
      { from: "lucy", text: "Brilliant, see you Sunday." },
    ],
  },
  {
    account: "work",
    subject: "Sync latency numbers for October",
    at: 98,
    msgs: [
      {
        from: "olu",
        text: "October numbers are in. Median sync time dropped from 2.1 s to 1.4 s after the batching change. The 95th percentile barely moved though, still around 9 s, and it's almost all from devices that were offline for more than a day.\n\nCSV attached if you want to dig in.",
        files: [["sync-latency-october.csv", 412]],
      },
    ],
  },
  {
    account: "personal",
    subject: "Long time!",
    at: 100,
    msgs: [
      {
        from: "kofi",
        text: "Jordan! It's been far too long. I'm in town for a conference the week of the 8th. Dinner one night? I want to hear everything about the new job.\n\nKofi",
      },
    ],
  },
  {
    account: "work",
    subject: "Following up on Thursday's interview",
    at: 120,
    box: "hiring",
    msgs: [
      {
        from: "noor",
        text: "Hi Jordan,\n\nThank you for taking the time on Thursday. I enjoyed the conversation about conflict resolution, and I've kept thinking about the question on merging edits to the same paragraph. I wrote up a short note on how I'd approach it, attached in case it's useful.\n\nLooking forward to hearing from you.\n\nNoor Haddad",
        files: [["merge-approach-note.pdf", 210]],
      },
    ],
  },
  {
    account: "personal",
    subject: "Photos from the wedding",
    at: 130,
    labels: ["family"],
    msgs: [
      {
        from: "maya",
        text: "Finally got through all the photos. Here are a few of you two; the full album is coming once I've finished editing. The one by the lake is my favourite.",
        files: [
          ["lake.jpg", 3800],
          ["dancing.jpg", 2900],
          ["cake.jpg", 2100],
        ],
      },
    ],
  },
  {
    account: "studio",
    subject: "Invoice 2026-031",
    at: 140,
    labels: ["invoices"],
    box: "archive",
    msgs: [
      {
        from: "me",
        to: ["amara"],
        text: "Hi Amara,\n\nPlease find attached invoice 2026-031 for the drawings package. Payment terms are 30 days.\n\nThank you!\nJordan",
        files: [["invoice-2026-031.pdf", 96]],
      },
      { from: "amara", text: "Thanks Jordan, paid this morning. The drawings went down well with the planning committee." },
    ],
  },
  {
    account: "personal",
    subject: "Dad's 70th",
    at: 150,
    starred: true,
    labels: ["family"],
    msgs: [
      {
        from: "ben",
        text: "We should start planning Dad's 70th. I was thinking a lunch somewhere near them, maybe 20 people. Can you handle the guest list and I'll find a venue?",
      },
      { from: "me", text: "Deal. I'll get addresses from Mum without giving it away. Budget?" },
      { from: "ben", text: "Let's say 60 a head and see. I've got three places to call this week." },
    ],
  },
  {
    account: "work",
    subject: "Larkspur contract, two comments",
    at: 170,
    box: "larkspur",
    msgs: [
      {
        from: "felix",
        text: "Jordan,\n\nI've reviewed the Larkspur agreement. Two comments, both in section 7:\n\n- The uptime commitment is written as 99.95%. Our standard is 99.9%. Worth confirming that's intended.\n- The data residency clause names a region we don't currently host in.\n\nOtherwise it's fine to sign.\n\nFelix Brandauer\nQuarry Legal",
      },
      {
        from: "me",
        text: "Thanks Felix. The 99.95% was a typo on their side; I'll ask them to fix it. The residency clause is real, and Priya is checking with our hosting provider.",
      },
    ],
  },
  {
    account: "work",
    subject: "1:1 notes",
    at: 190,
    box: "archive",
    msgs: [
      {
        from: "priya",
        text: "Quick notes from today so we both have them:\n\n- You'll own the conflict viewer through launch.\n- We'll revisit the on-call rotation in January.\n- Conference talk: yes, submit it.\n\nAnything I missed?",
      },
      { from: "me", text: "That's everything. Thanks for pushing on the talk." },
    ],
  },
  {
    account: "family",
    subject: "Apple cake",
    at: 200,
    msgs: [
      {
        from: "ruth",
        html: `<div style="font-family:Georgia,serif;font-size:16px;line-height:1.5;color:#222">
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
</div>`,
      },
    ],
  },
  {
    account: "family",
    subject: "Car insurance renewal",
    at: 220,
    box: "house",
    msgs: [
      {
        from: "sasha",
        text: "Insurance renewal came through and it's up 18% on last year. I got two other quotes, both cheaper with the same cover. Shall I switch?",
        files: [["renewal-quote.pdf", 240]],
      },
      { from: "me", text: "Switch. The first one looks better, and the excess is lower." },
    ],
  },
  {
    account: "club",
    subject: "Winter training plan",
    at: 300,
    msgs: [
      {
        from: "henrik",
        text: "Attached is the winter plan. Ergs on Tuesday and Thursday evenings from December, water sessions on Sunday when the river allows. The head race is in March, so we'll build distance through January.",
        files: [["winter-plan.pdf", 320]],
      },
    ],
  },
  {
    account: "work",
    subject: "Design review notes",
    at: 340,
    box: "archive",
    msgs: [
      {
        from: "hana",
        to: ["me", "priya"],
        text: "Notes from today's review:\n\n- Keep the sync status in the toolbar, not a banner.\n- Conflict markers need a second cue besides colour.\n- Next review in two weeks with the tablet layouts.",
      },
      { from: "priya", text: "Thanks Hana. Agree on all three." },
    ],
  },
  {
    account: "personal",
    subject: "Weekend away dates",
    at: 400,
    box: "archive",
    labels: ["travel"],
    msgs: [
      {
        from: "yusuf",
        text: "Okay, poll results are in: the weekend of the 17th wins. The cabin's booked. I'll send the money split once everyone's confirmed.",
      },
      { from: "me", text: "I'm in. Send me the details whenever." },
    ],
  },
  {
    account: "personal",
    subject: "That dal recipe",
    at: 600,
    box: "archive",
    labels: ["home"],
    msgs: [
      {
        from: "ana",
        text: "Here's the dal from Sunday. The trick is frying the spices separately and pouring them over at the end.\n\n- 250 g red lentils, rinsed\n- 1 onion, 3 garlic cloves, a thumb of ginger\n- 1 tsp each cumin seeds, mustard seeds, turmeric\n- 1 tin tomatoes\n\nSimmer the lentils with the turmeric for 20 minutes. Fry the onion, garlic and ginger, add the tomatoes, stir into the lentils. Fry the seeds in hot oil until they pop and tip it all over the top.",
      },
    ],
  },
  {
    account: "personal",
    subject: "Climbing on Thursday?",
    at: 700,
    box: "archive",
    msgs: [
      { from: "sam", text: "Thursday after work? I want to try the new overhang." },
      { from: "me", text: "Yes, 6:30?" },
      { from: "sam", text: "See you there." },
    ],
  },
  {
    account: "work",
    subject: "Welcome to Fieldnote",
    at: 1350,
    box: "archive",
    msgs: [
      {
        from: "dev",
        text: "Jordan,\n\nWelcome aboard. Priya will get you set up this week; the first few days are mostly reading and meeting people. Don't feel you need to ship anything yet.\n\nGlad you're here.\n\nDev",
      },
    ],
  },
];
