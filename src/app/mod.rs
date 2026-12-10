mod assets;
pub mod login;
mod menu_bar;
mod notify;

use crate::connect::{self, Target};
use crate::core::activity::Entry;
use crate::core::{Appearance, Hub, Settings};
use crate::ui;
use crate::ui::keys::KeyForm;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AppContext as _, Bounds, Context, Entity, InteractiveElement as _, IntoElement, KeyBinding, ParentElement, Render, StatefulInteractiveElement as _, Styled, Subscription, TitlebarOptions, Window,
    WindowBounds, WindowOptions, actions, div, point, px, size,
};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

actions!(capsa, [Quit]);

const POLL: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Keys,
    Ledger,
    Waiting,
    Refused,
    Clients,
    Requests,
    Settings,
}

#[derive(Clone, PartialEq, Eq)]
pub enum Selected {
    Key(String),
    Call(Box<Entry>),
    Client(String),
    Request(String),
    NewClient,
}

pub struct CapsaApp {
    pub hub: Arc<Hub>,
    pub section: Section,
    pub selected: Option<Selected>,
    pub connected: Vec<Target>,
    pub dir: PathBuf,
    pub settings: Settings,
    pub port_input: Entity<InputState>,
    pub login: bool,
    pub testing: Option<ui::guide::Testing>,
    pub request_secret: Entity<InputState>,
    pub request_id: Entity<InputState>,
    seen_requests: usize,
    pub offset: time::UtcOffset,
    pub gateway_error: Option<String>,
    pub notice: Option<String>,
    pub key_form: KeyForm,
    pub client_name: Entity<InputState>,
    pub call_search: Entity<InputState>,
    pub call_key: Option<String>,
    pub new_token: Option<(String, String)>,
    pub armed: Option<String>,
    seen: u64,
    seen_waiting: usize,
    menu_bar: Option<menu_bar::MenuBar>,
    notifier: notify::Notifier,
    appearance: Option<Subscription>,
}

pub struct Start {
    pub hub: Arc<Hub>,
    pub gateway_error: Option<String>,
    pub offset: time::UtcOffset,
    pub dir: PathBuf,
    pub settings: Settings,
}

pub fn run(start: Start) {
    gpui_kit::application().with_assets(assets::CapsaAssets).run(move |cx| {
        gpui_kit::init(cx);
        Theme::sync_system_appearance(None, cx);
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
        let bounds = Bounds::centered(None, size(px(1120.), px(760.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions { title: Some("Capsa".into()), appears_transparent: true, traffic_light_position: Some(point(px(18.), px(19.))) }),
            window_min_size: Some(size(px(860.), px(560.))),
            ..Default::default()
        };
        let opened = gpui_kit::open_window(options, cx, |window, cx| {
            let view = cx.new(|cx| CapsaApp::new(start, window, cx));
            view.update(cx, |app, cx| app.attach(window, cx));
            view
        });
        if opened.is_err() {
            cx.quit();
            return;
        }
        cx.activate(true);
    });
}

impl CapsaApp {
    fn new(start: Start, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let port = start.settings.port.to_string();
        let start_requests = start.hub.requests.list().len();
        let call_search = cx.new(|cx| InputState::new(window, cx).placeholder("Search calls"));
        cx.subscribe_in(&call_search, window, |_, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        Self {
            notifier: notify::Notifier::new(Arc::clone(&start.hub)),
            hub: start.hub,
            section: Section::Keys,
            selected: None,
            connected: Vec::new(),
            dir: start.dir,
            settings: start.settings,
            port_input: cx.new(|cx| InputState::new(window, cx).default_value(port)),
            login: login::enabled(),
            testing: None,
            request_secret: cx.new(|cx| InputState::new(window, cx).placeholder("Paste the key").masked(true)),
            request_id: cx.new(|cx| InputState::new(window, cx).placeholder("Paste the client or access key ID")),
            seen_requests: start_requests,
            offset: start.offset,
            gateway_error: start.gateway_error,
            notice: None,
            key_form: KeyForm::new(window, cx),
            client_name: cx.new(|cx| InputState::new(window, cx).placeholder("Claude Code")),
            call_search,
            call_key: None,
            new_token: None,
            armed: None,
            seen: u64::MAX,
            seen_waiting: 0,
            menu_bar: None,
            appearance: None,
        }
    }

    fn attach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refresh_connected();
        self.apply_appearance(window, cx);
        self.appearance = Some(cx.observe_window_appearance(window, |app, window, cx| app.apply_appearance(window, cx)));
        match menu_bar::MenuBar::new() {
            Ok(bar) => self.menu_bar = Some(bar),
            Err(e) => self.notice = Some(format!("The menu bar item could not be added: {e:#}")),
        }
        window.on_window_should_close(cx, |_, cx| {
            cx.hide();
            false
        });
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                if this.update_in(cx, Self::tick).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for click in menu_bar::clicks() {
            match click {
                menu_bar::Click::Open => Self::bring_forward(window, cx),
                menu_bar::Click::Quit => cx.quit(),
                menu_bar::Click::Answer(id, allow) => self.hub.approvals.answer(id, allow),
            }
        }
        let asks = self.hub.approvals.waiting();
        self.notifier.update(&asks, self.settings.notifications);
        let waiting = asks.len();
        if waiting > self.seen_waiting && !self.notifier.reaches_user(self.settings.notifications) {
            Self::bring_forward(window, cx);
        }
        self.seen_waiting = waiting;
        self.show_new_request(window, cx);
        if waiting > 0 {
            cx.notify();
        }
        if let Some(bar) = self.menu_bar.as_mut() {
            bar.show(&self.hub);
        }
        let revision = self.hub.revision();
        if revision != self.seen {
            self.seen = revision;
            cx.notify();
        }
    }

    fn show_new_request(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let requests = self.hub.requests.list();
        if requests.len() > self.seen_requests
            && let Some(newest) = requests.first()
        {
            self.section = Section::Requests;
            self.select(Selected::Request(newest.name.clone()), cx);
            Self::bring_forward(window, cx);
        }
        self.seen_requests = requests.len();
    }

    fn bring_forward(window: &mut Window, cx: &mut Context<Self>) {
        cx.activate(true);
        window.activate_window();
        cx.notify();
    }

    pub fn go(&mut self, section: Section, cx: &mut Context<Self>) {
        self.section = section;
        self.selected = None;
        self.key_form.open = false;
        self.armed = None;
        cx.notify();
    }

    pub fn select(&mut self, selected: Selected, cx: &mut Context<Self>) {
        self.selected = Some(selected);
        self.key_form.open = false;
        self.armed = None;
        cx.notify();
    }

    pub fn apply_appearance(&self, window: &mut Window, cx: &mut Context<Self>) {
        match self.settings.appearance {
            Appearance::System => Theme::sync_system_appearance(Some(window), cx),
            Appearance::Light => Theme::change(ThemeMode::Light, Some(window), cx),
            Appearance::Dark => Theme::change(ThemeMode::Dark, Some(window), cx),
        }
    }

    pub fn refresh_connected(&mut self) {
        self.connected = Target::ALL.into_iter().filter(|&t| connect::is_connected(t)).collect();
    }

    pub fn flash(&mut self, result: anyhow::Result<()>, cx: &mut Context<Self>) {
        self.notice = result.err().map(|e| format!("{e:#}"));
        cx.notify();
    }
}

impl Render for CapsaApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let p = ui::Palette::of(&theme);
        let notice = self.notice.clone();
        let main = if self.section == Section::Settings {
            self.render_settings(cx).into_any_element()
        } else {
            h_flex().flex_1().min_w_0().items_stretch().child(self.render_list(cx)).child(self.render_detail_column(&p, cx)).into_any_element()
        };
        div()
            .size_full()
            .relative()
            .bg(p.canvas)
            .text_color(p.ink)
            .text_size(px(13.))
            .child(h_flex().size_full().items_stretch().child(self.render_sidebar(cx)).child(main))
            .when_some(notice, |el, text| el.child(ui::approvals::notice(text, &p, cx)))
    }
}

impl CapsaApp {
    fn render_detail_column(&mut self, p: &ui::Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        v_flex()
            .flex_1()
            .min_w_0()
            .my(px(8.))
            .mr(px(8.))
            .rounded_r(px(14.))
            .border_1()
            .border_color(p.line)
            .bg(p.detail)
            .overflow_hidden()
            .child(ui::drag_region("drag-detail").h(px(14.)).w_full().flex_shrink_0())
            .child(self.render_approvals(cx))
            .child(div().id("detail").flex_1().min_h_0().overflow_y_scroll().child(self.render_detail(cx)))
    }
}
