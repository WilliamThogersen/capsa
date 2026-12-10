use crate::app::{CapsaApp, Selected};
use crate::core::activity::Entry;
use crate::core::now_ms;
use crate::ui::detail::{header, page, section};
use crate::ui::list::status_of;
use crate::ui::{self, Palette, Tone};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{Context, Div, IntoElement, ParentElement, Styled, div, px};

impl CapsaApp {
    pub(crate) fn call_detail(&mut self, entry: &Entry, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = Palette::of(cx.theme());
        let now = now_ms();
        let (status, color) = status_of(entry, &p);
        let who = if entry.client.is_empty() { "unknown client".to_string() } else { entry.client.clone() };
        let key = entry.key.clone();
        let open_key = self.hub.vault().key(&key).is_some().then(|| {
            ui::button(
                "open-key",
                "Open key",
                Tone::Plain,
                &p,
                cx.listener(move |app, _, _, cx| {
                    app.section = crate::app::Section::Keys;
                    app.select(Selected::Key(key.clone()), cx);
                }),
            )
        });
        let fields = ui::panel(&p)
            .child(ui::field("Status", div().text_color(color).child(status), &p))
            .child(ui::field("Client", who, &p))
            .child(ui::field("Method", ui::mono(entry.method.clone()), &p))
            .child(ui::field("Path", ui::mono(entry.path.clone()), &p))
            .when(!entry.query.is_empty(), |el| el.child(ui::field("Query", ui::mono(entry.query.clone()).whitespace_normal(), &p)))
            .child(ui::field("When", format!("{} · {}", ui::when(entry.at, now, self.offset), ui::ago(entry.at, now)), &p))
            .child(ui::field("Took", format!("{} ms", entry.ms), &p).when(entry.note.is_empty(), gpui_kit::Styled::border_b_0))
            .when(!entry.note.is_empty(), |el| el.child(ui::field("Why", entry.note.clone(), &p).border_b_0()));
        let request = section("Request", body_panel(&entry.request, &p), &p);
        let response = section("Response", body_panel(&entry.response, &p), &p);
        page().child(header(&entry.key, format!("{} {}", entry.method, entry.path), &p).children(open_key)).child(fields).child(request).child(response)
    }
}

fn body_panel(text: &str, p: &Palette) -> Div {
    let shown = if text.is_empty() { ui::muted("Empty", p) } else { ui::mono(text.to_string()).whitespace_normal() };
    ui::panel(p).px_4().py(px(11.)).child(shown)
}
