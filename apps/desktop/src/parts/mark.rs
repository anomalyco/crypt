//! Marks for accounts and people: an account's initial on a small quiet chip, a person's initials
//! on a round avatar, and (Settings, adding an account, Agents) the logo of who an account's mail
//! is with, or of an agent, in its own colours on a tile (`crate::logos`). One grey for every
//! account's initial.

use inbox_core::format::initials;
use inbox_api::Account;
use rune::{El, TextStyle, row, text};
use rune_kit::Kit;

use crate::mail::dir;
use crate::theme;

thread_local! {
    /// Each account's mark, told apart from the others' (Dir::replace sets them).
    static MARKS: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The accounts' marks, each different: the name's initial; where two share it, the initial of
/// the address's domain (jordan@fieldnote.example F, jordan@ellis-studio.example E); else the initial and a number.
pub fn set_marks(accounts: &[Account]) {
    let mut out: Vec<(String, String)> = Vec::new();
    let initial = |s: &str| dir::initial(s).to_string();
    for a in accounts {
        let first = initial(&a.info.name);
        let clash = accounts.iter().filter(|b| initial(&b.info.name) == first).count() > 1;
        let mark = if !clash {
            first
        } else {
            let address = a.info.address.clone().unwrap_or_else(|| a.info.name.clone());
            let domain = address.rsplit_once('@').map(|(_, d)| initial(d));
            // Unique among the domains, and not another account's own initial or a mark given.
            let unique = domain.as_ref().filter(|d| {
                accounts.iter().filter(|b| b.info.address.as_deref().or(Some(&b.info.name)).and_then(|x| x.rsplit_once('@')).map(|(_, d)| initial(d)).as_ref() == Some(*d)).count() == 1
                    && !accounts.iter().any(|b| b.info.id != a.info.id && initial(&b.info.name) == **d)
                    && !out.iter().any(|(_, m)| m == *d)
            });
            match unique {
                Some(d) => d.clone(),
                None => format!("{first}{}", out.iter().filter(|(_, m)| m.starts_with(&first)).count() + 1),
            }
        };
        out.push((a.info.id.clone(), mark));
    }
    MARKS.set(out);
}

pub fn mark_of(account: &Account) -> String {
    MARKS.with_borrow(|m| m.iter().find(|(id, _)| *id == account.info.id).map(|(_, x)| x.clone())).unwrap_or_else(|| dir::initial(&account.info.name).to_string())
}

/// An account's mark (its initial, told apart from the others') on a `size` point rounded chip.
pub fn account_mark(k: &Kit, account: &Account, size: f32) -> El {
    let i = theme::ink(k.dark);
    let name = &account.info.name;
    let mark = mark_of(account);
    let size_font = if mark.chars().count() > 1 { (size * 0.46).round().max(8.0) } else { (size * 0.58).round().max(9.0) };
    row()
        .size(size, size)
        .radius((size * 0.28).round())
        .center()
        .fill(i.chip)
        .label(name.clone())
        .help(name.clone())
        .child(text(mark).font(TextStyle::new(size_font, 600.0).lh(size)).color(i.muted).a11y_hidden())
}

/// Who an account's mail is with, as far as Crypt can tell: how it signs in, else its IMAP server,
/// else its address's domain. Any other is drawn in the account's own colour (its hue, in degrees).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    Google,
    Apple,
    Microsoft,
    Yahoo,
    Fastmail,
    Proton,
    /// Another provider of the catalog whose logo Crypt draws (`catalog_art`), by its id.
    Catalog(&'static str),
    Other { hue: u16 },
}

impl Provider {
    /// `microsoft`: an account this app added through Microsoft's sign-in (the engine may call it
    /// IMAP). An account that signs in through Google is Google's whatever its domain (a Workspace
    /// address); an IMAP one by its server ("imap.gmail.com": Gmail by an app password), then by
    /// its address.
    pub fn of(a: &Account, microsoft: bool) -> Provider {
        let hue = a.info.hue.rem_euclid(360.0) as u16;
        if a.info.kind == "google" {
            return Provider::Google;
        }
        if microsoft || a.info.kind == "microsoft" || a.microsoft_registration.is_some() {
            return Provider::Microsoft;
        }
        if a.info.kind == "synthetic" {
            return Provider::Other { hue };
        }
        Provider::known(a.server.as_deref(), a.info.address.as_deref().unwrap_or_default()).unwrap_or(Provider::Other { hue })
    }

    /// One being added: what the address's lookup found (Google's or Microsoft's sign-in, or an
    /// IMAP server), then the address. None for one Crypt doesn't know.
    pub fn of_form(f: &crate::accounts::Form) -> Option<Provider> {
        use crate::accounts::{Kind, Provider as Found};
        let found = f.discovery.as_ref().map(|d| &d.provider);
        if f.kind == Kind::Google || matches!(found, Some(Found::Google)) {
            return Some(Provider::Google);
        }
        if f.kind == Kind::Microsoft || matches!(found, Some(Found::Microsoft)) {
            return Some(Provider::Microsoft);
        }
        let host = match found {
            Some(Found::Imap { host, .. }) => Some(host.as_str()),
            _ => Some(f.server.text.trim()).filter(|h| !h.is_empty()),
        };
        Provider::known(host, f.address.text.trim())
    }

    /// The server's host first, then the address's domain.
    fn known(host: Option<&str>, address: &str) -> Option<Provider> {
        let host = host.unwrap_or_default().trim().trim_end_matches('.').to_ascii_lowercase();
        let under = |d: &str| host == d || host.ends_with(&format!(".{d}"));
        let by_host = if under("gmail.com") || under("googlemail.com") {
            Some(Provider::Google)
        } else if under("office365.com") || under("outlook.com") || under("hotmail.com") || under("live.com") {
            Some(Provider::Microsoft)
        } else if under("mail.me.com") || under("icloud.com") {
            Some(Provider::Apple)
        } else if under("yahoo.com") {
            Some(Provider::Yahoo)
        } else if under("fastmail.com") || under("messagingengine.com") {
            Some(Provider::Fastmail)
        } else if under("proton.me") || under("protonmail.ch") {
            Some(Provider::Proton)
        } else {
            None
        };
        by_host.or_else(|| catalog(&host, address)).or_else(|| {
            let domain = address.rsplit_once('@').map(|(_, d)| d.trim().trim_end_matches('.').to_ascii_lowercase()).unwrap_or_default();
            // The part before the country ("hotmail" of hotmail.co.uk, "yahoo" of yahoo.fr).
            let first = domain.split('.').next().unwrap_or_default();
            match domain.as_str() {
                "gmail.com" | "googlemail.com" => Some(Provider::Google),
                "icloud.com" | "me.com" | "mac.com" => Some(Provider::Apple),
                "msn.com" | "passport.com" => Some(Provider::Microsoft),
                "ymail.com" | "rocketmail.com" => Some(Provider::Yahoo),
                "proton.me" | "pm.me" | "protonmail.com" | "protonmail.ch" => Some(Provider::Proton),
                "messagingengine.com" | "fastmail.fm" => Some(Provider::Fastmail),
                _ => match first {
                    "outlook" | "hotmail" | "live" | "windowslive" => Some(Provider::Microsoft),
                    "yahoo" => Some(Provider::Yahoo),
                    "fastmail" => Some(Provider::Fastmail),
                    _ => None,
                },
            }
        })
    }

    /// Its name, for a screen reader and a tooltip ("Mail server" for any other).
    pub fn name(self) -> &'static str {
        match self {
            Provider::Google => "Google",
            Provider::Apple => "iCloud",
            Provider::Microsoft => "Microsoft",
            Provider::Yahoo => "Yahoo",
            Provider::Fastmail => "Fastmail",
            Provider::Proton => "Proton Mail",
            Provider::Catalog(id) => inbox_api::providers::by_id(id).map_or("Mail server", |p| p.name),
            Provider::Other { .. } => "Mail server",
        }
    }

    /// Its logo, how much of the tile it takes (each set by eye so they weigh alike), and the tile
    /// it sits on: the app's neutral one, the brand's own colour (Yahoo's purple), or the account's own.
    fn art(self, dark: bool) -> Art {
        match self {
            Provider::Google => Art::on_tile(&crate::logos::GOOGLE, 0.56),
            Provider::Microsoft => Art::on_tile(&crate::logos::MICROSOFT, 0.5),
            Provider::Apple => Art::on_tile(&crate::logos::APPLE, 0.6).ink(one_colour(dark)),
            Provider::Yahoo => Art { logo: &crate::logos::YAHOO, share: 0.62, tile: rune::color::hex(crate::logos::YAHOO_PURPLE), ink: Some(rune::Color::WHITE) },
            Provider::Fastmail => Art::on_tile(if dark { &crate::logos::FASTMAIL_DARK } else { &crate::logos::FASTMAIL }, 0.6),
            Provider::Proton => Art::on_tile(&crate::logos::PROTON, 0.62),
            Provider::Catalog(id) => catalog_art(id, dark).unwrap_or(Art::tinted(NEW_ACCOUNT_HUE, dark)),
            Provider::Other { hue } => Art::tinted(hue, dark),
        }
    }
}

/// A provider of the catalog whose logo Crypt draws (`catalog_art`): by its IMAP server's host,
/// then by the address's domain (Yahoo! JAPAN's yahoo.co.jp before Yahoo's own, by "yahoo").
fn catalog(host: &str, address: &str) -> Option<Provider> {
    use inbox_api::providers::{Host, PROVIDERS, Server, of_address};
    let drawn = |p: &&inbox_api::providers::Provider| catalog_art(p.id, false).is_some();
    let by_host = PROVIDERS.iter().filter(drawn).find(|p| matches!(p.imap, Some(Server { host: Host::Fixed(h), .. }) if h == host));
    by_host.or_else(|| of_address(address).filter(drawn)).map(|p| Provider::Catalog(p.id))
}

/// What a logo's tile is drawn with.
struct Art {
    logo: &'static rune::Icon,
    share: f32,
    /// None: the app's neutral tile.
    tile: Option<rune::Color>,
    /// The colour of a one-colour logo (None: it has its own).
    ink: Option<rune::Color>,
}

impl Art {
    fn on_tile(logo: &'static rune::Icon, share: f32) -> Art {
        Art { logo, share, tile: None, ink: None }
    }
    fn ink(self, ink: rune::Color) -> Art {
        Art { ink: Some(ink), ..self }
    }
    /// The filled envelope in `hue`, on a tile of the same hue, quieter.
    fn tinted(hue: u16, dark: bool) -> Art {
        let h = hue as f32;
        let (tile, ink) = if dark { (rune::oklch(0.34, 0.06, h), rune::oklch(0.82, 0.11, h)) } else { (rune::oklch(0.93, 0.045, h), rune::oklch(0.52, 0.15, h)) };
        Art { logo: &crate::logos::ENVELOPE_FILLED, share: 0.6, tile: Some(tile), ink: Some(ink) }
    }
    fn draw(self, k: &Kit, name: &str, size: f32) -> El {
        let i = theme::ink(k.dark);
        row()
            .size(size, size)
            .radius((size * 0.28).round())
            .center()
            .fill(self.tile.unwrap_or(i.chip))
            .label(name.to_owned())
            .help(name.to_owned())
            .child(logo_icon(self.logo, (size * self.share).round(), self.ink.unwrap_or(i.text), i.muted))
    }
}

/// `logo` at `size` points, a one-colour one in `ink`. The web build draws no artwork in its own
/// colours (Rune's svg feature is off there): the envelope in `muted` takes its place.
fn logo_icon(logo: &'static rune::Icon, size: f32, ink: rune::Color, muted: rune::Color) -> El {
    let own_colours = ["fill=\"#", "stop-color=\"#"].iter().any(|p| logo.body.contains(p));
    if cfg!(target_arch = "wasm32") && own_colours {
        return rune::icon(&crate::logos::ENVELOPE_FILLED, size).color(muted).a11y_hidden();
    }
    rune::icon(logo, size).color(ink).a11y_hidden()
}

/// A surface tinted with a provider's colour: about a tenth of it in the fill and a third in the
/// edge, flat; the text on it keeps its contrast (the fill stays within a few percent of the
/// surface's lightness).
/// Mixed perceptually, the same shares read alike on both themes.
pub fn tinted(surface: rune::Color, edge: rune::Color, brand: rune::Color) -> (rune::Color, rune::Color) {
    (mix_perceptual(surface, brand, TINT_FILL), mix_perceptual(edge, brand, TINT_EDGE))
}

/// The provider's share of the sheet's fill and of its edge.
pub const TINT_FILL: f32 = 0.10;
pub const TINT_EDGE: f32 = 0.32;

/// `a` toward `b` by `t` in OKLab, so a tenth of a bright colour reads as a tenth on a dark
/// surface too (mixed as light, it overwhelms one).
fn mix_perceptual(a: rune::Color, b: rune::Color, t: f32) -> rune::Color {
    let (x, y) = (a.to_oklab(), b.to_oklab());
    rune::Color::from_oklab(std::array::from_fn(|i| x[i] + (y[i] - x[i]) * t))
}

/// Black on the light theme, white on the dark: a one-colour logo as its owner shows it.
fn one_colour(dark: bool) -> rune::Color {
    if dark { rune::Color::WHITE } else { rune::Color::BLACK }
}

/// An account's provider, its logo on a `size` point tile: what kind of account it is, said once,
/// so no word beside its name has to.
pub fn provider_mark(k: &Kit, provider: Provider, size: f32) -> El {
    provider.art(k.dark).draw(k, provider.name(), size)
}

/// `mark` beside two or more lines of text, centred on the first (`line` points tall) rather
/// than on them all.
pub fn on_first_line(mark: El, size: f32, line: f32) -> El {
    mark.self_start().mt(((line - size) / 2.0).round())
}

/// The account being added, its provider's logo, once Crypt knows who it's with.
pub fn form_mark(k: &Kit, f: &crate::accounts::Form, size: f32) -> Option<El> {
    Provider::of_form(f).map(|p| provider_mark(k, p, size))
}

/// A provider's colour by its id (`inbox_api::providers`), from the brand's own artwork.
pub fn brand_color(id: &str) -> Option<rune::Color> {
    inbox_api::providers::by_id(id)?.brand_color.and_then(rune::color::hex)
}

/// A provider's mark by its id: its logo where Crypt draws one (`crate::logos`), else the
/// generic mark on a tile of its own colour, so the sheet is still that provider's.
fn brand_art(id: &str, dark: bool) -> Option<Art> {
    let drawn = match id {
        "gmail" | "google-workspace" => Some(Provider::Google),
        "microsoft-outlook" | "microsoft-365" => Some(Provider::Microsoft),
        "icloud" => Some(Provider::Apple),
        "yahoo" => Some(Provider::Yahoo),
        "fastmail" => Some(Provider::Fastmail),
        "proton" | "proton-business" => Some(Provider::Proton),
        _ => None,
    };
    match drawn {
        Some(p) => Some(p.art(dark)),
        None => catalog_art(id, dark).or_else(|| brand_color(id).map(|c| Art { logo: &crate::logos::ENVELOPE_FILLED, share: 0.6, tile: Some(c), ink: Some(rune::Color::WHITE) })),
    }
}

/// The logo of another provider of the catalog, by its id, where Crypt draws one (`crate::logos`):
/// each on the app's neutral tile, or on its own colour where its app icon sets a white mark on it.
/// None for one awaiting its owner's permission (`crate::logos::AWAITING_PERMISSION`).
fn catalog_art(id: &str, dark: bool) -> Option<Art> {
    if crate::logos::AWAITING_PERMISSION.contains(&id) {
        return None;
    }
    Some(match id {
        "aol" => Art::on_tile(&crate::logos::AOL, 0.62).ink(one_colour(dark)),
        "gmx-net" | "gmx-com" => Art { logo: &crate::logos::GMX, share: 1.0, tile: rune::color::hex(crate::logos::GMX_TILE), ink: Some(rune::Color::WHITE) },
        "hey" => Art::on_tile(&crate::logos::HEY, 0.6).ink(one_colour(dark)),
        "libero" => Art::on_tile(&crate::logos::LIBERO, 0.66),
        "mail-ru" => Art { logo: &crate::logos::MAIL_RU, share: 1.0, tile: rune::color::hex(crate::logos::MAIL_RU_TILE), ink: Some(rune::Color::WHITE) },
        "naver" => Art { logo: &crate::logos::NAVER, share: 0.42, tile: rune::color::hex(crate::logos::NAVER_TILE), ink: Some(rune::Color::WHITE) },
        "orange" => Art { logo: &crate::logos::ORANGE, share: 1.0, tile: rune::color::hex(crate::logos::ORANGE_TILE), ink: Some(rune::Color::WHITE) },
        "seznam" => Art::on_tile(&crate::logos::SEZNAM_EMAIL, 0.68),
        "t-online" | "t-online-hu" => Art { logo: &crate::logos::TELEKOM, share: 1.0, tile: rune::color::hex(crate::logos::TELEKOM_TILE), ink: Some(rune::Color::WHITE) },
        "tuta" => Art { logo: &crate::logos::TUTA, share: 1.0, tile: rune::color::hex(crate::logos::TUTA_TILE), ink: Some(rune::Color::WHITE) },
        "web-de" => Art { logo: &crate::logos::WEB_DE, share: 1.0, tile: rune::color::hex(crate::logos::WEB_DE_TILE), ink: None },
        "yahoo-japan" => Art::on_tile(if dark { &crate::logos::YAHOO_JAPAN_DARK } else { &crate::logos::YAHOO_JAPAN }, 0.6),
        "yandex" | "yandex-360" => Art::on_tile(&crate::logos::YANDEX_MAIL, 0.66),
        "zoho-com" | "zoho-eu" | "zoho-in" | "zoho-au" | "zoho-jp" => Art::on_tile(&crate::logos::ZOHO_MAIL, 0.62),
        _ => return None,
    })
}

/// The mark the add-your-mail steps show: the provider's (`look`), else the generic one in the
/// colour a new mail-server account takes (its hue, 180: Settings shows it so once it's added).
pub fn look_mark(k: &Kit, look: Option<&crate::accounts::Look>, size: f32) -> El {
    let name = look.map_or("Mail server", |l| l.name.as_str()).to_owned();
    let art = look.and_then(|l| brand_art(&l.id, k.dark)).unwrap_or_else(|| Art::tinted(NEW_ACCOUNT_HUE, k.dark));
    art.draw(k, &name, size)
}

/// The hue the engine gives an account added by IMAP (inbox-store's imap.rs).
const NEW_ACCOUNT_HUE: u16 = 180;

/// The id a look's mark travels by (`El::matched`): the same mark in the field, on the next
/// step and beside the new account's name.
pub fn look_flight(look: Option<&crate::accounts::Look>) -> String {
    format!("add-logo-{}", look.map_or("server", |l| l.id.as_str()))
}

/// A sign-in button's logo (Google's G, Microsoft's squares) on a white tile, as both companies'
/// sign-in buttons show it on a coloured button.
pub fn sign_in_mark(microsoft: bool, size: f32) -> El {
    let logo = if microsoft { &crate::logos::MICROSOFT } else { &crate::logos::GOOGLE };
    row()
        .size(size, size)
        .radius((size * 0.25).round())
        .center()
        .fill(rune::Color::WHITE)
        .a11y_hidden()
        .child(logo_icon(logo, (size * if microsoft { 0.6 } else { 0.68 }).round(), rune::Color::BLACK, rune::Color::BLACK))
}

/// An agent's logo on a `size` point tile: OpenCode's, Claude's for Claude Code, OpenAI's for Codex;
/// any other the envelope in a colour of its own (from its id).
pub fn agent_mark(k: &Kit, id: &str, name: &str, size: f32) -> El {
    agent_art(id, k.dark).draw(k, name, size)
}

/// An agent's logo alone, `size` points, for a button that names it.
pub fn agent_logo(k: &Kit, id: &str, size: f32) -> El {
    let i = theme::ink(k.dark);
    let art = agent_art(id, k.dark);
    logo_icon(art.logo, size, art.ink.unwrap_or(i.text), i.muted)
}

fn agent_art(id: &str, dark: bool) -> Art {
    match id {
        crate::agents::OPENCODE_ID => Art::on_tile(if dark { &crate::logos::OPENCODE_DARK } else { &crate::logos::OPENCODE }, 0.56),
        crate::agents::CLAUDE_CODE_ID => Art::on_tile(&crate::logos::CLAUDE, 0.62),
        "codex" => Art::on_tile(&crate::logos::OPENAI, 0.6).ink(one_colour(dark)),
        other => Art::tinted((other.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(b))) % 360) as u16, dark),
    }
}

/// A person's initials on a round avatar.
pub fn avatar(k: &Kit, name: &str, size: f32) -> El {
    let i = theme::ink(k.dark);
    let font = TextStyle::new(if size < 30.0 { 10.5 } else { 12.0 }, 600.0).lh(14.0);
    row().size(size, size).radius(size / 2.0).center().fill(i.avatar).child(text(initials(name)).font(font).color(i.avatar_text)).a11y_hidden()
}
