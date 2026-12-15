//! Sender HTML in the shapes real senders use: fixed-width tables, inline styles and their own
//! backgrounds. The reader shows the text derived from it (`html_text`); the markup is kept for
//! the HTML renderer that comes later.

const FONT: &str = "-apple-system,BlinkMacSystemFont,'Segoe UI',Helvetica,Arial,sans-serif";

fn money(n: f64) -> String {
    format!("£{n:.2}")
}

pub(crate) struct Receipt<'a> {
    pub merchant: &'a str,
    pub color: &'a str,
    pub reference: &'a str,
    pub date: &'a str,
    pub items: &'a [(&'a str, u32, f64)],
    pub shipping: Option<f64>,
    pub dark_styles: bool,
}

pub(crate) fn receipt(r: &Receipt<'_>) -> String {
    let subtotal: f64 = r.items.iter().map(|(_, qty, price)| f64::from(*qty) * price).sum();
    let total = subtotal + r.shipping.unwrap_or(0.0);
    let rows: String = r
        .items
        .iter()
        .map(|(name, qty, price)| {
            let count = if *qty > 1 { format!(r#" <span class="muted" style="color:#777777">&times; {qty}</span>"#) } else { String::new() };
            format!(
                r#"<tr><td class="cell" style="padding:12px 0;border-top:1px solid #ececec;font-size:15px;color:#1f1f1f">{name}{count}</td><td class="cell" style="padding:12px 0;border-top:1px solid #ececec;text-align:right">{}</td></tr>"#,
                money(f64::from(*qty) * price)
            )
        })
        .collect();
    let dark = if r.dark_styles {
        "<style>@media (prefers-color-scheme: dark){.wrap{background:#17191c!important}.cell,.title{color:#ececec!important}}</style>"
    } else {
        ""
    };
    let shipping = r.shipping.map_or(String::new(), |s| {
        format!(r#"<tr><td class="cell muted" style="padding:12px 0;color:#6b6b6b">Delivery</td><td class="cell muted" style="padding:12px 0;text-align:right">{}</td></tr>"#, money(s))
    });
    format!(
        r#"{dark}<div class="wrap" style="background:#ffffff;padding:32px 20px;font-family:{FONT}">
<table role="presentation" width="100%" style="max-width:520px;margin:0 auto">
<tr><td style="padding-bottom:28px"><img width="40" height="40" style="border-radius:10px;background:{color}"></td></tr>
<tr><td class="title" style="font-size:24px;font-weight:700;color:#111111">Thanks for your order</td></tr>
<tr><td class="muted" style="font-size:14px;color:#6b6b6b;padding-bottom:24px">{reference} &middot; {date}</td></tr>
<tr><td><table role="presentation" width="100%">{rows}{shipping}
<tr><td class="cell" style="padding:14px 0;border-top:2px solid #1f1f1f;font-weight:700">Total</td><td class="cell" style="padding:14px 0;border-top:2px solid #1f1f1f;font-weight:700;text-align:right">{total}</td></tr>
</table></td></tr>
<tr><td class="muted" style="padding-top:28px;font-size:13px;color:#6b6b6b">Jordan Ellis<br>14 Alder Row<br>Northfield</td></tr>
<tr><td class="muted" style="padding-top:20px;font-size:12px;color:#8a8a8a">{merchant} &middot; Questions about this order? Reply to this email.</td></tr>
</table></div>"#,
        color = r.color,
        reference = r.reference,
        date = r.date,
        total = money(total),
        merchant = r.merchant,
    )
}

pub(crate) struct Story {
    pub title: &'static str,
    pub text: &'static str,
}

pub(crate) struct Newsletter<'a> {
    pub name: &'a str,
    pub issue: &'a str,
    pub background: &'a str,
    pub ink: &'a str,
    pub accent: &'a str,
    pub intro: &'a str,
    pub stories: &'a [&'a Story],
    pub slug: &'a str,
}

pub(crate) fn newsletter(n: &Newsletter<'_>) -> String {
    let stories: String = n
        .stories
        .iter()
        .enumerate()
        .map(|(i, s)| {
            format!(
                r#"<tr><td style="padding-top:24px"><h2 class="ink" style="margin:0 0 8px;font-size:21px;color:{ink}">{title}</h2><p class="ink" style="margin:0 0 10px;font-size:16px;line-height:25px;color:{ink}">{text}</p><a class="link" href="https://{slug}.example/issue/{n}" style="color:{accent}">Read more</a></td></tr>"#,
                ink = n.ink,
                title = s.title,
                text = s.text,
                slug = n.slug,
                n = i + 1,
                accent = n.accent,
            )
        })
        .collect();
    let intro = if n.intro.is_empty() { String::new() } else { format!(r#"<tr><td class="ink" style="padding:20px 0 4px;font-size:16px">{}</td></tr>"#, n.intro) };
    format!(
        r#"<div class="wrap" style="background:{bg};padding:36px 20px;font-family:{FONT}">
<table role="presentation" width="100%" style="max-width:580px;margin:0 auto">
<tr><td class="ink" style="font-size:30px;font-weight:700;color:{ink}">{name}</td></tr>
<tr><td class="muted" style="font-size:13px;padding:6px 0 18px">{issue}</td></tr>
{intro}{stories}
<tr><td class="muted" style="padding-top:32px;font-size:12px">You're receiving {name} because you subscribed. <a href="https://{slug}.example/unsubscribe">Unsubscribe</a></td></tr>
</table></div>"#,
        bg = n.background,
        ink = n.ink,
        name = n.name,
        issue = n.issue,
        slug = n.slug,
    )
}

pub(crate) struct Promo<'a> {
    pub brand: &'a str,
    pub hero: &'a str,
    pub headline: &'a str,
    pub subline: &'a str,
    pub cta: &'a str,
    pub slug: &'a str,
    pub products: &'a [(&'a str, f64)],
}

pub(crate) fn promo(p: &Promo<'_>) -> String {
    let cells: String = p
        .products
        .iter()
        .map(|(name, price)| {
            let price = if *price > 0.0 { money(*price) } else { "Included".into() };
            format!(r#"<td width="33%" style="padding:6px"><img width="160" height="120" alt=""><div style="font-size:14px">{name}</div><div style="font-size:14px;font-weight:700">{price}</div></td>"#)
        })
        .collect();
    format!(
        r#"<div style="background:#f4f4f2;padding:28px 16px;font-family:{FONT}">
<table role="presentation" width="100%" style="max-width:580px;margin:0 auto;background:#ffffff">
<tr><td style="padding:20px 24px"><span style="font-size:17px;font-weight:700">{brand}</span></td></tr>
<tr><td style="background:{hero};padding:40px 28px;text-align:center"><div style="font-size:30px;font-weight:800">{headline}</div><div style="font-size:16px;padding:10px 0 22px">{subline}</div><a href="https://{slug}.example/sale" style="padding:12px 22px;border-radius:6px">{cta}</a></td></tr>
<tr><td style="padding:18px"><table role="presentation" width="100%"><tr>{cells}</tr></table></td></tr>
<tr><td style="padding:8px 24px 24px;font-size:12px;color:#8a8a8a">You're getting this because you have an account with {brand}. <a href="https://{slug}.example/preferences">Email preferences</a></td></tr>
</table></div>"#,
        brand = p.brand,
        hero = p.hero,
        headline = p.headline,
        subline = p.subline,
        slug = p.slug,
        cta = p.cta,
    )
}

pub(crate) struct Delivery<'a> {
    pub courier: &'a str,
    pub color: &'a str,
    pub headline: &'a str,
    pub detail: &'a str,
    pub step: usize,
    pub tracking: &'a str,
}

pub(crate) fn delivery(d: &Delivery<'_>) -> String {
    let steps = ["Ordered", "Shipped", "Out for delivery", "Delivered"];
    let cells: String = steps
        .iter()
        .enumerate()
        .map(|(i, label)| {
            let (bar, weight) = (if i <= d.step { d.color } else { "#e3e3e3" }, if i == d.step { 700 } else { 400 });
            format!(r#"<td style="padding:0 4px;width:25%"><div style="height:6px;border-radius:3px;background:{bar}"></div><div style="font-size:12px;padding-top:8px;font-weight:{weight}">{label}</div></td>"#)
        })
        .collect();
    // The courier's own site, as its address is ("Swift Courier", tracking@swiftcourier.example).
    let site = format!("{}.example", d.courier.to_ascii_lowercase().replace(' ', ""));
    format!(
        r#"<div style="background:#ffffff;padding:32px 20px;font-family:{FONT}">
<table role="presentation" width="100%" style="max-width:520px;margin:0 auto">
<tr><td style="padding-bottom:24px"><img width="36" height="36" alt="" style="background:{color}"></td></tr>
<tr><td style="font-size:23px;font-weight:700;color:#111111">{headline}</td></tr>
<tr><td style="font-size:15px;color:#444444;padding:8px 0 24px">{detail}</td></tr>
<tr><td><table role="presentation" width="100%"><tr>{cells}</tr></table></td></tr>
<tr><td style="padding-top:28px;font-size:14px">Tracking number <b>{tracking}</b></td></tr>
<tr><td style="padding-top:20px"><a href="https://{site}/track/{tracking}" style="background:{color};color:#ffffff;padding:11px 20px">Track parcel</a></td></tr>
<tr><td style="padding-top:24px;font-size:12px;color:#8a8a8a">{courier}</td></tr>
</table></div>"#,
        color = d.color,
        headline = d.headline,
        detail = d.detail,
        tracking = d.tracking,
        courier = d.courier,
    )
}

pub(crate) fn social(network: &str, color: &str, headline: &str, quote: Option<&str>, cta: &str) -> String {
    let quote = quote.map_or(String::new(), |q| format!(r#"<tr><td style="font-size:16px;color:#3d4247;padding:12px 0 0">&ldquo;{q}&rdquo;</td></tr>"#));
    let slug = network.to_lowercase();
    format!(
        r#"<div style="background:#ffffff;padding:28px 20px;font-family:{FONT}">
<table role="presentation" width="100%" style="max-width:480px;margin:0 auto">
<tr><td style="padding-bottom:20px"><img width="32" height="32" alt="" style="border-radius:16px;background:{color}"></td></tr>
<tr><td style="font-size:19px;font-weight:600;color:#14171a">{headline}</td></tr>
{quote}
<tr><td style="padding-top:22px"><a href="https://{slug}.example/notifications" style="background:{color};color:#ffffff;padding:10px 20px;border-radius:999px">{cta}</a></td></tr>
<tr><td style="padding-top:28px;font-size:12px;color:#8a8f94">{network} &middot; Manage which emails you get in settings.</td></tr>
</table></div>"#
    )
}
