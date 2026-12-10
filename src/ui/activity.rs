use crate::app::CapsaApp;
use crate::core::activity::{Entry, Outcome};
use crate::ui;
use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Theme, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{Context, FontWeight, IntoElement, ParentElement, Styled, div, px};

const SHOWN: usize = 200;

impl CapsaApp {
    pub(crate) fn render_activity(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let entries = self.hub.activity.recent();
        let sent = entries.iter().filter(|e| e.outcome == Outcome::Sent).count();
        let denied = entries.iter().filter(|e| e.outcome == Outcome::Denied).count();
        let page = ui::page("Activity", "Every call through the gateway, newest first. Secrets never appear here.", &theme);
        if entries.is_empty() {
            return page.child(ui::empty(IconName::Activity, "No calls yet", "Calls through the gateway show up here as they happen.", &theme));
        }
        let rows: Vec<_> = entries.iter().take(SHOWN).map(|e| self.activity_row(e, &theme)).collect();
        page.child(
            h_flex()
                .gap_2()
                .child(ui::pill(format!("{sent} sent"), ui::good(), &theme))
                .child(ui::pill(format!("{denied} refused"), ui::bad(), &theme))
                .child(ui::muted(format!("of the last {}", entries.len()), &theme)),
        )
        .child(ui::card(&theme).overflow_hidden().child(v_flex().children(rows)))
    }

    fn activity_row(&self, entry: &Entry, theme: &Theme) -> impl IntoElement + use<> {
        let (color, status) = match (entry.outcome, entry.status) {
            (Outcome::Sent, Some(code)) if code < 400 => (ui::good(), code.to_string()),
            (Outcome::Sent, Some(code)) => (ui::warn(), code.to_string()),
            (Outcome::Sent, None) => (ui::good(), "sent".to_string()),
            (Outcome::Denied, _) => (ui::bad(), "refused".to_string()),
            (Outcome::Failed, _) => (ui::bad(), "failed".to_string()),
        };
        let who = if entry.client.is_empty() { "unknown client".to_string() } else { entry.client.clone() };
        v_flex()
            .px_4()
            .py_2()
            .gap_0p5()
            .border_b_1()
            .border_color(theme.border.opacity(0.4))
            .child(
                h_flex()
                    .gap_3()
                    .items_center()
                    .child(div().w(px(104.)).flex_shrink_0().text_xs().text_color(theme.muted_foreground).child(ui::clock(entry.at, self.offset)))
                    .child(ui::pill(entry.method.clone(), ui::method_color(&entry.method), theme))
                    .child(div().text_sm().font_weight(FontWeight::MEDIUM).flex_shrink_0().child(entry.key.clone()))
                    .child(ui::mono(entry.path.clone()).flex_1().min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap())
                    .child(div().text_xs().text_color(theme.muted_foreground).flex_shrink_0().child(who))
                    .child(div().text_xs().text_color(theme.muted_foreground).w(px(56.)).flex_shrink_0().child(format!("{} ms", entry.ms)))
                    .child(div().w(px(64.)).flex().justify_end().child(ui::pill(status, color, theme))),
            )
            .when(!entry.note.is_empty(), |el| el.child(div().pl(px(116.)).text_xs().text_color(ui::ink(color, theme)).child(entry.note.clone())))
    }
}
