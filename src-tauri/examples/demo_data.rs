//! Builds a demo workspace: 10 projects with 50-60 tickets each, in every
//! status, with descriptions (lists, tables, code, images), comments, labels,
//! epics, releases, due dates and creation dates spread over four months.
//!
//!     cargo run --example demo_data -- "C:\path\to\demo-folder"
//!
//! With `--empty` it makes a workspace as a fresh install has it: no
//! projects, and the Welcome screen not yet done. For screenshots of a first
//! launch:
//!
//!     cargo run --example demo_data -- --empty "C:\path\to\empty-folder"
//!
//! Then open it with the app: nextaskspace.exe --data-dir "C:\path\to\demo-folder"
//!
//! It only ever writes to a new folder: it refuses one that already holds a
//! NexTaskSpace database, so it can never touch real data. Everything goes
//! through the commands ntscli-task runs; then the dates are moved back in
//! time so lists, History and Today look lived in.

use std::error::Error;
use std::path::PathBuf;

use chrono::{Datelike, Duration, Local};
use nextaskspace_lib::blob::sha256_hex;
use nextaskspace_lib::cli;
use nextaskspace_lib::models::{Actor, BoardColumnInput, MoveTicket, SaveBoardSetup, TicketStatus};
use nextaskspace_lib::services::{board_columns, tickets};
use nextaskspace_lib::state::{AppPaths, AppState};
use serde_json::Value;

type Res<T> = Result<T, Box<dyn Error>>;

const DAY_MS: i64 = 86_400_000;
const HOUR_MS: i64 = 3_600_000;

// ---------------------------------------------------------------- random

/// Small deterministic generator: the same demo every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    /// A number in `lo..hi`.
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        if hi <= lo {
            return lo;
        }
        let span = u64::try_from(hi - lo).unwrap_or(1);
        lo + i64::try_from(self.next() % span).unwrap_or(0)
    }
    fn chance(&mut self, percent: i64) -> bool {
        self.range(0, 100) < percent
    }
    fn index(&mut self, len: usize) -> usize {
        usize::try_from(self.range(0, i64::try_from(len).unwrap_or(1))).unwrap_or(0)
    }
    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.index(items.len())]
    }
    fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = self.index(i + 1);
            items.swap(i, j);
        }
    }
}

// ---------------------------------------------------------------- content

struct Project {
    key: &'static str,
    name: &'static str,
    color: &'static str,
    about: &'static str,
    subjects: &'static [&'static str],
    labels: &'static [(&'static str, &'static str)],
    epics: &'static [&'static str],
    /// A shipped release and the next one.
    releases: (&'static str, &'static str),
    /// The kinds of work: (verb, ticket type).
    verbs: &'static [(&'static str, &'static str)],
    /// Main colour of its pictures.
    rgb: [u8; 3],
    code_lang: &'static str,
}

const SOFTWARE: &[(&str, &str)] = &[
    ("Fix crash in", "bug"),
    ("Fix wrong totals in", "bug"),
    ("Fix layout of", "bug"),
    ("Fix slow loading of", "bug"),
    ("Add filters to", "feature"),
    ("Add export to", "feature"),
    ("Add keyboard support to", "feature"),
    ("Add an empty state to", "feature"),
    ("Refactor", "chore"),
    ("Clean up", "chore"),
    ("Migrate", "chore"),
    ("Update dependencies of", "chore"),
    ("Write tests for", "task"),
    ("Document", "task"),
    ("Review", "task"),
    ("Polish", "task"),
    ("Speed up", "task"),
    ("Audit accessibility of", "task"),
];

const HOME: &[(&str, &str)] = &[
    ("Get quotes for", "task"),
    ("Order parts for", "task"),
    ("Measure", "task"),
    ("Fix the leak in", "bug"),
    ("Fix the crack in", "bug"),
    ("Paint", "feature"),
    ("Replace", "feature"),
    ("Install new lights in", "feature"),
    ("Clean out", "chore"),
    ("Book an electrician for", "chore"),
    ("Pick colours for", "task"),
    ("Sand and seal", "chore"),
];

const PROJECTS: &[Project] = &[
    Project {
        key: "WEB",
        name: "Storefront Web",
        color: "indigo",
        about: "The customer-facing shop: catalogue, cart and checkout.",
        subjects: &[
            "the checkout page",
            "the cart drawer",
            "product search",
            "the order history page",
            "the product gallery",
            "the wishlist",
            "the coupon field",
            "the address form",
            "the category menu",
            "the reviews section",
            "the size guide",
            "the account page",
        ],
        labels: &[
            ("checkout", "red"),
            ("seo", "teal"),
            ("perf", "amber"),
            ("a11y", "purple"),
            ("ui", "blue"),
        ],
        epics: &["Checkout v2", "Faster first load", "Accessibility pass"],
        releases: ("2026.10 Autumn", "2027.01 New year"),
        verbs: SOFTWARE,
        rgb: [79, 70, 229],
        code_lang: "ts",
    },
    Project {
        key: "AND",
        name: "Android App",
        color: "teal",
        about: "Native Android client, Kotlin and Compose.",
        subjects: &[
            "the login screen",
            "push notifications",
            "the offline cache",
            "the home feed",
            "deep links",
            "the settings screen",
            "the image picker",
            "the onboarding flow",
            "the home widget",
            "in-app updates",
            "the order tracker",
        ],
        labels: &[
            ("compose", "teal"),
            ("crash", "red"),
            ("tablet", "blue"),
            ("perf", "amber"),
        ],
        epics: &["Tablet layouts", "Crash-free 99.5%"],
        releases: ("4.2.0", "4.3.0"),
        verbs: SOFTWARE,
        rgb: [15, 118, 110],
        code_lang: "kotlin",
    },
    Project {
        key: "API",
        name: "Payments API",
        color: "blue",
        about: "Charges, refunds and payouts for every client.",
        subjects: &[
            "the refunds endpoint",
            "webhook retries",
            "the payout job",
            "idempotency keys",
            "the charges table",
            "rate limiting",
            "the currency converter",
            "the fraud check",
            "the invoice PDF",
            "API keys",
            "the audit log",
            "the sandbox",
        ],
        labels: &[
            ("security", "red"),
            ("db", "amber"),
            ("breaking", "purple"),
            ("ops", "graphite"),
        ],
        epics: &["Multi-currency", "PCI audit", "Webhooks v2"],
        releases: ("v3.8", "v3.9"),
        verbs: SOFTWARE,
        rgb: [37, 99, 235],
        code_lang: "rust",
    },
    Project {
        key: "DATA",
        name: "Data Pipeline",
        color: "amber",
        about: "Nightly loads, the warehouse and the dashboards on top.",
        subjects: &[
            "the orders loader",
            "the revenue dashboard",
            "the dedupe step",
            "the events schema",
            "the backfill script",
            "the cohort report",
            "the S3 export",
            "the data quality checks",
            "the retention model",
            "the funnel query",
            "the cost report",
        ],
        labels: &[
            ("sql", "amber"),
            ("dashboard", "blue"),
            ("late-data", "red"),
            ("infra", "graphite"),
        ],
        epics: &["Warehouse move", "Self-serve reports"],
        releases: ("Q3 close", "Q4 close"),
        verbs: SOFTWARE,
        rgb: [217, 119, 6],
        code_lang: "sql",
    },
    Project {
        key: "DOCS",
        name: "Docs Site",
        color: "purple",
        about: "Public developer docs and guides.",
        subjects: &[
            "the quickstart",
            "the API reference",
            "the search box",
            "code samples",
            "the changelog",
            "the migration guide",
            "the sidebar",
            "the glossary",
            "the webhooks guide",
            "the dark theme",
            "the 404 page",
        ],
        labels: &[
            ("content", "purple"),
            ("search", "teal"),
            ("broken-link", "red"),
        ],
        epics: &["Guides rewrite", "Search that works"],
        releases: ("Docs 12", "Docs 13"),
        verbs: SOFTWARE,
        rgb: [126, 34, 206],
        code_lang: "md",
    },
    Project {
        key: "DSN",
        name: "Design System",
        color: "rust",
        about: "Shared components, tokens and icons for every app.",
        subjects: &[
            "the button",
            "the date picker",
            "colour tokens",
            "the modal",
            "the table component",
            "the icon set",
            "the toast",
            "form fields",
            "the tabs",
            "the menu",
            "the spacing scale",
            "the tooltip",
        ],
        labels: &[
            ("tokens", "rust"),
            ("component", "blue"),
            ("a11y", "purple"),
            ("figma", "teal"),
        ],
        epics: &["Tokens v2", "Dark theme"],
        releases: ("ds 1.14", "ds 2.0"),
        verbs: SOFTWARE,
        rgb: [187, 47, 10],
        code_lang: "css",
    },
    Project {
        key: "OPS",
        name: "Infra and Ops",
        color: "graphite",
        about: "Servers, deploys, alerts and the on-call rota.",
        subjects: &[
            "the deploy pipeline",
            "the staging cluster",
            "disk alerts",
            "the backup job",
            "TLS certificates",
            "the on-call runbook",
            "the load balancer",
            "log retention",
            "the CDN config",
            "the VPN",
            "the status page",
        ],
        labels: &[
            ("incident", "red"),
            ("cost", "amber"),
            ("security", "purple"),
            ("k8s", "blue"),
        ],
        epics: &["Zero-downtime deploys", "Cost cut 20%"],
        releases: ("Platform 7", "Platform 8"),
        verbs: SOFTWARE,
        rgb: [63, 63, 70],
        code_lang: "yaml",
    },
    Project {
        key: "CRM",
        name: "Sales CRM",
        color: "red",
        about: "Leads, deals and the weekly pipeline review.",
        subjects: &[
            "the lead import",
            "the deal board",
            "email sync",
            "the forecast view",
            "contact merge",
            "the quote builder",
            "the activity timeline",
            "the territory rules",
            "the win/loss report",
            "calendar sync",
            "the mobile view",
        ],
        labels: &[
            ("sales-ask", "red"),
            ("integration", "teal"),
            ("report", "blue"),
        ],
        epics: &["Forecasting", "Gmail and Outlook sync"],
        releases: ("CRM 5.1", "CRM 5.2"),
        verbs: SOFTWARE,
        rgb: [220, 38, 38],
        code_lang: "py",
    },
    Project {
        key: "IOS",
        name: "iOS App",
        color: "#0EA5E9",
        about: "Native iPhone and iPad client in SwiftUI.",
        subjects: &[
            "the sign-in sheet",
            "the tab bar",
            "widgets",
            "the share extension",
            "Face ID unlock",
            "the photo uploader",
            "the order list",
            "background refresh",
            "the iPad split view",
            "haptics",
            "the paywall",
        ],
        labels: &[
            ("swiftui", "blue"),
            ("crash", "red"),
            ("ipad", "teal"),
            ("review", "amber"),
        ],
        epics: &["iPad first", "Widgets"],
        releases: ("6.4", "6.5"),
        verbs: SOFTWARE,
        rgb: [14, 165, 233],
        code_lang: "swift",
    },
    Project {
        key: "HOME",
        name: "Home Renovation",
        color: "#16A34A",
        about: "The flat: kitchen, bathroom and the balcony before spring.",
        subjects: &[
            "the kitchen cabinets",
            "the bathroom tiles",
            "the balcony door",
            "the hallway",
            "the bedroom wardrobe",
            "the living room floor",
            "the boiler",
            "the window frames",
            "the garden shed",
            "the study shelves",
            "the ceiling in the hall",
        ],
        labels: &[
            ("buy", "teal"),
            ("contractor", "amber"),
            ("weekend", "blue"),
            ("urgent", "red"),
        ],
        epics: &["Kitchen", "Bathroom"],
        releases: ("Before winter", "Before spring"),
        verbs: HOME,
        rgb: [22, 163, 74],
        code_lang: "text",
    },
];

fn description(
    rng: &mut Rng,
    p: &Project,
    subject: &str,
    kind: &str,
    image: Option<&str>,
) -> Option<String> {
    let s = subject;
    let pick = rng.range(0, 8);
    let code = code_sample(p.code_lang, s);
    let text = match (kind, pick) {
        (_, 0) => return None,
        ("bug", _) if pick < 4 => format!(
            "Seen by two customers this week.\n\n## Steps\n\n1. Open {s}\n2. Change anything and save\n3. Go back and open it again\n\n**Expected:** the change is there.\n\n**Actual:** the old value comes back, and sometimes this shows up:\n\n```text\nERROR  save failed: conflict on version 41 (have 40)\n  at save ({s})\n  at retry (3 of 3)\n```\n\nHappens on slow connections only."
        ),
        (_, 1) => format!(
            "## Why\n\n{s} is the most visited part of {name} after the home page, and it shows its age.\n\n## Done when\n\n- It works with the keyboard alone\n- It loads in under a second on a mid-range phone\n- The copy is reviewed\n- **Analytics** events still fire",
            name = p.name
        ),
        (_, 2) => format!(
            "We looked at three ways to do {s}:\n\n| Option | Effort | Risk | Notes |\n| --- | --- | --- | --- |\n| Patch what we have | 1 day | Low | Buys us a month |\n| Rewrite the part | 1 week | Medium | Fixes the root cause |\n| Buy a tool | 2 days | High | Monthly cost, lock-in |\n\nGoing with **rewrite** unless review says otherwise."
        ),
        (_, 3) => format!(
            "Proposed change for {s}:\n\n```{lang}\n{code}\n```\n\nKeep the old path behind a flag for one release.",
            lang = p.code_lang
        ),
        (_, 4) if image.is_some() => format!(
            "How {s} looks today:\n\n![{s}](attachments/{img}.png)\n\nThe spacing is off on the right and the main action is easy to miss.",
            img = image.unwrap_or_default()
        ),
        (_, 5) => format!(
            "Small one. {s} needs a once-over before the next release.\n\nSee the notes from the last review."
        ),
        (_, 6) => format!(
            "## Notes\n\n- Owner: me\n- Depends on the {other} work\n- *Not* urgent, but keeps coming up\n\n> Users keep asking about {s} in support tickets.",
            other = p.epics[0]
        ),
        _ => format!("Follow-up from the planning call about {s}."),
    };
    Some(text)
}

fn code_sample(lang: &str, subject: &str) -> String {
    match lang {
        "ts" => format!(
            "export function total(items: Item[]): number {{\n  // {subject}: round once, at the end\n  return Math.round(items.reduce((s, i) => s + i.price * i.qty, 0) * 100) / 100;\n}}"
        ),
        "kotlin" => format!(
            "// {subject}\nfun load(id: String): Flow<State> = flow {{\n    emit(State.Loading)\n    emit(runCatching {{ api.get(id) }}.fold(State::Ready, State::Failed))\n}}"
        ),
        "rust" => format!(
            "// {subject}\npub fn refund(c: &Charge, amount: Money) -> Result<Refund, Error> {{\n    if amount > c.refundable() {{\n        return Err(Error::TooMuch);\n    }}\n    Ok(Refund::new(c.id, amount))\n}}"
        ),
        "sql" => format!(
            "-- {subject}\nSELECT date_trunc('week', created_at) AS week,\n       count(*) AS orders,\n       sum(total) AS revenue\nFROM orders\nWHERE status = 'paid'\nGROUP BY 1\nORDER BY 1 DESC;"
        ),
        "css" => format!(
            "/* {subject} */\n.btn {{\n  height: var(--control-h);\n  padding: 0 var(--space-3);\n  border-radius: var(--radius-2);\n}}"
        ),
        "yaml" => format!(
            "# {subject}\ndeploy:\n  strategy: rolling\n  max_unavailable: 0\n  health_check: /healthz\n  timeout: 120s"
        ),
        "py" => format!(
            "# {subject}\ndef merge(a: Contact, b: Contact) -> Contact:\n    keep = a if a.updated_at > b.updated_at else b\n    return keep.copy(emails=sorted(set(a.emails) | set(b.emails)))"
        ),
        "swift" => format!(
            "// {subject}\nstruct OrderRow: View {{\n    let order: Order\n    var body: some View {{\n        LabeledContent(order.title, value: order.total, format: .currency(code: \"EUR\"))\n    }}\n}}"
        ),
        "md" => format!(
            "<!-- {subject} -->\n## Install\n\n    npm install @acme/sdk\n\nThen set `ACME_KEY` and run the sample."
        ),
        _ => format!(
            "{subject}\n- 2 x 2.4 m boards\n- screws 4 x 40, box of 200\n- filler, sandpaper 120 and 240"
        ),
    }
}

const COMMENTS: &[&str] = &[
    "Looked into this. It only happens when the cache is cold.",
    "Can we split this? The second half could wait for the next release.",
    "Done on my side, needs a review.",
    "Blocked until the vendor answers. I sent them a second email today.",
    "Tried it on the slow test phone:\n\n| Before | After |\n| --- | --- |\n| 2.8 s | 0.9 s |\n\nGood enough for now.",
    "The fix is small:\n\n```diff\n- if (items.length > 0)\n+ if (items?.length)\n```",
    "Moving this down: nobody asked for it in the last month.",
    "**Heads up:** this touches the same code as the release work, let's not merge both on Friday.",
    "Agreed with the plan above. I'll take the tests.",
    "Checked with support, three more people hit this last week.",
    "Still happens after the update. Steps:\n\n1. Clear the app data\n2. Sign in\n3. Open the list twice",
    "Notes from the call:\n\n- keep the old screen for a month\n- add a link back\n- measure how many use it",
];

const AGENT_COMMENTS: &[&str] = &[
    "I traced this to the retry loop: it reuses the old version number. A fix is ready in the branch `fix/retry-version`.",
    "Ran the test suite after the change: 214 passed, 0 failed.",
    "Summary of the change:\n\n- moved the rounding to one place\n- added 6 tests\n- no API change",
];

// ---------------------------------------------------------------- pictures

/// A PNG with stored (uncompressed) deflate blocks: no extra crates.
fn png(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    fn crc_table() -> [u32; 256] {
        let mut t = [0u32; 256];
        for (n, slot) in t.iter_mut().enumerate() {
            let mut c = u32::try_from(n).unwrap_or(0);
            for _ in 0..8 {
                c = if c & 1 == 1 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
            *slot = c;
        }
        t
    }
    fn chunk(out: &mut Vec<u8>, table: &[u32; 256], kind: &[u8], data: &[u8]) {
        out.extend_from_slice(&u32::try_from(data.len()).unwrap_or(0).to_be_bytes());
        let mut crc = 0xFFFF_FFFFu32;
        for &b in kind.iter().chain(data) {
            crc = table[usize::from((crc as u8) ^ b)] ^ (crc >> 8);
        }
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        out.extend_from_slice(&(crc ^ 0xFFFF_FFFF).to_be_bytes());
    }
    let table = crc_table();
    let row = usize::try_from(width).unwrap_or(0) * 3;
    let mut raw = Vec::with_capacity((row + 1) * usize::try_from(height).unwrap_or(0));
    for line in rgb.chunks(row) {
        raw.push(0);
        raw.extend_from_slice(line);
    }
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65_535).collect();
    for (i, b) in blocks.iter().enumerate() {
        z.push(u8::from(i + 1 == blocks.len()));
        let len = u16::try_from(b.len()).unwrap_or(0);
        z.extend_from_slice(&len.to_le_bytes());
        z.extend_from_slice(&(!len).to_le_bytes());
        z.extend_from_slice(b);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + u32::from(x)) % 65_521;
        b = (b + a) % 65_521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());

    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(&mut out, &table, b"IHDR", &ihdr);
    chunk(&mut out, &table, b"IDAT", &z);
    chunk(&mut out, &table, b"IEND", &[]);
    out
}

struct Canvas {
    w: usize,
    h: usize,
    px: Vec<u8>,
}

impl Canvas {
    fn new(w: usize, h: usize, bg: [u8; 3]) -> Self {
        Self {
            w,
            h,
            px: bg.repeat(w * h),
        }
    }
    fn rect(&mut self, x: usize, y: usize, w: usize, h: usize, c: [u8; 3]) {
        for yy in y..(y + h).min(self.h) {
            for xx in x..(x + w).min(self.w) {
                let i = (yy * self.w + xx) * 3;
                self.px[i..i + 3].copy_from_slice(&c);
            }
        }
    }
    fn png(&self) -> Vec<u8> {
        png(
            u32::try_from(self.w).unwrap_or(0),
            u32::try_from(self.h).unwrap_or(0),
            &self.px,
        )
    }
}

fn mix(a: [u8; 3], b: [u8; 3], t: u16) -> [u8; 3] {
    let m = |x: u8, y: u8| {
        u8::try_from((u16::from(x) * (100 - t) + u16::from(y) * t) / 100).unwrap_or(0)
    };
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

/// A mock screen (variant 0) or a bar chart (variant 1), in the project's colour.
fn picture(rgb: [u8; 3], variant: u8, rng: &mut Rng) -> Vec<u8> {
    let (w, h) = (360, 220);
    let white = [255, 255, 255];
    let soft = mix(white, rgb, 12);
    let mut c = Canvas::new(w, h, [247, 247, 245]);
    if variant == 0 {
        c.rect(0, 0, w, 28, rgb);
        c.rect(0, 28, 72, h - 28, soft);
        for i in 0..4 {
            c.rect(10, 44 + i * 22, 50, 8, mix(soft, rgb, 35));
        }
        for i in 0..3 {
            let x = 88 + i * 90;
            c.rect(x, 44, 80, 60, white);
            c.rect(x + 8, 54, 40, 8, mix(white, rgb, 60));
            c.rect(x + 8, 70, 60, 20, mix(white, rgb, 20));
        }
        c.rect(88, 118, 260, 88, white);
        for i in 0..4 {
            let len = usize::try_from(rng.range(80, 230)).unwrap_or(100);
            c.rect(98, 130 + i * 18, len, 7, mix(white, [60, 60, 66], 30));
        }
    } else {
        c.rect(20, 20, w - 40, h - 40, white);
        c.rect(36, h - 36, w - 72, 2, [200, 200, 205]);
        for i in 0..8 {
            let bh = usize::try_from(rng.range(30, 140)).unwrap_or(60);
            c.rect(
                48 + i * 34,
                h - 36 - bh,
                22,
                bh,
                mix(white, rgb, if i == 7 { 100 } else { 55 }),
            );
        }
    }
    c.png()
}

// ---------------------------------------------------------------- running

struct Seed {
    state: AppState,
    dir: PathBuf,
}

impl Seed {
    /// Runs one ntscli-task command; `--json` output is parsed.
    fn run(&self, args: &[&str]) -> Res<Value> {
        let args: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = cli::run_in(&self.state.db, &self.dir, &args, &mut out, &mut err);
        if code != 0 {
            return Err(format!(
                "ntscli-task {} failed: {}",
                args.join(" "),
                String::from_utf8_lossy(&err).trim()
            )
            .into());
        }
        let text = String::from_utf8_lossy(&out);
        Ok(serde_json::from_str(&text).unwrap_or(Value::String(text.trim().to_string())))
    }
    /// Like `run`, but a refusal is only reported.
    fn try_run(&self, args: &[&str]) {
        if let Err(e) = self.run(args) {
            eprintln!("  skipped: {e}");
        }
    }
}

struct Made {
    id: String,
    closed: bool,
    /// Days ago it was created, and closed.
    created_days: i64,
    done_days: Option<i64>,
}

fn main() -> Res<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let empty = args.first().is_some_and(|a| a == "--empty");
    if empty {
        args.remove(0);
    }
    let dir = args
        .first()
        .map(PathBuf::from)
        .ok_or("Give the demo folder: cargo run --example demo_data -- [--empty] <folder>")?;
    if dir.join("nextaskspace.db").exists() {
        return Err(format!(
            "{} already holds a NexTaskSpace database. Pick a new, empty folder.",
            dir.display()
        )
        .into());
    }
    let state = AppState::init(AppPaths::new(&dir, &dir.join("logs")))?;
    if empty {
        println!("Done: an empty workspace in {}", dir.display());
        return Ok(());
    }
    let seed = Seed {
        state,
        dir: dir.clone(),
    };
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let today = Local::now().date_naive();
    let day = |offset: i64| {
        (today + Duration::days(offset))
            .format("%Y-%m-%d")
            .to_string()
    };

    for (k, v) in [
        ("onboarded", "true"),
        ("display_name", "John"),
        ("active_project_cap", "10"),
        ("wip_limit", "20"),
        ("today_focus_max", "5"),
    ] {
        seed.try_run(&["settings", "set", k, v]);
    }

    let img_dir = dir.join("demo-images");
    std::fs::create_dir_all(&img_dir)?;
    let mut made: Vec<Made> = Vec::new();

    for (pi, p) in PROJECTS.iter().enumerate() {
        println!("{} {}", p.key, p.name);
        seed.run(&[
            "project",
            "add",
            p.key,
            p.name,
            "--color",
            p.color,
            "--description",
            p.about,
        ])?;
        for &(name, color) in p.labels {
            seed.run(&["label", "create", p.key, name, "--color", color])?;
        }
        for &e in p.epics {
            seed.run(&["epic", "add", p.key, e])?;
        }
        seed.run(&["release", "add", p.key, p.releases.0, "--due", &day(-24)])?;
        seed.run(&[
            "release",
            "add",
            p.key,
            p.releases.1,
            "--due",
            &day(rng.range(12, 50)),
        ])?;

        // Three pictures per project, files to attach and hashes to embed.
        let mut images = Vec::new();
        for v in 0..3u8 {
            let bytes = picture(p.rgb, v % 2, &mut rng);
            let file = img_dir.join(format!(
                "{}-{}.png",
                p.key.to_lowercase(),
                ["screen", "chart", "screen-2"][usize::from(v)]
            ));
            std::fs::write(&file, &bytes)?;
            images.push((sha256_hex(&bytes), file));
        }

        // Titles: every verb with every subject, shuffled.
        let mut titles: Vec<(String, &str, &str)> = Vec::new();
        for (verb, kind) in p.verbs {
            for s in p.subjects {
                titles.push((format!("{verb} {s}"), *kind, *s));
            }
        }
        rng.shuffle(&mut titles);
        let n = usize::try_from(rng.range(50, 61)).unwrap_or(55);
        titles.truncate(n);

        // Statuses: one or two in progress, a few in review, a third done.
        let in_progress = 1 + usize::from(pi % 2 == 0);
        let mut statuses: Vec<&str> = Vec::with_capacity(n);
        for i in 0..n {
            statuses.push(if i < in_progress {
                "in_progress"
            } else if i < in_progress + 3 {
                "review"
            } else {
                match rng.range(0, 100) {
                    0..=3 => "inbox",
                    4..=31 => "backlog",
                    32..=52 => "todo",
                    53..=89 => "done",
                    _ => "cancelled",
                }
            });
        }
        rng.shuffle(&mut statuses);

        // Oldest first, so keys go up with time.
        let mut ages: Vec<i64> = (0..n).map(|_| rng.range(1, 120)).collect();
        ages.sort_unstable_by(|a, b| b.cmp(a));

        for (i, (title, kind, subject)) in titles.iter().enumerate() {
            let status = statuses[i];
            let closed = matches!(status, "done" | "cancelled");
            let image = (rng.chance(45)).then(|| images[rng.index(images.len())].0.clone());
            let desc = description(&mut rng, p, subject, kind, image.as_deref());
            let priority = rng.pick(&[
                "low", "medium", "medium", "medium", "high", "high", "urgent",
            ]);
            let estimate = rng.pick(&["", "30", "60", "60", "90", "120", "240", "480"]);
            let mut args: Vec<String> = vec![
                "add".into(),
                p.key.into(),
                title.clone(),
                "--type".into(),
                (*kind).into(),
                "--priority".into(),
                priority.into(),
            ];
            if status != "cancelled" {
                args.extend(["--status".into(), status.into()]);
            }
            if !estimate.is_empty() {
                args.extend(["--estimate".into(), estimate.into()]);
            }
            if !closed && rng.chance(40) {
                args.extend(["--due".into(), day(rng.range(-12, 40))]);
            }
            for _ in 0..rng.range(0, 3) {
                let (l, _) = p.labels[rng.index(p.labels.len())];
                if !args.iter().any(|a| a == l) {
                    args.extend(["--label".into(), l.into()]);
                }
            }
            if let Some(d) = &desc {
                args.extend(["--description".into(), d.clone()]);
            }
            args.push("--json".into());
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            let t = seed.run(&refs)?;
            let key = t["key"].as_str().ok_or("add gave no key")?.to_string();
            let id: String = seed.state.db.read(|c| {
                Ok(c.query_row(
                    "SELECT id FROM tickets ORDER BY rowid DESC LIMIT 1",
                    [],
                    |r| r.get(0),
                )?)
            })?;

            if let Some(sha) = &image
                && let Some((_, file)) = images.iter().find(|(s, _)| s == sha)
            {
                seed.run(&["attach", &key, &file.to_string_lossy()])?;
            }
            if status == "cancelled" {
                seed.run(&[
                    "cancel",
                    &key,
                    "--reason",
                    rng.pick(&[
                        "Not needed any more",
                        "Duplicate of another ticket",
                        "Out of scope for this year",
                    ]),
                ])?;
            }

            // Epic, release, parked and blocked.
            let mut edit: Vec<String> = vec!["edit".into(), key.clone()];
            if rng.chance(55) {
                edit.extend(["--epic".into(), p.epics[rng.index(p.epics.len())].into()]);
            }
            if status == "done" && rng.chance(60) {
                edit.extend(["--release".into(), p.releases.0.into()]);
            } else if !closed && rng.chance(35) {
                edit.extend(["--release".into(), p.releases.1.into()]);
            }
            if matches!(status, "backlog" | "todo") && rng.chance(10) {
                edit.extend(["--parked".into(), "yes".into()]);
            } else if matches!(status, "todo" | "in_progress" | "review") && rng.chance(12) {
                edit.extend(["--blocked".into(), "yes".into()]);
            }
            if edit.len() > 2 {
                let refs: Vec<&str> = edit.iter().map(String::as_str).collect();
                seed.run(&refs)?;
            }

            // Comments, some from an agent.
            let comments = match rng.range(0, 10) {
                0..=3 => 0,
                4..=6 => 1,
                7..=8 => 2,
                _ => 4,
            };
            for _ in 0..comments {
                if rng.chance(25) {
                    seed.run(&[
                        "comment",
                        &key,
                        rng.pick(AGENT_COMMENTS),
                        "--agent",
                        "Claude Code",
                    ])?;
                } else {
                    seed.run(&["comment", &key, rng.pick(COMMENTS)])?;
                }
            }

            let created_days = ages[i];
            let done_days = closed.then(|| rng.range(0, created_days.max(1)));
            made.push(Made {
                id,
                closed,
                created_days,
                done_days,
            });
        }
        seed.try_run(&["release", "ship", p.key, p.releases.0]);
    }

    // A few planned for today, and some notes.
    let todo = seed.run(&["list", "--status", "todo", "--json"])?;
    if let Some(list) = todo.as_array() {
        for t in list
            .iter()
            .filter(|t| t["parked"] != Value::Bool(true))
            .take(3)
        {
            if let Some(k) = t["key"].as_str() {
                seed.try_run(&["plan", "add", k]);
            }
        }
    }
    seed.try_run(&[
        "note",
        "add",
        "Groceries",
        "--checklist",
        "--add-item",
        "Coffee",
        "--add-item",
        "Oat milk",
        "--add-item",
        "Bread",
    ]);
    seed.try_run(&[
        "note",
        "add",
        "Ideas",
        "--text",
        "Weekly review on Fridays. Try time-boxing the inbox.",
    ]);
    seed.try_run(&[
        "note",
        "add",
        "Call the plumber",
        "--text",
        "Ask about the boiler pressure and the bathroom tap.",
    ]);

    board_columns(&seed)?;
    backdate(&seed, &made)?;
    println!("Done: {} tickets in {}", made.len(), dir.display());
    println!(
        "Open it with: nextaskspace.exe --data-dir \"{}\"",
        dir.display()
    );
    Ok(())
}

/// Storefront Web gets board columns of its own: Next up inside Ready,
/// Design inside In progress and QA inside Review, with a task or two in each.
fn board_columns(seed: &Seed) -> Res<()> {
    let pid: String = seed.state.db.read(|c| {
        Ok(
            c.query_row("SELECT id FROM projects WHERE key = 'WEB'", [], |r| {
                r.get(0)
            })?,
        )
    })?;
    let col = |stage: TicketStatus, name: &str| BoardColumnInput {
        id: None,
        stage,
        name: name.into(),
    };
    let setup = seed.state.db.write(&Actor::Me, |w| {
        board_columns::save(
            w,
            &pid,
            SaveBoardSetup {
                stage_names: Default::default(),
                columns: vec![
                    col(TicketStatus::Todo, "Next up"),
                    col(TicketStatus::InProgress, "Design"),
                    col(TicketStatus::Review, "QA"),
                ],
            },
        )
    })?;
    for c in &setup.columns {
        let take = if c.stage == TicketStatus::Todo { 2 } else { 1 };
        let ids: Vec<String> = seed.state.db.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id FROM tickets WHERE project_id = ?1 AND status = ?2
                 AND deleted_at IS NULL AND parked = 0 ORDER BY position LIMIT ?3",
            )?;
            let rows =
                stmt.query_map(rusqlite::params![pid, c.stage.as_str(), take], |r| r.get(0))?;
            Ok(rows.collect::<rusqlite::Result<Vec<String>>>()?)
        })?;
        for id in ids {
            seed.state.db.write(&Actor::Me, |w| {
                tickets::move_ticket(
                    w,
                    MoveTicket {
                        id: id.clone(),
                        status: c.stage,
                        position: None,
                        confirm_over_wip: Some(true),
                        reason: None,
                        board_column_id: Some(c.id.clone()),
                    },
                )
            })?;
        }
    }
    Ok(())
}

/// Moves each ticket and everything about it back to its made-up dates.
/// Closed tickets from before this week go to History, as the weekly close
/// would have done.
fn backdate(seed: &Seed, made: &[Made]) -> Res<()> {
    let now = Local::now();
    let now_ms = now.timestamp_millis();
    let monday = now.date_naive() - Duration::days(i64::from(now.weekday().num_days_from_monday()));
    let monday_ms = monday
        .and_hms_opt(0, 0, 0)
        .and_then(|d| d.and_local_timezone(Local).single())
        .map_or(now_ms, |d| d.timestamp_millis());
    let state = &seed.state;
    state.db.read(|c| {
        c.execute_batch("BEGIN")?;
        for (n, m) in made.iter().enumerate() {
            // A working-hours time on that day, different per ticket.
            let hour = i64::try_from(n % 9).unwrap_or(0) + 9;
            let created = now_ms - m.created_days * DAY_MS - (now_ms % DAY_MS) + hour * HOUR_MS;
            let created = created.min(now_ms - HOUR_MS);
            let shift = now_ms - created;
            for (table, cols) in [
                ("tickets", "created_at = created_at - ?1, updated_at = updated_at - ?1"),
                ("ticket_event", "at = at - ?1, created_at = created_at - ?1, updated_at = updated_at - ?1"),
                ("ticket_revision", "at = at - ?1, created_at = created_at - ?1, updated_at = updated_at - ?1"),
                ("attachments", "created_at = created_at - ?1, updated_at = updated_at - ?1"),
            ] {
                let key = if table == "tickets" { "id" } else { "ticket_id" };
                c.execute(&format!("UPDATE {table} SET {cols} WHERE {key} = ?2"), rusqlite::params![shift, m.id])?;
            }
            c.execute(
                "UPDATE activity_log SET ts = ts - ?1 WHERE entity_id = ?2",
                rusqlite::params![shift, m.id],
            )?;
            // Comments spread over the days after it was made.
            let ids: Vec<String> = {
                let mut s = c.prepare("SELECT id FROM comments WHERE ticket_id = ?1 ORDER BY created_at")?;
                let rows = s.query_map([&m.id], |r| r.get(0))?;
                rows.collect::<rusqlite::Result<_>>()?
            };
            let span = (now_ms - created).max(HOUR_MS);
            let count = i64::try_from(ids.len()).unwrap_or(1) + 1;
            for (j, cid) in ids.iter().enumerate() {
                let at = created + span * (i64::try_from(j).unwrap_or(0) + 1) / count / 2;
                c.execute(
                    "UPDATE comments SET created_at = ?1, updated_at = ?1 WHERE id = ?2",
                    rusqlite::params![at, cid],
                )?;
                c.execute("UPDATE activity_log SET ts = ?1 WHERE entity_id = ?2", rusqlite::params![at, cid])?;
            }
            if let (true, Some(d)) = (m.closed, m.done_days) {
                let done = (now_ms - d * DAY_MS - (now_ms % DAY_MS) + (hour + 2) * HOUR_MS).clamp(created + HOUR_MS, now_ms);
                let archived = (done < monday_ms).then(|| {
                    let next_monday = monday_ms - ((monday_ms - done) / (7 * DAY_MS)) * 7 * DAY_MS;
                    next_monday + 8 * HOUR_MS
                });
                c.execute(
                    "UPDATE tickets SET done_at = ?1, updated_at = ?1, archived_at = ?2 WHERE id = ?3",
                    rusqlite::params![done, archived, m.id],
                )?;
                c.execute(
                    "UPDATE ticket_event SET at = ?1 WHERE ticket_id = ?2 AND field IN ('status', 'cancel_reason')",
                    rusqlite::params![done, m.id],
                )?;
            } else {
                let touched = created + (now_ms - created) / 3;
                c.execute("UPDATE tickets SET updated_at = ?1 WHERE id = ?2", rusqlite::params![touched, m.id])?;
            }
        }
        c.execute_batch(
            "UPDATE projects SET created_at = (SELECT min(created_at) FROM tickets WHERE project_id = projects.id) - 3600000,
                                 last_activity_at = (SELECT max(updated_at) FROM tickets WHERE project_id = projects.id);
             UPDATE epics SET created_at = (SELECT min(created_at) FROM tickets WHERE project_id = epics.project_id);
             COMMIT;",
        )?;
        Ok(())
    })?;

    Ok(())
}
