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
    let mut data = Vec::with_capacity(img.rgba().len());
    for px in img.rgba().chunks_exact(4) { data.extend_from_slice(&[px[3], px[0], px[1], px[2]]); }
    let tray = Tray { app: app.clone(), icon: ksni::Icon { width: img.width() as i32, height: img.height() as i32, data }, last_activate: None };
    match tray.spawn() {
        // The handle keeps the icon alive for as long as the app runs.
        Ok(handle) => std::mem::forget(handle),
        Err(e) => eprintln!("tray: {e}"),
    }
}
