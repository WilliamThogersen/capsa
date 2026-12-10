use crate::app::CapsaApp;
use crate::core::now_ms;
use crate::core::requests::KeyRequest;
use crate::ui::detail::{actions, header, note, page};
use crate::ui::{self, Palette, Tone};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{Context, IntoElement, ParentElement, Styled};

impl CapsaApp {
    pub(crate) fn request_detail(&mut self, request: &KeyRequest, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = Palette::of(cx.theme());
        let exists = self.hub.vault().key(&request.name).is_some();
        let add = request.clone();
        let name = request.name.clone();
        let why = if request.why.is_empty() { "No reason given".to_string() } else { format!("\u{201c}{}\u{201d}", request.why) };
        let fields = ui::panel(&p).child(ui::field("Upstream", ui::mono(request.upstream.clone()), &p)).child(ui::field("Reason", why, &p).border_b_0());
        let dismiss = ui::button(
            "dismiss-request",
            "Dismiss",
            Tone::Plain,
            &p,
            cx.listener(move |app, _, _, cx| {
                app.hub.requests.dismiss(&name);
                app.selected = None;
                cx.notify();
            }),
        );
        let fill = ui::button(
            "fill-request",
            "Add this key",
            Tone::Primary,
            &p,
            cx.listener(move |app, _, window, cx| {
                app.key_form.fill(None, Some(&add), window, cx);
                cx.notify();
            }),
        );
        page()
            .child(header(&request.name, format!("asked for {}", ui::ago(request.at, now_ms())), &p))
            .child(fields)
            .child(note("An agent wrote this. Nothing here is trusted: check the upstream before you paste a key.", &p))
            .when(exists, |el| el.child(note("A key with this name already exists.", &p)))
            .child(actions().when(!exists, |el| el.child(fill)).child(dismiss))
    }
}
