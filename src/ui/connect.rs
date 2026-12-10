use crate::app::{CapsaApp, Section, Selected};
use crate::connect::{self, Target};
use crate::core::now_ms;
use crate::ui::detail::{note, page, section};
use crate::ui::{self, Palette, Tone};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{ClipboardItem, Context, IntoElement, ParentElement, SharedString, Styled, px};

pub const RUN: &str = "capsa run -- <command>";
pub const CALL: &str = "capsa call github /user";

impl CapsaApp {
    pub(crate) fn welcome(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = Palette::of(cx.theme());
        let entries = self.hub.activity.recent();
        let calls = ui::today(&entries, now_ms(), self.offset).count();
        let traffic = ui::panel(&p).px_4().py(px(14.)).child(
            v_flex().gap(px(10.)).child(h_flex().justify_between().child(ui::caps("All calls, last 60 min", &p)).child(ui::caps(&format!("{calls} today"), &p))).child(ui::bars(
                &ui::hour_of_calls(&entries, None, now_ms()),
                44.,
                None,
                &p,
            )),
        );
        let steps = self.first_steps(&p, cx);
        page()
            .child(ui::title("Your keys stay here.", 32.))
            .child(ui::muted("Agents and programs never get your API keys. They call through Capsa with a token of their own, and Capsa adds the key on the way out.", &p))
            .children(steps)
            .child(section("How a call flows", crate::ui::guide::flow(&p), &p))
            .child(traffic)
            .child(section("Agents", note("Connect Claude Code, Claude Desktop or Cursor under Settings. They get Capsa as an MCP server with no keys; allow keys per client.", &p), &p))
            .child(section("Programs", snippet("snippet-run", RUN, "Sets ANTHROPIC_BASE_URL, OPENAI_BASE_URL, CAPSA_<KEY>_URL and the API key variables. Needs CAPSA_TOKEN.", &p), &p))
            .child(section("Terminal", snippet("snippet-call", CALL, "JSON in, JSON out. Needs CAPSA_TOKEN.", &p), &p))
            .when_some(self.gateway_error.clone(), |el, e| el.child(note(format!("{e}. Change the port under Settings and restart Capsa."), &p).text_color(ui::bad())))
    }

    pub fn connect_target(&mut self, target: Target, cx: &mut Context<Self>) {
        let name = target.label();
        let result = std::env::current_exe().map_err(anyhow::Error::from).and_then(|exe| {
            let token = self.hub.change(|v| if v.clients.iter().any(|c| c.name == name) { v.new_client_token(name) } else { v.add_client(name, Vec::new(), now_ms()) })?;
            connect::connect(target, &token, &exe)
        });
        self.refresh_connected();
        match result {
            Ok(()) => {
                self.notice = None;
                self.section = Section::Clients;
                self.select(Selected::Client(name.to_string()), cx);
            }
            Err(e) => self.flash(Err(e), cx),
        }
    }

    pub fn disconnect_target(&mut self, target: Target, cx: &mut Context<Self>) {
        let result = connect::disconnect(target).and_then(|()| {
            self.hub.change(|v| {
                v.remove_client(target.label());
                Ok(())
            })
        });
        self.refresh_connected();
        self.selected = None;
        self.flash(result, cx);
    }
}

pub fn snippet(id: &'static str, text: &'static str, detail: &'static str, p: &Palette) -> impl IntoElement + use<> {
    ui::panel(p).px_4().py(px(12.)).child(
        v_flex()
            .gap(px(8.))
            .child(h_flex().gap_2().items_center().child(ui::mono(text).flex_1()).child(ui::button(SharedString::from(id), "Copy", Tone::Plain, p, move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
            })))
            .child(note(detail, p)),
    )
}
