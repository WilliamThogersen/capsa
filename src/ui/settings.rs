use crate::app::{CapsaApp, Section, Selected, login};
use crate::connect::Target;
use crate::core::Appearance;
use crate::ui::connect::{CALL, RUN, snippet};
use crate::ui::detail::{note, page, section};
use crate::ui::{self, Palette, Tone};
use anyhow::{Context as _, Result, ensure};
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement, SharedString, StatefulInteractiveElement as _, Styled, Window, div, px};

impl CapsaApp {
    pub(crate) fn render_settings(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = Palette::of(cx.theme());
        let body = page()
            .mx_auto()
            .child(ui::title("Settings", 32.))
            .child(section("General", self.general_panel(&p, cx), &p))
            .child(section("Connected apps", self.apps_panel(&p, cx), &p))
            .child(section("Gateway", self.gateway_panel(&p, cx), &p))
            .child(section("Command line", Self::cli_panel(&p), &p))
            .child(section("Data", self.data_panel(&p, cx), &p));
        v_flex()
            .flex_1()
            .min_w_0()
            .my(px(8.))
            .mr(px(8.))
            .rounded(px(14.))
            .border_1()
            .border_color(p.line)
            .bg(p.detail)
            .overflow_hidden()
            .child(ui::drag_region("drag-settings").h(px(14.)).w_full().flex_shrink_0())
            .child(self.render_approvals(cx))
            .child(div().id("settings").flex_1().min_h_0().overflow_y_scroll().child(body))
    }

    fn general_panel(&self, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let themes: Vec<_> = Appearance::ALL
            .iter()
            .map(|&a| {
                ui::segment(SharedString::from(format!("theme-{}", a.label())), a.label(), self.settings.appearance == a, p, cx.listener(move |app, _, window, cx| app.set_appearance(a, window, cx)))
            })
            .collect();
        let login = Switch::new("open-at-login").checked(self.login).on_click(cx.listener(|app, on: &bool, _, cx| {
            let result = login::set(*on);
            app.login = login::enabled();
            app.flash(result, cx);
        }));
        let notifications = Switch::new("notifications").checked(self.settings.notifications).on_click(cx.listener(|app, on: &bool, _, cx| {
            app.settings.notifications = *on;
            let result = app.settings.save(&app.dir);
            app.flash(result, cx);
        }));
        v_flex()
            .gap(px(8.))
            .child(
                ui::panel(p)
                    .child(ui::field("Theme", h_flex().child(ui::segments(p).children(themes)), p))
                    .child(ui::field("Open at login", h_flex().justify_end().child(login), p))
                    .child(ui::field("Notifications", h_flex().justify_end().child(notifications), p).border_b_0()),
            )
            .child(note("Notifications let you allow or deny a call without opening Capsa. When they are off, Capsa brings its window forward instead.", p))
    }

    fn apps_panel(&self, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let rows: Vec<_> = Target::ALL.iter().map(|&t| self.app_row(t, p, cx)).collect();
        v_flex().gap(px(8.)).child(ui::panel(p).children(rows)).child(note("Each app gets Capsa as an MCP server and a client of its own, with no keys. Allow keys under Clients.", p))
    }

    fn app_row(&self, target: Target, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let name = target.label();
        let connected = self.connected.contains(&target);
        let keys = self.hub.vault().clients.iter().find(|c| c.name == name).map_or(0, |c| c.keys.len());
        let sub = match (connected, keys) {
            (false, _) => "Not connected".to_string(),
            (true, 1) => "Connected · 1 key".to_string(),
            (true, n) => format!("Connected · {n} keys"),
        };
        let row = h_flex()
            .px_4()
            .py(px(10.))
            .gap_3()
            .items_center()
            .border_b_1()
            .border_color(p.line)
            .child(div().size(px(6.)).rounded_full().when(connected, |el| el.bg(ui::good())).when(!connected, |el| el.border_1().border_color(p.faint)))
            .child(v_flex().flex_1().gap(px(2.)).child(div().font_weight(FontWeight::MEDIUM).child(name)).child(div().text_size(px(12.)).text_color(p.muted).child(sub)));
        if !connected {
            return row.child(ui::button(SharedString::from(format!("connect-{name}")), "Connect", Tone::Primary, p, cx.listener(move |app, _, _, cx| app.connect_target(target, cx))));
        }
        let keys_button = ui::button(
            SharedString::from(format!("keys-{name}")),
            "Keys",
            Tone::Plain,
            p,
            cx.listener(move |app, _, _, cx| {
                app.section = Section::Clients;
                app.select(Selected::Client(name.to_string()), cx);
            }),
        );
        let disconnect = ui::button(SharedString::from(format!("disconnect-{name}")), "Disconnect", Tone::Danger, p, cx.listener(move |app, _, _, cx| app.disconnect_target(target, cx)));
        row.child(keys_button).child(disconnect)
    }

    fn gateway_panel(&self, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (color, status) = match &self.gateway_error {
            None => (ui::good(), format!("Running on http://127.0.0.1:{}", self.hub.port)),
            Some(e) => (ui::bad(), e.clone()),
        };
        let save = ui::button(
            "save-port",
            "Save",
            Tone::Plain,
            p,
            cx.listener(|app, _, _, cx| {
                let result = app.save_port(cx);
                app.flash(result, cx);
            }),
        );
        let pending = (self.settings.port != self.hub.port).then(|| note(format!("Capsa uses port {} after its next start.", self.settings.port), p));
        v_flex()
            .gap(px(8.))
            .child(
                ui::panel(p)
                    .child(ui::field("Status", h_flex().gap(px(8.)).items_center().child(div().size(px(6.)).rounded_full().bg(color)).child(ui::mono(status)), p))
                    .child(ui::field("Port", h_flex().gap_2().items_center().child(div().w(px(120.)).child(Input::new(&self.port_input))).child(save), p).border_b_0()),
            )
            .children(pending)
    }

    fn cli_panel(p: &Palette) -> impl IntoElement + use<> {
        let link = dirs::home_dir().map(|h| h.join(".local/bin/capsa")).filter(|l| l.exists());
        let installed = link.map_or_else(|| ui::muted("Not installed. Run scripts/install.sh in the Capsa repository.", p), |l| ui::mono(l.display().to_string()));
        v_flex()
            .gap(px(8.))
            .child(ui::panel(p).child(ui::field("capsa", installed, p).border_b_0()))
            .child(snippet("settings-run", RUN, "Runs a program with ANTHROPIC_BASE_URL, OPENAI_BASE_URL, CAPSA_<KEY>_URL and the API key variables set. Needs CAPSA_TOKEN.", p))
            .child(snippet("settings-call", CALL, "One call, JSON in and JSON out. Needs CAPSA_TOKEN.", p))
    }

    fn data_panel(&self, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let dir = self.dir.clone();
        let show = ui::button(
            "show-data",
            "Show in Finder",
            Tone::Plain,
            p,
            cx.listener(move |app, _, _, cx| {
                let result = std::process::Command::new("/usr/bin/open").arg(&dir).spawn().map(|_| ()).context("opening the folder in Finder");
                app.flash(result, cx);
            }),
        );
        ui::panel(p)
            .child(ui::field("Keys, clients and requests", "macOS Keychain, item \u{201c}capsa\u{201d}", p))
            .child(ui::field("Ledger and settings", h_flex().gap_2().items_center().child(ui::mono(self.dir.display().to_string()).flex_1().min_w_0()).child(show), p))
            .child(ui::field("Version", ui::mono(env!("CARGO_PKG_VERSION")), p).border_b_0())
    }

    fn set_appearance(&mut self, appearance: Appearance, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.appearance = appearance;
        let result = self.settings.save(&self.dir);
        self.apply_appearance(window, cx);
        self.flash(result, cx);
    }

    fn save_port(&mut self, cx: &Context<Self>) -> Result<()> {
        let typed = self.port_input.read(cx).value().trim().to_string();
        let port: u16 = typed.parse().with_context(|| format!("{typed} is not a port"))?;
        ensure!(port >= 1024, "use a port from 1024 up; lower ones need root");
        self.settings.port = port;
        self.settings.save(&self.dir)
    }
}
