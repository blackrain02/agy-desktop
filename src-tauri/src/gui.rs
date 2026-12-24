#[cfg(windows)]
pub fn run(url: String) -> Result<(), String> {
    use tao::event::{Event, WindowEvent};
    use tao::event_loop::{ControlFlow, EventLoop};
    use tao::window::WindowBuilder;
    use wry::WebViewBuilder;

    let event_loop = EventLoop::new();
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

    let webview = WebViewBuilder::new()
        .with_url(&url)
        .with_background_color((18, 18, 20, 255))
        .build(&window)
        .map_err(|e| e.to_string())?;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            *control_flow = ControlFlow::Exit;
        }
        let _ = &webview;
    });
}

#[cfg(not(windows))]
pub fn run(_url: String) -> Result<(), String> {
    Err("GUI window is only available on Windows".into())
}
