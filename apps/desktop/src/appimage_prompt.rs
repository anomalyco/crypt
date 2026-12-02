//! The standalone AppImage asks before installing anything. This window never opens mail.
use rune::{App, AppSpec, Cx, El, Tx, col, row, text, tok};

pub fn ask() {
    rune::set_app_id("ly.anoma.inbox");
    let mut spec = AppSpec::new("Add Crypt to Applications?", (460.0, 180.0), || (), view);
    spec.min_size = Some((420.0, 180.0));
    App::new(spec).args(["inbox".to_owned()]).tab_visits_controls(true).run();
}

fn view(_: &(), cx: &mut Cx<()>) -> El {
    let dark = cx.system_dark();
    sctk_adwaita::set_dark(dark);
    let theme = tok::theme(dark);
    let button = |label: &'static str, accept| {
        row().key(label).role("button").label(label).focusable(true)
            .px(14.0).h(32.0).center_y().radius(5.0).fill(theme.card)
            .child(text(label).color(theme.text))
            .on_press_tx(move |_: &mut (), tx: &mut Tx| {
                if accept { println!("integrate"); }
                tx.quit();
            })
    };
    col().w_full().h_full().padding(24.0).gap(14.0).fill(theme.bg)
        .child(text("Add Crypt to Applications?").font(tok::type_::TITLE).color(theme.text))
        .child(text("Open Crypt from your desktop and use crypt or inboxctl from ~/.local/bin.").wrap().color(theme.text_secondary))
        .child(row().gap(8.0).child(button("Add to Applications", true)).child(button("Skip", false)))
}
