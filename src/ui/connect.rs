use crate::app::CapsaApp;
use crate::connect::{self, Target};
use crate::core::now_ms;
use crate::ui;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, Theme, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{ClipboardItem, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div};

impl CapsaApp {
    pub(crate) fn render_connect(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let agents: Vec<_> = Target::ALL.iter().map(|&t| agent_row(t, &theme, cx)).collect();
        let run = "capsa run -- python summarize.py";
        let call = "capsa call github /user\ncapsa call github /repos/acme/shop/issues -X POST -d @issue.json";
        ui::page("Connect", "Agents get Capsa as an MCP server. Programs and the terminal use the capsa command.", &theme)
            .child(ui::card(&theme).overflow_hidden().child(v_flex().children(agents)))
            .child(snippet("connect-run", "Run a program with keys", "Sets ANTHROPIC_BASE_URL, OPENAI_BASE_URL, CAPSA_<KEY>_URL and the API key variables to Capsa. Needs CAPSA_TOKEN.", run, &theme))
            .child(snippet("connect-call", "One call from the terminal", "JSON in, JSON out. Needs CAPSA_TOKEN.", call, &theme))
            .when_some(self.gateway_error.clone(), |el, e| el.child(ui::muted(format!("{e}. Set \"port\" in ~/Library/Application Support/Capsa/settings.json and restart Capsa."), &theme)))
    }

    fn connect_target(&mut self, target: Target, cx: &mut Context<Self>) {
        let name = target.label();
        let result = std::env::current_exe().map_err(anyhow::Error::from).and_then(|exe| {
            let token = self.hub.change(|v| if v.clients.iter().any(|c| c.name == name) { v.new_client_token(name) } else { v.add_client(name, Vec::new(), now_ms()) })?;
            connect::connect(target, &token, &exe)
        });
        self.notice = match result {
            Ok(()) => Some(format!("{name} is connected. Allow it the keys it may use under Clients.")),
            Err(e) => Some(format!("{e:#}")),
        };
        cx.notify();
    }

    fn disconnect_target(&mut self, target: Target, cx: &mut Context<Self>) {
        let result = connect::disconnect(target).and_then(|()| {
            self.hub.change(|v| {
                v.remove_client(target.label());
                Ok(())
            })
        });
        self.flash(result, cx);
    }
}

fn agent_row(target: Target, theme: &Theme, cx: &mut Context<CapsaApp>) -> impl IntoElement + use<> {
    let connected = connect::is_connected(target);
    let id = SharedString::from(format!("connect-{}", target.label()));
    let button = if connected {
        Button::new(id).small().ghost().label("Disconnect").on_click(cx.listener(move |app, _, _, cx| app.disconnect_target(target, cx)))
    } else {
        Button::new(id).small().primary().label("Connect").on_click(cx.listener(move |app, _, _, cx| app.connect_target(target, cx)))
    };
    h_flex()
        .px_4()
        .py_3()
        .gap_3()
        .items_center()
        .border_b_1()
        .border_color(theme.border.opacity(0.4))
        .child(div().flex_1().font_weight(FontWeight::MEDIUM).child(target.label()))
        .when(connected, |el| el.child(ui::pill("Connected", ui::good(), theme)))
        .child(button)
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
