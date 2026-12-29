use bgfm_desktop::{app::DesktopApp, config::ClientConfig};
use gpui_kit::{
    AppContext as _, Bounds, TaskExt as _, TitlebarOptions, WindowBounds, WindowOptions,
    component::{Theme, ThemeMode},
    px, size,
};

fn main() {
    // Avoid printing configuration or HTTP details on unusual errors: secrets
    // are never part of application diagnostics or persisted UI messages.
    pretty_env_logger::formatted_builder()
        .filter_level(log::LevelFilter::Warn)
        .parse_default_env()
        .init();

    // Load the managed CLI-compatible dotfile once before starting the event
    // loop. Every later network or transfer runs off the UI thread.
    let loaded = ClientConfig::load();
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            let bounds = Bounds::centered(None, size(px(1440.), px(920.)), cx);
            gpui_kit::open_window(
                WindowOptions {
                    titlebar: Some(TitlebarOptions {
                        title: Some("borrow gpu · for me".into()),
                        ..Default::default()
                    }),
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                cx,
                move |window, cx| {
                    Theme::change(ThemeMode::Dark, Some(window), cx);
                    cx.new(|cx| DesktopApp::new(loaded, window, cx))
                },
            )
            .detach_and_log_err(cx);
        });
}
