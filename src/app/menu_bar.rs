use crate::core::Hub;
use crate::core::activity::{Entry, Outcome};
use crate::core::approvals::Ask;
use anyhow::Result;
use tray_icon::menu::accelerator::{Accelerator, Code, Modifiers};
use tray_icon::menu::{IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

const CANVAS: u16 = 36;
const STROKE: f32 = 2.6;
const BOX_HALF_W: f32 = 12.0;
const BOX_TOP: f32 = 11.0;
const BOX_BOTTOM: f32 = 29.0;
const LID_TOP: f32 = 6.0;
const CORNER: f32 = 3.0;
const SHOWN: usize = 5;
const LONGEST: usize = 64;
const OPEN: &str = "capsa.open";
const QUIT: &str = "capsa.quit";
const ALLOW: &str = "capsa.allow.";
const DENY: &str = "capsa.deny.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Open,
    Quit,
    Answer(u64, bool),
}

#[derive(Debug, PartialEq, Eq)]
struct Layout {
    waiting: usize,
    status: String,
    asks: Vec<(u64, String, String)>,
    calls: Vec<String>,
}

pub struct MenuBar {
    tray: TrayIcon,
    seen: Option<(u64, u64, u64)>,
    shown: Option<Layout>,
}

impl MenuBar {
    pub fn new() -> Result<Self> {
        let tray = TrayIconBuilder::new().with_icon(bar_icon()?).with_icon_as_template(true).with_tooltip("Capsa").build()?;
        Ok(Self { tray, seen: None, shown: None })
    }

    pub fn show(&mut self, hub: &Hub) {
        let revisions = (hub.approvals.revision(), hub.activity.revision(), hub.requests.revision());
        if self.seen == Some(revisions) {
            return;
        }
        self.seen = Some(revisions);
        let layout = Layout::of(&hub.approvals.waiting(), hub.requests.list().len(), &hub.activity.recent());
        if self.shown.as_ref() == Some(&layout) {
            return;
        }
        let Ok(menu) = build(&layout) else { return };
        self.tray.set_menu(Some(Box::new(menu)));
        self.tray.set_title((layout.waiting > 0).then(|| format!(" {}", layout.waiting)));
        self.shown = Some(layout);
    }
}

pub fn clicks() -> Vec<Click> {
    let mut clicks = Vec::new();
    while let Ok(event) = MenuEvent::receiver().try_recv() {
        clicks.extend(click_for(event.id().as_ref()));
    }
    clicks
}

impl Layout {
    fn of(waiting: &[Ask], requests: usize, recent: &[Entry]) -> Self {
        Self {
            waiting: waiting.len(),
            status: status_line(waiting.len(), requests),
            asks: waiting.iter().take(SHOWN).map(|a| (a.id, ask_line(a), format!("Key: {}", a.key))).collect(),
            calls: recent.iter().take(SHOWN).map(call_line).collect(),
        }
    }
}

fn build(layout: &Layout) -> Result<Menu> {
    let menu = Menu::new();
    menu.append(&MenuItem::new(&layout.status, false, None))?;
    menu.append(&PredefinedMenuItem::separator())?;
    for (id, label, key) in &layout.asks {
        let allow = MenuItem::with_id(format!("{ALLOW}{id}"), "Allow", true, None);
        let deny = MenuItem::with_id(format!("{DENY}{id}"), "Deny", true, None);
        let items: [&dyn IsMenuItem; 4] = [&MenuItem::new(key, false, None), &PredefinedMenuItem::separator(), &allow, &deny];
        menu.append(&Submenu::with_items(label, true, &items)?)?;
    }
    if !layout.asks.is_empty() {
        menu.append(&PredefinedMenuItem::separator())?;
    }
    if !layout.calls.is_empty() {
        menu.append(&MenuItem::new("Recent calls", false, None))?;
        for call in &layout.calls {
            menu.append(&MenuItem::new(call, false, None))?;
        }
        menu.append(&PredefinedMenuItem::separator())?;
    }
    menu.append(&MenuItem::with_id(OPEN, "Open Capsa", true, None))?;
    menu.append(&MenuItem::with_id(QUIT, "Quit Capsa", true, Some(Accelerator::new(Modifiers::META, Code::KeyQ))))?;
    Ok(menu)
}

fn click_for(id: &str) -> Option<Click> {
    match id {
        OPEN => Some(Click::Open),
        QUIT => Some(Click::Quit),
        _ => {
            let allow = id.strip_prefix(ALLOW).map(|n| (n, true));
            let (number, yes) = allow.or_else(|| id.strip_prefix(DENY).map(|n| (n, false)))?;
            number.parse().ok().map(|n| Click::Answer(n, yes))
        }
    }
}

fn clip(text: &str) -> String {
    if text.chars().count() <= LONGEST {
        return text.to_string();
    }
    let kept: String = text.chars().take(LONGEST - 1).collect();
    format!("{kept}\u{2026}")
}

fn ask_line(ask: &Ask) -> String {
    clip(&format!("{}: {} {}", ask.client, ask.method, ask.url))
}

fn call_line(entry: &Entry) -> String {
    let status = match (entry.status, entry.outcome) {
        (Some(code), _) => code.to_string(),
        (None, Outcome::Denied) => "denied".to_string(),
        (None, Outcome::Failed) => "failed".to_string(),
        (None, Outcome::Sent) => "-".to_string(),
    };
    clip(&format!("{status}  {}  {} {}", entry.key, entry.method, entry.path))
}

fn status_line(waiting: usize, requests: usize) -> String {
    match (waiting, requests) {
        (0, 0) => "Gateway running".to_string(),
        (0, r) => format!("{r} key request{} waiting", if r == 1 { "" } else { "s" }),
        (w, _) => format!("{w} request{} waiting for your answer", if w == 1 { "" } else { "s" }),
    }
}

fn bar_icon() -> Result<Icon> {
    Ok(Icon::from_rgba(raster(), u32::from(CANVAS), u32::from(CANVAS))?)
}

fn raster() -> Vec<u8> {
    (0..CANVAS)
        .flat_map(|y| (0..CANVAS).map(move |x| (x, y)))
        .flat_map(|(x, y)| {
            let alpha = box_outline(f32::from(x) + 0.5, f32::from(y) + 0.5);
            [0, 0, 0, channel(alpha)]
        })
        .collect()
}

#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "the value is clamped to 0..=1 first, so it fits 0..=255")]
fn channel(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn edge(distance: f32) -> f32 {
    (0.5 - distance).clamp(0.0, 1.0)
}

fn rounded_rect(x: f32, y: f32, top: f32, bottom: f32, half_w: f32) -> f32 {
    let centre_x = f32::from(CANVAS) / 2.0;
    let centre_y = f32::midpoint(top, bottom);
    let half_h = (bottom - top) / 2.0;
    let (qx, qy) = ((x - centre_x).abs() - (half_w - CORNER), (y - centre_y).abs() - (half_h - CORNER));
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - CORNER
}

fn box_outline(x: f32, y: f32) -> f32 {
    let body = rounded_rect(x, y, BOX_TOP, BOX_BOTTOM, BOX_HALF_W).abs() - STROKE / 2.0;
    let lid = rounded_rect(x, y, LID_TOP, BOX_TOP - 1.0, BOX_HALF_W + 2.0).abs() - STROKE / 2.0;
    let latch = ((x - f32::from(CANVAS) / 2.0).abs() - 3.0).max((y - 16.0).abs() - 1.3);
    edge(body.min(lid).min(latch))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_is_an_outline_with_a_clear_inside_and_corners() {
        let pixels = raster();
        assert_eq!(pixels.len(), usize::from(CANVAS) * usize::from(CANVAS) * 4);
        let alpha = |x: u16, y: u16| pixels[(usize::from(y) * usize::from(CANVAS) + usize::from(x)) * 4 + 3];
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(18, 24), 0);
        assert!(alpha(18, 16) > 200);
        assert!(alpha(6, 20) > 200);
    }

    #[test]
    fn the_status_line_puts_waiting_answers_first() {
        assert_eq!(status_line(0, 0), "Gateway running");
        assert_eq!(status_line(0, 2), "2 key requests waiting");
        assert_eq!(status_line(1, 2), "1 request waiting for your answer");
    }

    fn ask(id: u64, url: &str) -> Ask {
        Ask { id, client: "Claude Code".into(), key: "github".into(), method: "POST".into(), url: url.into(), at: 0 }
    }

    fn call(status: Option<u16>, outcome: Outcome) -> Entry {
        Entry {
            at: 0,
            client: "c".into(),
            key: "github".into(),
            method: "GET".into(),
            path: "/user".into(),
            status,
            outcome,
            ms: 1,
            query: String::new(),
            request: String::new(),
            response: String::new(),
            note: String::new(),
        }
    }

    #[test]
    fn menu_lines_read_like_the_ledger() {
        assert_eq!(ask_line(&ask(1, "/repos/x/issues")), "Claude Code: POST /repos/x/issues");
        assert_eq!(call_line(&call(Some(200), Outcome::Sent)), "200  github  GET /user");
        assert_eq!(call_line(&call(None, Outcome::Denied)), "denied  github  GET /user");
        let long = ask_line(&ask(1, &"/a".repeat(80)));
        assert_eq!(long.chars().count(), LONGEST);
        assert!(long.ends_with('\u{2026}'));
    }

    #[test]
    fn the_menu_shows_at_most_five_of_each() {
        let asks: Vec<Ask> = (0..8).map(|id| ask(id, "/x")).collect();
        let calls: Vec<Entry> = (0..8).map(|_| call(Some(200), Outcome::Sent)).collect();
        let layout = Layout::of(&asks, 0, &calls);
        assert_eq!(layout.waiting, 8);
        assert_eq!(layout.asks.len(), SHOWN);
        assert_eq!(layout.calls.len(), SHOWN);
        assert_eq!(layout, Layout::of(&asks, 0, &calls));
    }

    #[test]
    fn menu_ids_become_clicks() {
        assert_eq!(click_for(OPEN), Some(Click::Open));
        assert_eq!(click_for(QUIT), Some(Click::Quit));
        assert_eq!(click_for("capsa.allow.7"), Some(Click::Answer(7, true)));
        assert_eq!(click_for("capsa.deny.12"), Some(Click::Answer(12, false)));
        assert_eq!(click_for("capsa.deny.x"), None);
        assert_eq!(click_for("4"), None);
    }
}
