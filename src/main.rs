#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commit;
mod config;
mod release;
mod view;

use gpui::{
    prelude::*, px, size, App, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions,
};
use gpui_component::Root;
use view::MoveView;

type Result<T> = std::result::Result<T, String>;

fn main() {
    Application::new().run(|cx: &mut App| {
        gpui_component::init(cx);
        #[cfg(target_os = "macos")]
        {
            use gpui::{actions, KeyBinding, Menu, MenuItem};

            actions!(move_app, [Quit]);
            cx.on_action(|_: &Quit, cx| cx.quit());
            cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
            cx.set_menus(vec![Menu {
                name: "move".into(),
                items: vec![MenuItem::action("Quit move", Quit)],
            }]);
        }
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        cx.open_window(window_options("move", 560., 320., cx), |window, cx| {
            let view = cx.new(|cx| MoveView::new(window, cx));
            cx.new(|cx| Root::new(view, window, cx))
        })
        .expect("could not open the move window");
        cx.activate(true);
    });
}

fn window_options(title: &'static str, width: f32, height: f32, cx: &App) -> WindowOptions {
    WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            ..Default::default()
        }),
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(width), px(height)),
            cx,
        ))),
        app_id: Some("move".into()),
        window_min_size: Some(size(px(420.), px(260.))),
        ..Default::default()
    }
}
