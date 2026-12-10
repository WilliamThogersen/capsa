use crate::app::{CapsaApp, Section};
use crate::core::presets::{PRESETS, Preset, example_path};
use crate::core::vault::Key;
use crate::gateway::probe::{Probed, probe};
use crate::ui::detail::{note, section};
use crate::ui::{self, Palette, Tone};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{Context, Div, FontWeight, Hsla, IntoElement, ParentElement, SharedString, Styled, Window, div, px};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Testing {
    Running(String),
    Done(String, Box<Probed>),
}

const FLOW: [(&str, &str); 4] = [
    ("Agent asks", "Calls github /user with its own Capsa token."),
    ("Capsa checks", "Allowed client? Within the rules? Ask you first?"),
    ("Key added", "From the Keychain into the header the API expects."),
    ("Reply back", "Key wiped from the reply. The call is in the ledger."),
];

pub fn flow(p: &Palette) -> Div {
    let steps: Vec<_> = FLOW
        .iter()
        .enumerate()
        .map(|(ix, (heading, detail))| {
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(6.))
                .p(px(14.))
                .rounded(px(12.))
                .border_1()
                .border_color(p.line)
                .bg(p.list)
                .child(ui::caps(&format!("0{}", ix + 1), p))
                .child(div().font_weight(FontWeight::MEDIUM).child(*heading))
                .child(div().text_size(px(12.)).text_color(p.muted).child(*detail))
        })
        .collect();
    h_flex().gap(px(8.)).items_stretch().children(steps)
}

fn step(done: bool, text: &'static str, p: &Palette) -> Div {
    let dot = div().size(px(8.)).rounded_full().flex_shrink_0().when(done, |el| el.bg(ui::good())).when(!done, |el| el.border_1().border_color(p.faint));
    h_flex().gap(px(10.)).items_center().px_4().py(px(10.)).border_b_1().border_color(p.line).child(dot).child(div().flex_1().when(done, |el| el.text_color(p.muted)).child(text))
}

impl CapsaApp {
    pub(crate) fn first_steps(&self, p: &Palette, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let (has_key, granted) = {
            let vault = self.hub.vault();
            (!vault.keys.is_empty(), vault.clients.iter().any(|c| !c.keys.is_empty()))
        };
        let connected = !self.connected.is_empty() || !self.hub.vault().clients.is_empty();
        let called = self.hub.activity.recent().iter().any(|e| e.outcome == crate::core::activity::Outcome::Sent);
        if has_key && connected && granted && called {
            return None;
        }
        let next = if has_key {
            ui::button("steps-settings", "Open Settings", Tone::Plain, p, cx.listener(|app, _, _, cx| app.go(Section::Settings, cx)))
        } else {
            ui::button("steps-add", "Add your first key", Tone::Primary, p, cx.listener(|app, _, window, cx| app.start_new_key(window, cx)))
        };
        let list = ui::panel(p)
            .child(step(has_key, "Add a key. Pick the API, paste the key, press Test.", p))
            .child(step(connected, "Connect Claude Code under Settings, or make a client for a script.", p))
            .child(step(granted, "Allow the key for that client under Used by on the key.", p))
            .child(step(called, "Make a call: ask Claude Code to use Capsa, or run capsa call.", p).border_b_0());
        Some(section("Get started", v_flex().gap(px(10.)).child(list).child(h_flex().child(next)), p))
    }

    pub fn start_new_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.section = Section::Keys;
        self.selected = None;
        self.key_form.fill(None, None, window, cx);
        cx.notify();
    }

    pub(crate) fn key_usage(&self, key: &Key, p: &Palette) -> impl IntoElement + use<> {
        let path = example_path(key);
        let base = self.hub.base_url(&key.name);
        let rows = ui::panel(p)
            .child(ui::field("Agents", ui::mono(format!("call tool: key \"{}\", path \"{path}\"", key.name)), p))
            .child(ui::field("Terminal", ui::mono(format!("capsa call {} {path}", key.name)), p))
            .child(ui::field("Programs", ui::mono(format!("{base}{path}")), p))
            .child(ui::field("Token", "the client's CAPSA_TOKEN as API key or Capsa-Token header", p).border_b_0());
        section("How to use it", v_flex().gap(px(8.)).child(rows).child(note("Only clients you allow under Used by get through. Everything else is refused and shows up under Refused.", p)), p)
    }

    pub fn test_key(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(key) = self.hub.vault().key(name).cloned() else { return };
        self.testing = Some(Testing::Running(key.name.clone()));
        cx.notify();
        let task = cx.background_executor().spawn(async move { probe(&key) });
        let name = name.to_string();
        cx.spawn(async move |this, cx| {
            let probed = task.await;
            let _ = this.update(cx, |app, cx| {
                app.testing = Some(Testing::Done(name, Box::new(probed)));
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn test_result(&self, name: &str, p: &Palette) -> Option<Div> {
        match self.testing.as_ref()? {
            Testing::Running(n) if n == name => Some(ui::panel(p).px_4().py(px(14.)).child(ui::muted("Testing the key against the API...", p))),
            Testing::Done(n, probed) if n == name => Some(probed_panel(probed, p)),
            _ => None,
        }
    }
}

fn status_color(status: Option<u16>, p: &Palette) -> Hsla {
    match status {
        Some(200..=299) => ui::good(),
        Some(404) => p.ink,
        _ => ui::bad(),
    }
}

fn probed_panel(probed: &Probed, p: &Palette) -> Div {
    let status = probed.status.map_or_else(|| "No answer".to_string(), |s| s.to_string());
    let color = status_color(probed.status, p);
    ui::panel(p).child(
        v_flex()
            .px_4()
            .py(px(14.))
            .gap(px(8.))
            .child(
                h_flex()
                    .gap(px(10.))
                    .items_center()
                    .child(div().size(px(8.)).rounded_full().bg(color))
                    .child(div().font_weight(FontWeight::MEDIUM).child(probed.verdict()))
                    .child(div().flex_1())
                    .child(ui::caps(&format!("{} {} · {status} · {} ms", probed.method, probed.path, probed.ms), p)),
            )
            .when(!probed.body.is_empty(), |el| el.child(ui::mono(probed.body.clone()).text_size(px(11.)).text_color(p.muted).max_h(px(140.)).overflow_hidden())),
    )
}

pub fn preset_chips(selected: Option<&'static Preset>, p: &Palette, cx: &mut Context<CapsaApp>) -> Div {
    let mut chips: Vec<_> = PRESETS
        .iter()
        .map(|preset| {
            let on = selected.is_some_and(|s| s.name == preset.name);
            ui::button(
                SharedString::from(format!("preset-{}", preset.name)),
                preset.label,
                if on { Tone::Primary } else { Tone::Plain },
                p,
                cx.listener(move |app, _, window, cx| {
                    app.key_form.apply_preset(preset, window, cx);
                    cx.notify();
                }),
            )
            .h(px(28.))
            .px(px(12.))
            .text_size(px(12.))
            .font_weight(FontWeight::NORMAL)
        })
        .collect();
    let custom_on = selected.is_none();
    chips.push(
        ui::button(
            "preset-custom",
            "Other API",
            if custom_on { Tone::Primary } else { Tone::Plain },
            p,
            cx.listener(|app, _, window, cx| {
                app.key_form.clear_preset(window, cx);
                cx.notify();
            }),
        )
        .h(px(28.))
        .px(px(12.))
        .text_size(px(12.))
        .font_weight(FontWeight::NORMAL),
    );
    h_flex().flex_wrap().gap(px(6.)).children(chips)
}
