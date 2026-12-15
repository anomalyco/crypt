// Sender HTML in the shapes real senders use: fixed-width tables, inline
// styles and their own backgrounds. Fluid up to 600 px so phones work.

const font = "-apple-system,BlinkMacSystemFont,'Segoe UI',Helvetica,Arial,sans-serif";

export function logo(initial: string, color: string, size = 40): string {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 40 40"><rect width="40" height="40" rx="10" fill="${color}"/><text x="20" y="26.5" font-family="Helvetica,Arial,sans-serif" font-size="18" font-weight="700" fill="#ffffff" text-anchor="middle">${initial}</text></svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

function picture(color: string, shape: "circle" | "mug" | "book" | "boot" | "lamp"): string {
  const shapes: Record<typeof shape, string> = {
    circle: '<circle cx="80" cy="60" r="34" fill="#ffffff" fill-opacity="0.75"/>',
    mug: '<rect x="54" y="34" width="44" height="52" rx="6" fill="#ffffff" fill-opacity="0.8"/><path d="M98 46h8a10 10 0 0 1 0 20h-8" stroke="#ffffff" stroke-opacity="0.8" stroke-width="6" fill="none"/>',
    book: '<rect x="56" y="26" width="48" height="66" rx="3" fill="#ffffff" fill-opacity="0.8"/><rect x="62" y="38" width="30" height="4" fill="#000000" fill-opacity="0.2"/>',
    boot: '<path d="M62 28h22v40h22a8 8 0 0 1 8 8v10H62z" fill="#ffffff" fill-opacity="0.8"/>',
    lamp: '<path d="M64 30h32l10 30H54z" fill="#ffffff" fill-opacity="0.8"/><rect x="77" y="60" width="6" height="22" fill="#ffffff" fill-opacity="0.8"/><rect x="62" y="82" width="36" height="6" rx="3" fill="#ffffff" fill-opacity="0.8"/>',
  };
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="160" height="120" viewBox="0 0 160 120"><rect width="160" height="120" fill="${color}"/>${shapes[shape]}</svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

export interface ReceiptInput {
  merchant: string;
  initial: string;
  color: string;
  heading: string;
  reference: string;
  dateText: string;
  items: Array<[name: string, qty: number, price: number]>;
  shipping?: number;
  address: string;
  /** Sender ships its own dark styles. */
  darkStyles?: boolean;
}

const money = (n: number) => `£${n.toFixed(2)}`;

export function receiptHtml(r: ReceiptInput): string {
  const subtotal = r.items.reduce((sum, [, qty, price]) => sum + qty * price, 0);
  const total = subtotal + (r.shipping ?? 0);
  const rows = r.items
    .map(
      ([name, qty, price]) => `<tr>
<td class="cell" style="padding:12px 0;border-top:1px solid #ececec;font-size:15px;color:#1f1f1f">${name}${qty > 1 ? ` <span class="muted" style="color:#777777">× ${qty}</span>` : ""}</td>
<td class="cell" style="padding:12px 0;border-top:1px solid #ececec;font-size:15px;color:#1f1f1f;text-align:right;white-space:nowrap">${money(qty * price)}</td>
</tr>`,
    )
    .join("");
  const dark = r.darkStyles
    ? `<style>@media (prefers-color-scheme: dark){.wrap{background:#17191c!important}.cell,.title{color:#ececec!important;border-color:#2c2f33!important}.muted{color:#a0a4a8!important}}</style>`
    : "";
  return `${dark}<div class="wrap" style="background:#ffffff;padding:32px 20px;font-family:${font}">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="max-width:520px;margin:0 auto;border-collapse:collapse">
<tr><td style="padding-bottom:28px"><img src="${logo(r.initial, r.color)}" width="40" height="40" alt="${r.merchant}" style="display:block;border-radius:10px"></td></tr>
<tr><td class="title" style="font-size:24px;line-height:30px;font-weight:700;color:#111111;padding-bottom:6px">${r.heading}</td></tr>
<tr><td class="muted" style="font-size:14px;color:#6b6b6b;padding-bottom:24px">${r.reference} · ${r.dateText}</td></tr>
<tr><td><table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="border-collapse:collapse">${rows}
${r.shipping ? `<tr><td class="cell muted" style="padding:12px 0;border-top:1px solid #ececec;font-size:15px;color:#6b6b6b">Delivery</td><td class="cell muted" style="padding:12px 0;border-top:1px solid #ececec;font-size:15px;color:#6b6b6b;text-align:right">${money(r.shipping)}</td></tr>` : ""}
<tr><td class="cell" style="padding:14px 0;border-top:2px solid #1f1f1f;font-size:16px;font-weight:700;color:#111111">Total</td><td class="cell" style="padding:14px 0;border-top:2px solid #1f1f1f;font-size:16px;font-weight:700;color:#111111;text-align:right">${money(total)}</td></tr>
</table></td></tr>
<tr><td class="muted" style="padding-top:28px;font-size:13px;line-height:19px;color:#6b6b6b">${r.address}</td></tr>
<tr><td class="muted" style="padding-top:20px;font-size:12px;line-height:18px;color:#8a8a8a">${r.merchant} · Questions about this order? Reply to this email.</td></tr>
</table></div>`;
}

export interface Story {
  title: string;
  text: string;
}

export interface NewsletterInput {
  name: string;
  issue: string;
  background: string;
  ink: string;
  muted: string;
  rule: string;
  accent: string;
  serif?: boolean;
  intro: string;
  stories: Story[];
  slug: string;
  darkStyles?: boolean;
}

export function newsletterHtml(n: NewsletterInput): string {
  const family = n.serif ? "'Iowan Old Style',Georgia,'Times New Roman',serif" : font;
  const stories = n.stories
    .map(
      (s, i) => `<tr><td style="padding:${i === 0 ? 8 : 24}px 0 0">
<h2 class="ink" style="margin:0 0 8px;font-family:${family};font-size:21px;line-height:27px;font-weight:700;color:${n.ink}">${s.title}</h2>
<p class="ink" style="margin:0 0 10px;font-size:16px;line-height:25px;color:${n.ink}">${s.text}</p>
<a class="link" href="https://${n.slug}.example/issue/${i + 1}" style="font-size:15px;color:${n.accent};text-decoration:underline">Read more</a>
</td></tr>`,
    )
    .join("");
  const dark = n.darkStyles
    ? `<style>@media (prefers-color-scheme: dark){.wrap{background:#141618!important}.ink{color:#e8e8e6!important}.muted{color:#a3a5a8!important}.rule{border-color:#2e3135!important}.link{color:#8cb8ff!important}}</style>`
    : "";
  return `${dark}<div class="wrap" style="background:${n.background};padding:36px 20px;font-family:${font}">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="max-width:580px;margin:0 auto;border-collapse:collapse">
<tr><td class="ink" style="font-family:${family};font-size:30px;line-height:36px;font-weight:700;color:${n.ink};letter-spacing:-0.01em">${n.name}</td></tr>
<tr><td class="muted rule" style="font-size:13px;color:${n.muted};padding:6px 0 18px;border-bottom:1px solid ${n.rule}">${n.issue}</td></tr>
<tr><td class="ink" style="padding:20px 0 4px;font-size:16px;line-height:25px;color:${n.ink}">${n.intro}</td></tr>
${stories}
<tr><td class="muted rule" style="padding-top:32px;margin-top:32px;font-size:12px;line-height:18px;color:${n.muted};border-top:1px solid ${n.rule}"><br>You're receiving ${n.name} because you subscribed. <a class="link" href="https://${n.slug}.example/unsubscribe" style="color:${n.muted}">Unsubscribe</a></td></tr>
</table></div>`;
}

export interface PromoInput {
  brand: string;
  initial: string;
  color: string;
  heroBackground: string;
  heroInk: string;
  headline: string;
  subline: string;
  cta: string;
  slug: string;
  products: Array<[name: string, price: number, tint: string, shape: "circle" | "mug" | "book" | "boot" | "lamp"]>;
}

export function promoHtml(p: PromoInput): string {
  const cells = p.products
    .map(
      ([name, price, tint, shape]) => `<td width="33%" style="padding:6px;vertical-align:top">
<img src="${picture(tint, shape)}" width="160" height="120" alt="${name}" style="display:block;width:100%;height:auto;border-radius:8px">
<div style="font-size:14px;line-height:20px;color:#1f1f1f;padding-top:8px">${name}</div>
<div style="font-size:14px;line-height:20px;color:#1f1f1f;font-weight:700">${money(price)}</div></td>`,
    )
    .join("");
  return `<div style="background:#f4f4f2;padding:28px 16px;font-family:${font}">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="max-width:580px;margin:0 auto;border-collapse:collapse;background:#ffffff">
<tr><td style="padding:20px 24px"><img src="${logo(p.initial, p.color, 32)}" width="32" height="32" alt="" style="vertical-align:middle;border-radius:8px"> <span style="font-size:17px;font-weight:700;color:#111111;vertical-align:middle;margin-left:6px">${p.brand}</span></td></tr>
<tr><td style="background:${p.heroBackground};padding:40px 28px;text-align:center">
<div style="font-size:30px;line-height:36px;font-weight:800;color:${p.heroInk}">${p.headline}</div>
<div style="font-size:16px;line-height:24px;color:${p.heroInk};opacity:0.85;padding:10px 0 22px">${p.subline}</div>
<a href="https://${p.slug}.example/sale" style="display:inline-block;background:${p.heroInk};color:${p.heroBackground};font-size:15px;font-weight:700;padding:12px 22px;border-radius:6px;text-decoration:none">${p.cta}</a>
</td></tr>
<tr><td style="padding:18px"><table role="presentation" width="100%" cellpadding="0" cellspacing="0"><tr>${cells}</tr></table></td></tr>
<tr><td style="padding:8px 24px 24px;font-size:12px;line-height:18px;color:#8a8a8a">You're getting this because you have an account with ${p.brand}. <a href="https://${p.slug}.example/preferences" style="color:#8a8a8a">Email preferences</a></td></tr>
</table></div>`;
}

export interface DeliveryInput {
  courier: string;
  initial: string;
  color: string;
  headline: string;
  detail: string;
  step: number;
  tracking: string;
}

export function deliveryHtml(d: DeliveryInput): string {
  const steps = ["Ordered", "Shipped", "Out for delivery", "Delivered"];
  const cells = steps
    .map((label, i) => {
      const done = i <= d.step;
      return `<td style="padding:0 4px;vertical-align:top;width:25%">
<div style="height:6px;border-radius:3px;background:${done ? d.color : "#e3e3e3"}"></div>
<div style="font-size:12px;line-height:16px;padding-top:8px;color:${done ? "#1f1f1f" : "#8a8a8a"};font-weight:${i === d.step ? 700 : 400}">${label}</div></td>`;
    })
    .join("");
  return `<div style="background:#ffffff;padding:32px 20px;font-family:${font}">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="max-width:520px;margin:0 auto;border-collapse:collapse">
<tr><td style="padding-bottom:24px"><img src="${logo(d.initial, d.color, 36)}" width="36" height="36" alt="${d.courier}" style="display:block;border-radius:9px"></td></tr>
<tr><td style="font-size:23px;line-height:29px;font-weight:700;color:#111111">${d.headline}</td></tr>
<tr><td style="font-size:15px;line-height:23px;color:#444444;padding:8px 0 24px">${d.detail}</td></tr>
<tr><td><table role="presentation" width="100%" cellpadding="0" cellspacing="0"><tr>${cells}</tr></table></td></tr>
<tr><td style="padding-top:28px;font-size:14px;color:#444444">Tracking number <b>${d.tracking}</b></td></tr>
<tr><td style="padding-top:20px"><a href="https://track.example/${d.tracking}" style="display:inline-block;background:${d.color};color:#ffffff;font-size:15px;font-weight:600;padding:11px 20px;border-radius:6px;text-decoration:none">Track parcel</a></td></tr>
</table></div>`;
}

export function socialHtml(network: string, color: string, initial: string, headline: string, quote: string | null, cta: string): string {
  return `<div style="background:#ffffff;padding:28px 20px;font-family:${font}">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="max-width:480px;margin:0 auto;border-collapse:collapse">
<tr><td style="padding-bottom:20px"><img src="${logo(initial, color, 32)}" width="32" height="32" alt="${network}" style="display:block;border-radius:16px"></td></tr>
<tr><td style="font-size:19px;line-height:26px;font-weight:600;color:#14171a">${headline}</td></tr>
${quote ? `<tr><td style="font-size:16px;line-height:24px;color:#3d4247;padding:12px 0 0">“${quote}”</td></tr>` : ""}
<tr><td style="padding-top:22px"><a href="https://${network.toLowerCase()}.example/notifications" style="display:inline-block;background:${color};color:#ffffff;font-size:15px;font-weight:600;padding:10px 20px;border-radius:999px;text-decoration:none">${cta}</a></td></tr>
<tr><td style="padding-top:28px;font-size:12px;line-height:18px;color:#8a8f94">${network} · Manage which emails you get in settings.</td></tr>
</table></div>`;
}
