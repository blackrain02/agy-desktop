#[cfg(windows)]
#[derive(Clone, Debug)]
enum TrayEvent {
    Show,
    Quit,
}

#[cfg(windows)]
pub fn run(url: String, shutdown: impl FnOnce() + 'static, close_to_tray: std::sync::Arc<std::sync::atomic::AtomicBool>) -> Result<(), String> {
    use std::sync::atomic::Ordering;
    use tao::event::{Event, WindowEvent};
    use tao::event_loop::{ControlFlow, EventLoopBuilder};
    use tao::window::WindowBuilder;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem};
    use tray_icon::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    use wry::{NewWindowResponse, WebViewBuilder};

    let mut builder = EventLoopBuilder::<TrayEvent>::with_user_event();
    let event_loop = builder.build();
    let proxy = event_loop.create_proxy();
    let mut window_builder = WindowBuilder::new()
        .with_title("agy desktop")
        .with_inner_size(tao::dpi::LogicalSize::new(1380.0, 880.0))
        .with_min_inner_size(tao::dpi::LogicalSize::new(920.0, 600.0));
    if let Ok(icon) = tao::window::Icon::from_rgba(
        include_bytes!("../assets/icon64.rgba").to_vec(),
        64,
        64,
    ) {
        window_builder = window_builder.with_window_icon(Some(icon));
    }
    let window = window_builder
        .build(&event_loop)
        .map_err(|e| e.to_string())?;

    // System tray icon with Show / Quit menu. Kept alive for the lifetime of the event loop.
    let tray = {
        let show_item = MenuItem::with_id("show", "Show agy desktop", true, None);
        let quit_item = MenuItem::with_id("quit", "Quit", true, None);
        let menu = Menu::with_items(&[&show_item, &quit_item])
            .map_err(|e| format!("tray menu error: {e}"))?;
        let show_proxy = proxy.clone();
        let quit_proxy = proxy.clone();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
            if event.id.0 == "show" {
                let _ = show_proxy.send_event(TrayEvent::Show);
            } else if event.id.0 == "quit" {
                let _ = quit_proxy.send_event(TrayEvent::Quit);
            }
        })));
        let click_proxy = proxy.clone();
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = click_proxy.send_event(TrayEvent::Show);
            }
        }));
        let icon = tray_icon::Icon::from_rgba(
            include_bytes!("../assets/icon64.rgba").to_vec(),
            64,
            64,
        )
        .map_err(|e| format!("tray icon error: {e}"))?;
        TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("agy desktop")
            .with_icon(icon)
            .build()
            .map_err(|e| format!("tray icon error: {e}"))?
    };

    let origin = url
        .split('?')
        .next()
        .unwrap_or(&url)
        .trim_end_matches('/')
        .to_string();
    let nav_prefix = format!("{origin}/");
    let nav_origin = origin.clone();
    let webview = WebViewBuilder::new()
        .with_url(&url)
        .with_background_color((18, 18, 20, 255))
        .with_navigation_handler(move |target| {
            if target == nav_origin || target.starts_with(&nav_prefix) {
                return true;
            }
            if target.starts_with("http://") || target.starts_with("https://") {
                let _ = crate::wsl::open_url(&target);
            }
            false
        })
        .with_new_window_req_handler(move |target, _features| {
            if target.starts_with("http://") || target.starts_with("https://") {
                let _ = crate::wsl::open_url(&target);
            }
            NewWindowResponse::Deny
        })
        .build(&window)
        .map_err(|e| e.to_string())?;

    let mut shutdown: Option<Box<dyn FnOnce()>> = Some(Box::new(shutdown));
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if close_to_tray.load(Ordering::Relaxed) {
                    window.set_visible(false);
                } else {
                    if let Some(f) = shutdown.take() {
                        f();
                    }
                    *control_flow = ControlFlow::Exit;
                }
            }
            Event::UserEvent(TrayEvent::Show) => {
                window.set_minimized(false);
                window.set_visible(true);
                window.set_focus();
            }
            Event::UserEvent(TrayEvent::Quit) => {
                if let Some(f) = shutdown.take() {
                    f();
                }
                *control_flow = ControlFlow::Exit;
            }
            _ => {}
        }
        let _ = (&webview, &tray);
    })
}

#[cfg(not(windows))]
pub fn run(
    _url: String,
    _shutdown: impl FnOnce() + 'static,
    _close_to_tray: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Result<(), String> {
    Err("GUI window is only available on Windows".into())
}
