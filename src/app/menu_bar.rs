use anyhow::Result;
use tray_icon::menu::accelerator::{Accelerator, Code, Modifiers};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

const CANVAS: u16 = 36;
const STROKE: f32 = 2.6;
const BOX_HALF_W: f32 = 12.0;
const BOX_TOP: f32 = 11.0;
const BOX_BOTTOM: f32 = 29.0;
const LID_TOP: f32 = 6.0;
const CORNER: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Open,
    Quit,
}

pub struct MenuBar {
    tray: TrayIcon,
    status: MenuItem,
    items: [(MenuItem, Click); 2],
    shown: Option<(usize, usize)>,
}

impl MenuBar {
    pub fn new() -> Result<Self> {
        let status = MenuItem::new("Gateway running", false, None);
        let open = MenuItem::new("Open Capsa", true, None);
        let quit = MenuItem::new("Quit Capsa", true, Some(Accelerator::new(Modifiers::META, Code::KeyQ)));
        let menu = Menu::new();
        menu.append_items(&[&status, &PredefinedMenuItem::separator(), &open, &quit])?;
        let tray = TrayIconBuilder::new().with_menu(Box::new(menu)).with_icon(bar_icon()?).with_icon_as_template(true).with_tooltip("Capsa").build()?;
        Ok(Self { tray, status, items: [(open, Click::Open), (quit, Click::Quit)], shown: None })
    }

    pub fn clicks(&self) -> Vec<Click> {
        let mut clicks = Vec::new();
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            clicks.extend(self.items.iter().find(|(item, _)| item.id() == event.id()).map(|(_, click)| *click));
        }
        clicks
    }

    pub fn show(&mut self, waiting: usize, requests: usize) {
        if self.shown == Some((waiting, requests)) {
            return;
        }
        self.shown = Some((waiting, requests));
        let title = (waiting > 0).then(|| format!(" {waiting}"));
        self.tray.set_title(title);
        self.status.set_text(status_line(waiting, requests));
    }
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
}
