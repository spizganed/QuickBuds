//! The Linux tray icon (StatusNotifierItem). The Tauri tray reports no clicks on Linux, so this one does.
//! A left click opens the quick panel; a right click shows the menu (Quick access, Open QuickBuds, Quit). StatusNotifierItem has no double click.
//! The panel opens in the screen corner nearest to the click point, or at the top right with no point (`main.rs` `corner`).

use std::time::{Duration, Instant};
use tauri::AppHandle;

struct Tray {
    app: AppHandle,
    /// ARGB32, the byte order the StatusNotifierItem spec asks for.
    icon: ksni::Icon,
    last_activate: Option<Instant>,
}

impl Tray {
    fn open_panel(&self) {
        let app = self.app.clone();
        let _ = self.app.run_on_main_thread(move || crate::show_panel(&app));
    }

    fn open_main(&self) {
        let app = self.app.clone();
        let _ = self.app.run_on_main_thread(move || crate::open_main(app));
    }
}

impl ksni::Tray for Tray {
    fn id(&self) -> String { "quickbuds".into() }
    fn title(&self) -> String { "QuickBuds".into() }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> { vec![ksni::Icon { width: self.icon.width, height: self.icon.height, data: self.icon.data.clone() }] }
    fn activate(&mut self, x: i32, y: i32) {
        if self.last_activate.is_some_and(|t| t.elapsed() < Duration::from_millis(250)) { return; }
        self.last_activate = Some(Instant::now());
        crate::tray_click(x as f64, y as f64);
        self.open_panel();
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::StandardItem;
        vec![
            StandardItem { label: crate::tr("tray_quick"), activate: Box::new(|t: &mut Self| t.open_panel()), ..Default::default() }.into(),
            StandardItem { label: crate::tr("tray_open"), activate: Box::new(|t: &mut Self| t.open_main()), ..Default::default() }.into(),
            StandardItem { label: crate::tr("tray_quit"), activate: Box::new(|t: &mut Self| t.app.exit(0)), ..Default::default() }.into(),
        ]
    }
}

pub fn start(app: &AppHandle) {
    use ksni::blocking::TrayMethods;
    // The tray icon is the logo cropped to its edges: the window icon has wide margins and looks small in a tray.
    let Ok(img) = tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png")) else { return };
    let (data, side) = outlined(img.rgba(), img.width() as usize);
    let tray = Tray { app: app.clone(), icon: ksni::Icon { width: side as i32, height: side as i32, data }, last_activate: None };
    match tray.spawn() {
        // The handle keeps the icon alive for as long as the app runs.
        Ok(handle) => std::mem::forget(handle),
        Err(e) => eprintln!("tray: {e}"),
    }
}

/// The white icon (RGBA, `n` x `n`) with a dark outline, as ARGB, and its new side. A Linux app cannot ask for the panel's
/// colour: the white shows on a dark panel, the outline on a light one.
fn outlined(rgba: &[u8], n: usize) -> (Vec<u8>, usize) {
    // About 1 px in a 24 px tray.
    let r = (n / 24).max(1);
    let side = n + 2 * r;
    let alpha = |x: usize, y: usize| if x >= r && y >= r && x < n + r && y < n + r { rgba[((y - r) * n + x - r) * 4 + 3] } else { 0 };
    let round: Vec<(usize, usize)> = (0..=2 * r).flat_map(|y| (0..=2 * r).map(move |x| (x, y)))
        .filter(|&(x, y)| x.abs_diff(r).pow(2) + y.abs_diff(r).pow(2) <= r * r).collect();
    let mut out = Vec::with_capacity(side * side * 4);
    for y in 0..side {
        for x in 0..side {
            let top = alpha(x, y) as u32;
            let edge = round.iter().filter(|&&(dx, dy)| x + dx >= r && y + dy >= r).map(|&(dx, dy)| alpha(x + dx - r, y + dy - r)).max().unwrap_or(0) as u32;
            let a = top + edge * (255 - top) / 255;
            let white = if a == 0 { 0 } else { (top * 255 / a) as u8 };
            out.extend_from_slice(&[a as u8, white, white, white]);
        }
    }
    (out, side)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_icon_gets_a_dark_edge() {
        // One white dot in the middle of 3 x 3.
        let mut dot = vec![0u8; 36];
        dot[16..20].copy_from_slice(&[255; 4]);
        let (px, side) = super::outlined(&dot, 3);
        let at = |x: usize, y: usize| &px[(y * side + x) * 4..][..4];
        assert_eq!((side, at(2, 2), at(1, 2), at(1, 1)), (5, &[255; 4][..], &[255, 0, 0, 0][..], &[0; 4][..]));
    }
}
