use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, PanicHookInfo, catch_unwind, set_hook, take_hook};
use std::sync::Once;

thread_local! {
    static GUARDED: Cell<bool> = const { Cell::new(false) };
    static SAID: RefCell<String> = const { RefCell::new(String::new()) };
}

fn said(info: &PanicHookInfo<'_>) -> String {
    let what = info.payload_as_str().unwrap_or("it does not say why");
    let place = info.location().map(|at| format!(" at {at}"));
    format!("the game stopped{}: {what}", place.unwrap_or_default())
}

/// Does `work`, or says where and why it panicked. Nothing is printed then, as a search for the shortest log may see the same panic a thousand times.
pub fn guarded<T>(work: impl FnOnce() -> T) -> Result<T, String> {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let before = take_hook();
        set_hook(Box::new(move |info| {
            if GUARDED.get() {
                SAID.set(said(info));
            } else {
                before(info);
            }
        }));
    });
    SAID.set("the game stopped".to_owned());
    let outer = GUARDED.replace(true);
    let done = catch_unwind(AssertUnwindSafe(work));
    GUARDED.set(outer);
    done.map_err(|_| SAID.take())
}
