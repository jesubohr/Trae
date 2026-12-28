//! System tray icon with a Show and Quit menu.

use rune::{TrayEvent, TrayIcon, TrayItem, TraySpec};

/// Actions that the tray sends to the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Show,
    Quit,
}

/// Keep this value alive. Dropping it removes the icon.
pub struct Tray(#[allow(dead_code)] rune::Tray);

/// Creates the tray icon. Rune runs the tray on its own thread. Actions arrive
/// on `actions`.
pub fn create(actions: async_channel::Sender<TrayAction>) -> Result<Tray, String> {
    let spec = TraySpec::new(
        "com.cadence.media-downloader",
        "Trae - Media Downloader",
        icon()?,
    )
    .tooltip("Trae - Media Downloader")
    .menu(vec![
        TrayItem::action("show", "Show Trae - Media Downloader"),
        TrayItem::action("quit", "Quit"),
    ])
    .menu_on_primary_click(false);

    let tray = rune::Tray::new(spec, move |event| match event {
        TrayEvent::Activate { .. } => {
            let _ = actions.try_send(TrayAction::Show);
        }
        TrayEvent::Menu(id) => {
            let action = match id.as_str() {
                "show" => TrayAction::Show,
                "quit" => TrayAction::Quit,
                _ => return,
            };
            let _ = actions.try_send(action);
        }
        _ => {}
    })
    .map_err(|error| error.to_string())?;
    Ok(Tray(tray))
}

fn icon() -> Result<TrayIcon, String> {
    TrayIcon::from_png(crate::logo::png(32)?).map_err(|error| error.to_string())
}
