use eframe::egui::{Context, ViewportCommand};
use std::sync::mpsc::{self, Receiver};
use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem},
    Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent,
};

pub struct Tray {
    _icon: TrayIcon,
    open: MenuItem,
    exit: MenuItem,
    menu_events: Receiver<MenuEvent>,
    tray_events: Receiver<TrayIconEvent>,
}

impl Tray {
    pub fn new(ctx: &Context) -> Result<Self, Box<dyn std::error::Error>> {
        let data = super::app_icon().ok_or("missing icon")?;
        let icon = Icon::from_rgba(data.rgba, data.width, data.height)?;
        let menu = Menu::new();
        let open = MenuItem::new("開く", true, None);
        let exit = MenuItem::new("終了", true, None);
        menu.append_items(&[&open, &exit])?;
        let icon = TrayIconBuilder::new()
            .with_icon(icon)
            .with_tooltip("Simple PSD Mascot")
            .with_menu(Box::new(menu))
            .build()?;
        let repaint = ctx.clone();
        let (send, menu_events) = mpsc::channel();
        MenuEvent::set_event_handler(Some(move |event| {
            let _ = send.send(event);
            repaint.request_repaint();
        }));
        let repaint = ctx.clone();
        let (send, tray_events) = mpsc::channel();
        TrayIconEvent::set_event_handler(Some(move |event| {
            let _ = send.send(event);
            repaint.request_repaint();
        }));
        Ok(Self {
            _icon: icon,
            open,
            exit,
            menu_events,
            tray_events,
        })
    }

    pub fn poll(&self, ctx: &Context) {
        let mut show = false;
        while let Ok(event) = self.menu_events.try_recv() {
            if event.id == *self.exit.id() {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            if event.id == *self.open.id() {
                show = true;
            }
        }
        while let Ok(event) = self.tray_events.try_recv() {
            if matches!(
                event,
                TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                }
            ) {
                show = true;
            }
        }
        if show {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
    }
}
