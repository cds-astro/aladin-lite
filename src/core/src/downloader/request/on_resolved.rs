//! This stores globally the notifier functions that wake up the JS.
//! It ultimately triggers a redraw of the scene.
//! There is one function per Aladin Lite instance: all the instances of a page share
//! this module, so every one of them is notified.

thread_local! {
    static WAKE_UP_CB: RefCell<Vec<js_sys::Function>> = const { RefCell::new(Vec::new()) };
}

pub fn set_on_resolved_cb(cb: js_sys::Function) {
    WAKE_UP_CB.with(|f| f.borrow_mut().push(cb));
}

use crate::JsValue;
use std::cell::RefCell;
pub fn call_on_resolved_cb() {
    WAKE_UP_CB.with(|f| {
        for cb in f.borrow().iter() {
            let _ = cb.call0(&JsValue::NULL);
        }
    });
}
