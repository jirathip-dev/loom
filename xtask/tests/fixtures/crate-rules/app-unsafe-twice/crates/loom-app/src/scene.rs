pub fn view() {
    unsafe { handle.ui_view.cast::<UIView>().as_ref() }
}

pub fn other(at: *const u8) -> u8 {
    unsafe { *at }
}
