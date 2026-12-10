use crate::app::CapsaApp;
use crate::ui;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, Theme, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{ClipboardItem, FontWeight, IntoElement, ParentElement, SharedString, Styled, div};

pub fn agent_instructions(port: u16) -> String {
    format!(
        "## API keys go through Capsa\n\
         Never ask me for an API key and never put one in a file, env var or command line.\n\
         Call APIs through the Capsa gateway: http://127.0.0.1:{port}/<key>/<path>, with the header `Capsa-Token: $CAPSA_TOKEN`.\n\
         SDKs: set the base URL to http://127.0.0.1:{port}/<key> and the API key to $CAPSA_TOKEN.\n\
         `capsa keys` lists the keys you may use. Missing one: `capsa request <name> --upstream <https url> --why \"<what for>\"`, then ask me to add it in the Capsa app.\n\
         A 403 from Capsa is my rule or my answer: do not work around it."
    )
}

impl CapsaApp {
    pub(crate) fn render_connect(&mut self, cx: &mut gpui_kit::Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let port = self.hub.port;
        let curl = format!("curl -H \"Capsa-Token: $CAPSA_TOKEN\" http://127.0.0.1:{port}/github/user");
        let sdk = format!("Anthropic(base_url=\"http://127.0.0.1:{port}/anthropic\", api_key=os.environ[\"CAPSA_TOKEN\"])");
        let status = match &self.gateway_error {
            None => ui::pill(format!("Running on 127.0.0.1:{port}"), ui::good(), &theme),
            Some(e) => ui::pill(e.clone(), ui::bad(), &theme),
        };
        ui::page("Connect", "How programs call APIs through Capsa.", &theme)
            .child(h_flex().gap_2().items_center().child(ui::row_label("Gateway", &theme)).child(status))
            .child(snippet("connect-curl", "Any HTTP client", "Put the key name first in the path, and send the client token.", &curl, &theme))
            .child(snippet("connect-sdk", "SDKs", "Point the base URL at the key, and use the client token as the API key. Capsa swaps it for the real key.", &sdk, &theme))
            .child(snippet("connect-agent", "Tell your agent", "Paste this into CLAUDE.md or your agent's instructions.", &agent_instructions(port), &theme))
            .when(self.gateway_error.is_some(), |el| {
                el.child(ui::muted("Another program uses the port. Quit it, or set \"port\" in ~/Library/Application Support/Capsa/settings.json and restart Capsa.", &theme))
            })
    }
}

fn snippet(id: &'static str, title: &'static str, detail: &'static str, text: &str, theme: &Theme) -> impl IntoElement + use<> {
    let copy = text.to_string();
    ui::card(theme).p_4().child(
        v_flex()
            .gap_2()
            .child(h_flex().gap_2().items_center().child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child(title)).child(
                Button::new(SharedString::from(id)).small().outline().icon(IconName::Copy).label("Copy").on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))),
            ))
            .child(ui::muted(detail, theme))
            .child(ui::mono(text.to_string()).p_3().rounded_md().bg(theme.background).whitespace_normal()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agent_instructions_name_the_port() {
        let text = agent_instructions(9000);
        assert!(text.contains("http://127.0.0.1:9000/<key>/<path>"));
        assert!(text.contains("capsa request"));
    }
}
