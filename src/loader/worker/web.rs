//! Runs a worker in a Web Worker.
//!
//! The browser itself runs the module there. It gets no functions but two that do nothing, so it
//! cannot reach the page or the network.

use std::{cell::RefCell, collections::VecDeque, rc::Rc};

use eframe::egui::Context;
use wasm_bindgen_futures::{
    js_sys::{Array, Uint8Array},
    wasm_bindgen::{JsCast as _, JsValue, closure::Closure},
};
use web_sys::{Blob, BlobPropertyBag, MessageEvent, Url};

use crate::loader::Origin;

use super::{Crash, memory};

/// What the Web Worker does.
const SCRIPT: &str = include_str!("worker.js");
/// Bytes per page of WebAssembly memory.
const PAGE: usize = 64 << 10;

thread_local! {
    /// The address of [`SCRIPT`], which is the same for all workers.
    static ADDRESS: Option<String> = address().ok();
}

/// Makes an address for [`SCRIPT`].
fn address() -> Result<String, JsValue> {
    let options = BlobPropertyBag::new();
    options.set_type("text/javascript");
    let script = Array::of1(&SCRIPT.into());

    Url::create_object_url_with_blob(&Blob::new_with_str_sequence_and_options(&script, &options)?)
}

/// What has come back: encoded outcomes, or a crash.
type Outcomes = Rc<RefCell<VecDeque<Result<Vec<u8>, Crash>>>>;

/// A Web Worker with a module. Stops when this is dropped.
pub struct Thread {
    /// The Web Worker.
    worker: web_sys::Worker,
    /// What was not fetched yet.
    outcomes: Outcomes,
    /// Takes the outcomes.
    _on_message: Closure<dyn FnMut(MessageEvent)>,
    /// Learns that the Web Worker cannot run at all.
    _on_error: Closure<dyn FnMut()>,
}

impl Thread {
    /// Starts the Web Worker. Returns `None` if the browser does not allow that.
    pub fn start(origin: Origin, code: &[u8], ctx: Context) -> Option<Self> {
        let pages = u32::try_from(origin.memory() / PAGE).ok()?;
        let code = memory::limit(code, pages)?;
        let worker = ADDRESS.with(|address| web_sys::Worker::new(address.as_ref()?).ok())?;

        let outcomes = Outcomes::default();
        let (inbox, wake) = (outcomes.clone(), ctx.clone());
        let on_message = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
            let bytes = event.data().dyn_into::<Uint8Array>();
            inbox
                .borrow_mut()
                .push_back(bytes.map(|b| b.to_vec()).map_err(|_| Crash));
            wake.request_repaint();
        });
        worker.set_onmessage(Some(on_message.as_ref().unchecked_ref()));

        let inbox = outcomes.clone();
        let on_error = Closure::<dyn FnMut()>::new(move || {
            inbox.borrow_mut().push_back(Err(Crash));
            ctx.request_repaint();
        });
        worker.set_onerror(Some(on_error.as_ref().unchecked_ref()));

        worker.post_message(&Uint8Array::from(&*code)).ok()?;

        Some(Self {
            worker,
            outcomes,
            _on_message: on_message,
            _on_error: on_error,
        })
    }

    /// Passes on an encoded call. After a crash it is lost.
    pub fn send(&self, call: &[u8]) {
        let _ = self.worker.post_message(&Uint8Array::from(call));
    }

    /// The next encoded outcome, unless nothing is new.
    pub fn receive(&self) -> Option<Result<Vec<u8>, Crash>> {
        self.outcomes.borrow_mut().pop_front()
    }
}

impl Drop for Thread {
    fn drop(&mut self) {
        self.worker.set_onmessage(None);
        self.worker.set_onerror(None);
        self.worker.terminate();
    }
}
