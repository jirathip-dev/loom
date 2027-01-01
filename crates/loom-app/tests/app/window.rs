#[test]
fn an_app_can_fill_the_screen_and_give_its_window_an_icon() {
    fn dress(window: &loom_app::Window) {
        window.set_fullscreen(Some(loom_app::Fullscreen::Borderless(None)));
        window.set_window_icon(loom_app::Icon::from_rgba(vec![255; 4], 1, 1).ok());
    }
    let _: fn(&loom_app::Window) = dress;
}
