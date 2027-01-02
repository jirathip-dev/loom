pub fn view() {
    unsafe { handle.ui_view.cast::<UIView>().as_ref() }
}
