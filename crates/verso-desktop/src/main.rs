//! Verso's desktop app: for now one empty window.
use gpui::{
    App, AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _, TaskExt as _, Window,
    WindowOptions, div,
};
use gpui_component::{Root, TitleBar};

struct Shell;

impl Render for Shell {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        // GNOME draws no title bar for a Wayland window.
        div().size_full().flex().flex_col().child(TitleBar::new().child("Verso"))
    }
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        gpui_component::init(cx);
        let options = WindowOptions {
            titlebar: Some(TitleBar::title_bar_options()),
            app_id: Some("app.versoreader.desktop".into()),
            ..WindowOptions::default()
        };
        cx.open_window(options, |window, cx| {
            window.set_window_title("Verso");
            let shell = cx.new(|_| Shell);
            cx.new(|cx| Root::new(shell, window, cx))
        })
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
