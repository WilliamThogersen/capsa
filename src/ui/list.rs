use crate::app::{CapsaApp, Section, Selected};
use crate::core::activity::{Entry, Outcome};
use crate::core::now_ms;
use crate::ui::{self, Palette, Tone};
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{AnyElement, Context, Div, FontWeight, Hsla, InteractiveElement as _, IntoElement, ParentElement, SharedString, Stateful, StatefulInteractiveElement as _, Styled, div, px};

pub const LIST_W: f32 = 340.0;
const SHOWN: usize = 200;

pub fn row(id: impl Into<SharedString>, selected: bool, p: &Palette) -> Stateful<Div> {
    let (canvas, hover) = (p.canvas, p.canvas.opacity(0.6));
    h_flex().id(id.into()).px(px(12.)).py(px(10.)).gap(px(12.)).items_center().rounded(px(10.)).cursor_pointer().when(selected, |el| el.bg(canvas)).when(!selected, |el| el.hover(move |s| s.bg(hover)))
}

pub fn row_text(heading: impl Into<SharedString>, sub: impl Into<SharedString>, sub_color: Hsla) -> Div {
    v_flex()
        .flex_1()
        .min_w_0()
        .gap(px(2.))
        .child(div().font_weight(FontWeight::MEDIUM).overflow_hidden().text_ellipsis().whitespace_nowrap().child(heading.into()))
        .child(div().text_size(px(12.)).text_color(sub_color).overflow_hidden().text_ellipsis().whitespace_nowrap().child(sub.into()))
}

impl CapsaApp {
    pub(crate) fn render_list(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = Palette::of(cx.theme());
        let rows = match self.section {
            Section::Keys => self.key_rows(&p, cx),
            Section::Ledger | Section::Refused => self.call_rows(&p, cx),
            Section::Waiting => self.ask_rows(&p, cx),
            Section::Clients => self.client_rows(&p, cx),
            Section::Requests | Section::Settings => self.request_rows(&p, cx),
        };
        let calls = matches!(self.section, Section::Ledger | Section::Refused);
        let body = if rows.is_empty() {
            self.empty_list(calls && self.filtering(cx), &p).into_any_element()
        } else {
            div().id("list").flex_1().min_h_0().overflow_y_scroll().px(px(8.)).pb(px(8.)).children(rows).into_any_element()
        };
        let filters = calls.then(|| self.call_filters(&p, cx));
        v_flex()
            .w(px(LIST_W))
            .flex_shrink_0()
            .my(px(8.))
            .rounded_l(px(14.))
            .border_1()
            .border_r_0()
            .border_color(p.line)
            .bg(p.list)
            .overflow_hidden()
            .child(self.list_header(&p, cx))
            .children(filters)
            .child(body)
    }

    fn list_header(&self, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let section = self.section;
        let action = match section {
            Section::Keys => Some(ui::button(
                "add-key",
                "Add key",
                Tone::Primary,
                p,
                cx.listener(|app, _, window, cx| {
                    app.selected = None;
                    app.key_form.fill(None, None, window, cx);
                    cx.notify();
                }),
            )),
            Section::Clients => Some(ui::button("new-client", "New client", Tone::Primary, p, cx.listener(|app, _, _, cx| app.select(Selected::NewClient, cx)))),
            _ => None,
        };
        h_flex()
            .px(px(20.))
            .pt(px(22.))
            .pb(px(14.))
            .items_end()
            .gap_3()
            .child(ui::drag_region("drag-list").flex_1().child(ui::title(section.label(), 28.)).child(ui::caps(&self.list_caption(section), p).mt(px(4.))))
            .children(action)
    }

    fn list_caption(&self, section: Section) -> String {
        let n = self.count(section);
        match section {
            Section::Keys => format!("{n} keys · {} calls today", ui::today(&self.hub.activity.recent(), now_ms(), self.offset).count()),
            Section::Ledger => format!("last {n} calls"),
            Section::Refused => format!("{n} refused or failed"),
            Section::Waiting => format!("{n} waiting for you"),
            Section::Clients => format!("{n} clients"),
            Section::Requests | Section::Settings => format!("{n} asked for by agents"),
        }
    }

    fn empty_list(&self, filtered: bool, p: &Palette) -> Div {
        if filtered {
            return ui::empty("No matching calls", "Try another search or key.", p);
        }
        let (heading, detail) = match self.section {
            Section::Keys => ("No keys yet", "Add one, or let an agent ask for one."),
            Section::Ledger => ("No calls yet", "Calls show up here as they happen."),
            Section::Refused => ("Nothing refused", "Calls Capsa stopped show up here."),
            Section::Waiting => ("Nothing waiting", "Calls that need your answer show up here."),
            Section::Clients => ("No clients yet", "Connect an app, or make a client for a script."),
            Section::Requests | Section::Settings => ("No requests", "Keys agents ask for show up here."),
        };
        ui::empty(heading, detail, p)
    }

    fn key_rows(&self, p: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let entries: Vec<Entry> = self.hub.activity.recent();
        let waiting = self.hub.approvals.waiting();
        let now = now_ms();
        let keys = self.hub.vault().keys.clone();
        keys.iter()
            .map(|key| {
                let name = key.name.clone();
                let asks = waiting.iter().filter(|a| a.key == key.name).count();
                let refused = ui::today(&entries, now, self.offset).filter(|e| e.key == key.name && e.outcome != Outcome::Sent).count();
                let (sub, color) = match (asks, refused) {
                    (1.., _) => (format!("{asks} waiting for you"), ui::accent()),
                    (0, 1..) => (format!("{refused} refused today"), ui::bad()),
                    _ => (ui::host(&key.upstream).to_string(), p.muted),
                };
                let selected = self.selected == Some(Selected::Key(name.clone())) && !self.key_form.open;
                row(format!("key-{name}"), selected, p)
                    .on_click(cx.listener(move |app, _, _, cx| app.select(Selected::Key(name.clone()), cx)))
                    .child(ui::avatar(&key.name, 32., p))
                    .child(row_text(key.name.clone(), sub, color))
                    .child(ui::bars(&ui::hour_in_twelfths(&entries, Some(&key.name), now), 18., Some(2.), p))
                    .into_any_element()
            })
            .collect()
    }

    fn section_calls(&self) -> Vec<Entry> {
        let refused_only = self.section == Section::Refused;
        self.hub.activity.recent().into_iter().filter(|e| !refused_only || e.outcome != Outcome::Sent).collect()
    }

    fn search_text(&self, cx: &Context<Self>) -> String {
        self.call_search.read(cx).value().trim().to_lowercase()
    }

    fn filtering(&self, cx: &Context<Self>) -> bool {
        self.call_key.is_some() || !self.search_text(cx).is_empty()
    }

    fn call_filters(&self, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let keys = keys_in(&self.section_calls());
        let pick = |key: Option<String>| {
            cx.listener(move |app: &mut Self, _, _, cx| {
                app.call_key.clone_from(&key);
                cx.notify();
            })
        };
        let mut chips = ui::segments(p).child(ui::segment("chip-all", "All", self.call_key.is_none(), p, pick(None)));
        for key in keys {
            let selected = self.call_key.as_deref() == Some(key.as_str());
            chips = chips.child(ui::segment(SharedString::from(format!("chip-{key}")), key.clone(), selected, p, pick(Some(key))));
        }
        v_flex().px(px(16.)).pb(px(10.)).gap(px(8.)).child(Input::new(&self.call_search).small()).child(div().id("chips").overflow_x_scroll().child(chips))
    }

    fn call_rows(&self, p: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let now = now_ms();
        let needle = self.search_text(cx);
        let key = self.call_key.clone();
        self.section_calls()
            .into_iter()
            .filter(|e| key.as_ref().is_none_or(|k| &e.key == k) && call_matches(e, &needle))
            .take(SHOWN)
            .enumerate()
            .map(|(ix, entry)| {
                let (status, color) = status_of(&entry, p);
                let selected = matches!(&self.selected, Some(Selected::Call(e)) if **e == entry);
                let who = if entry.client.is_empty() { "unknown client" } else { entry.client.as_str() };
                let sub = format!("{who} · {} {}", entry.method, entry.path);
                let at = ui::when(entry.at, now, self.offset);
                let trailing = v_flex().items_end().gap(px(2.)).flex_shrink_0().child(div().text_color(color).child(status)).child(div().text_size(px(12.)).text_color(p.muted).child(at));
                let picked = Box::new(entry.clone());
                row(format!("call-{ix}"), selected, p)
                    .on_click(cx.listener(move |app, _, _, cx| app.select(Selected::Call(picked.clone()), cx)))
                    .child(ui::avatar(&entry.key, 32., p))
                    .child(row_text(entry.key.clone(), sub, p.muted))
                    .child(trailing)
                    .into_any_element()
            })
            .collect()
    }

    fn client_rows(&self, p: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let clients = self.hub.vault().clients.clone();
        clients
            .iter()
            .map(|client| {
                let name = client.name.clone();
                let sub = match client.keys.len() {
                    0 => "no keys yet".to_string(),
                    1 => "1 key".to_string(),
                    n => format!("{n} keys"),
                };
                let selected = self.selected == Some(Selected::Client(name.clone()));
                row(format!("client-{name}"), selected, p)
                    .on_click(cx.listener(move |app, _, _, cx| app.select(Selected::Client(name.clone()), cx)))
                    .child(ui::avatar(&client.name, 32., p))
                    .child(row_text(client.name.clone(), sub, p.muted))
                    .into_any_element()
            })
            .collect()
    }

    fn request_rows(&self, p: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let now = now_ms();
        self.hub
            .requests
            .list()
            .into_iter()
            .map(|request| {
                let name = request.name.clone();
                let selected = self.selected == Some(Selected::Request(name.clone()));
                row(format!("request-{name}"), selected, p)
                    .on_click(cx.listener(move |app, _, _, cx| app.select(Selected::Request(name.clone()), cx)))
                    .child(ui::avatar(&request.name, 32., p))
                    .child(row_text(request.name.clone(), ui::host(&request.upstream).to_string(), ui::info()))
                    .child(div().text_size(px(12.)).text_color(p.muted).child(ui::when(request.at, now, self.offset)))
                    .into_any_element()
            })
            .collect()
    }

    fn ask_rows(&self, p: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.hub
            .approvals
            .waiting()
            .into_iter()
            .map(|ask| {
                let id = ask.id;
                let answer = |allow: bool| cx.listener(move |app: &mut Self, _, _, cx| app.answer(id, allow, cx));
                let deny = ui::button(SharedString::from(format!("deny-row-{id}")), "Deny", Tone::Plain, p, answer(false)).h(px(26.)).px(px(10.)).text_size(px(12.));
                let allow = ui::button(SharedString::from(format!("allow-row-{id}")), "Allow", Tone::Primary, p, answer(true)).h(px(26.)).px(px(10.)).text_size(px(12.));
                row(format!("ask-{id}"), false, p)
                    .child(ui::orb(28.))
                    .child(row_text(format!("{} · {}", ask.client, ask.key), format!("{} {}", ask.method, ask.url), p.muted))
                    .child(deny)
                    .child(allow)
                    .into_any_element()
            })
            .collect()
    }
}

const MAX_KEY_CHIPS: usize = 6;

fn keys_in(entries: &[Entry]) -> Vec<String> {
    let mut keys: Vec<String> = Vec::new();
    for entry in entries {
        if keys.len() >= MAX_KEY_CHIPS {
            break;
        }
        if !entry.key.is_empty() && !keys.contains(&entry.key) {
            keys.push(entry.key.clone());
        }
    }
    keys
}

fn call_matches(entry: &Entry, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let status = match (entry.outcome, entry.status) {
        (Outcome::Sent, Some(code)) => code.to_string(),
        (Outcome::Sent, None) => "sent".to_string(),
        (Outcome::Denied, _) => "refused".to_string(),
        (Outcome::Failed, code) => format!("failed {}", code.map_or_default(|c| c.to_string())),
    };
    [entry.key.as_str(), entry.client.as_str(), entry.method.as_str(), entry.path.as_str(), status.as_str()].iter().any(|field| field.to_lowercase().contains(needle))
}

pub fn status_of(entry: &Entry, p: &Palette) -> (String, Hsla) {
    match (entry.outcome, entry.status) {
        (Outcome::Sent, Some(code)) if code < 400 => (code.to_string(), p.ink),
        (Outcome::Sent, Some(code)) => (code.to_string(), ui::bad()),
        (Outcome::Sent, None) => ("sent".to_string(), p.ink),
        (Outcome::Denied, _) => ("Refused".to_string(), ui::bad()),
        (Outcome::Failed, _) => ("Failed".to_string(), ui::bad()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(key: &str, client: &str, outcome: Outcome, status: Option<u16>) -> Entry {
        Entry {
            at: 0,
            client: client.into(),
            key: key.into(),
            method: "POST".into(),
            path: "/v1/Chat".into(),
            status,
            outcome,
            ms: 1,
            note: String::new(),
            query: String::new(),
            request: String::new(),
            response: String::new(),
        }
    }

    #[test]
    fn search_matches_key_client_method_path_and_status() {
        let sent = entry("openai", "Claude Code", Outcome::Sent, Some(429));
        assert!(call_matches(&sent, ""));
        assert!(call_matches(&sent, "open"));
        assert!(call_matches(&sent, "claude"));
        assert!(call_matches(&sent, "post"));
        assert!(call_matches(&sent, "v1/chat"));
        assert!(call_matches(&sent, "429"));
        assert!(!call_matches(&sent, "github"));
        assert!(call_matches(&entry("a", "b", Outcome::Denied, None), "refused"));
    }

    #[test]
    fn key_chips_are_distinct_and_capped() {
        let entries: Vec<Entry> = ["a", "b", "a", "c", "d", "e", "f", "g", "h"].iter().map(|k| entry(k, "x", Outcome::Sent, Some(200))).collect();
        assert_eq!(keys_in(&entries), vec!["a", "b", "c", "d", "e", "f"]);
    }
}
