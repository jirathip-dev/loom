use objc2::MainThreadMarker;
use objc2_ui_kit::{
    UIApplication, UICoordinateSpace, UISceneActivationState, UIView, UIWindowScene,
};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle, UiKitWindowHandle};
use winit::window::Window;

#[allow(
    unsafe_code,
    reason = "the one way from winit's window to UIKit's (R5)"
)]
fn view(handle: &UiKitWindowHandle, _: MainThreadMarker) -> &UIView {
    // SAFETY: `winit` names a `UIView` of its own here, which lives as long as `window`, and this is the thread that may use one.
    unsafe { handle.ui_view.cast::<UIView>().as_ref() }
}

fn rank(scene: &UIWindowScene) -> u8 {
    match scene.activationState() {
        UISceneActivationState::ForegroundActive => 0,
        UISceneActivationState::ForegroundInactive => 1,
        UISceneActivationState::Background => 2,
        _ => 3,
    }
}

pub fn join(window: &Window) {
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::UiKit(handle) = handle.as_raw() else {
        return;
    };
    let Some(thread) = MainThreadMarker::new() else {
        return;
    };
    let Some(own) = view(&handle, thread).window() else {
        return;
    };
    if own.windowScene().is_some() {
        return;
    }
    let scenes = UIApplication::sharedApplication(thread).connectedScenes();
    let Some(scene) = scenes
        .into_iter()
        .filter_map(|scene| scene.downcast::<UIWindowScene>().ok())
        .min_by_key(|scene| rank(scene))
    else {
        return;
    };
    let controller = own.rootViewController();
    own.setRootViewController(None);
    own.setWindowScene(Some(&scene));
    own.setRootViewController(controller.as_deref());
    #[allow(deprecated, reason = "what takes its place is not there before iOS 26")]
    own.setFrame(scene.coordinateSpace().bounds());
    own.makeKeyAndVisible();
}
