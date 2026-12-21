// A request image should not be used outside this module
// but contained inside a more specific type of query (e.g. for a tile or allsky)
pub mod allsky;
pub mod moc;
pub mod on_resolved;
pub mod tile;

use wasm_bindgen_futures::JsFuture;

use crate::downloader::request::on_resolved::call_on_resolved_cb;
use crate::time::Time;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::Future;
use std::rc::Rc;
use wasm_bindgen::JsValue;
use web_sys::{AbortController, AbortSignal};

pub type Url = String;

thread_local! {
    // The requests in flight built with `new_shared`, by url. They are shared
    // between all the Aladin Lite instances of the page.
    static IN_FLIGHT: RefCell<HashMap<Url, Box<dyn Any>>> = RefCell::new(HashMap::new());
}

pub struct Request<R> {
    pub data: Rc<RefCell<Option<R>>>,
    pub time_request: Time,
    resolved: Rc<Cell<ResolvedStatus>>,
    // Only present when the request was built with `new_abortable`
    abort_controller: Option<AbortController>,
    // Number of requests sharing this fetch that have not been cancelled
    users: Rc<Cell<usize>>,
    cancelled: Cell<bool>,
    // Only present when the request was built with `new_shared`
    url: Option<Url>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ResolvedStatus {
    NotResolved,
    Failed,
    Found,
    Cancelled,
}

impl<R> Request<R>
where
    R: 'static,
{
    /// Abortable request: `make_fut` receives an `AbortSignal` that must be
    /// passed to the fetch (via `RequestInit::set_signal`).
    pub fn new_abortable<C, F>(make_fut: C) -> Result<Self, JsValue>
    where
        C: FnOnce(AbortSignal) -> F,
        F: Future<Output = Result<R, JsValue>> + 'static,
    {
        let controller = AbortController::new()?;
        let f = make_fut(controller.signal());
        Ok(Self::spawn(f, Some(controller), None))
    }

    /// Abortable request shared between the requests of the same url
    /// in flight: the url is fetched once, and the fetch is aborted only
    /// when all the requests sharing it have been cancelled.
    pub fn new_shared<C, F>(url: &str, make_fut: C) -> Result<Self, JsValue>
    where
        C: FnOnce(AbortSignal) -> F,
        F: Future<Output = Result<R, JsValue>> + 'static,
    {
        let shared = IN_FLIGHT.with(|m| {
            m.borrow()
                .get(url)
                .and_then(|r| r.downcast_ref::<Self>())
                .map(|r| r.share())
        });
        if let Some(r) = shared {
            r.users.set(r.users.get() + 1);
            return Ok(r);
        }

        let controller = AbortController::new()?;
        let f = make_fut(controller.signal());
        let r = Self::spawn(f, Some(controller), Some(url.to_owned()));
        IN_FLIGHT.with(|m| m.borrow_mut().insert(url.to_owned(), Box::new(r.share())));

        Ok(r)
    }

    // Another handle on the same fetch
    fn share(&self) -> Self {
        Self {
            data: self.data.clone(),
            time_request: self.time_request,
            resolved: self.resolved.clone(),
            abort_controller: self.abort_controller.clone(),
            users: self.users.clone(),
            cancelled: Cell::new(false),
            url: self.url.clone(),
        }
    }

    fn spawn<F>(f: F, abort_controller: Option<AbortController>, url: Option<Url>) -> Self
    where
        F: Future<Output = Result<R, JsValue>> + 'static,
    {
        let resolved = Rc::new(Cell::new(ResolvedStatus::NotResolved));
        let data = Rc::new(RefCell::new(None));
        let time_request = Time::now();

        {
            let data_cloned = data.clone();
            let resolved_cloned = resolved.clone();
            let url = url.clone();

            wasm_bindgen_futures::spawn_local(async move {
                let resp = f.await;

                // The request was cancelled while in flight: an aborted fetch
                // rejects with an AbortError, so don't turn that into `Failed`
                // and don't store any late result.
                if resolved_cloned.get() == ResolvedStatus::Cancelled {
                    return;
                }

                if let Some(url) = url {
                    IN_FLIGHT.with(|m| m.borrow_mut().remove(&url));
                }

                match resp {
                    Ok(resp) => {
                        data_cloned.replace(Some(resp));
                        resolved_cloned.set(ResolvedStatus::Found);

                        // Notify JS that a resource has arrived
                        call_on_resolved_cb();
                    }
                    Err(_) => resolved_cloned.set(ResolvedStatus::Failed),
                }
            });
        }

        Self {
            data,
            resolved,
            time_request,
            abort_controller,
            users: Rc::new(Cell::new(1)),
            cancelled: Cell::new(false),
            url,
        }
    }

    /// Cancel the request. Does nothing if it already resolved.
    /// A shared fetch is cancelled when all its requests are cancelled.
    pub fn cancel(&self) {
        if self.cancelled.get() || self.resolved.get() != ResolvedStatus::NotResolved {
            return;
        }

        self.cancelled.set(true);
        self.users.set(self.users.get() - 1);
        if self.users.get() > 0 {
            return;
        }

        self.resolved.set(ResolvedStatus::Cancelled);

        if let Some(url) = &self.url {
            IN_FLIGHT.with(|m| m.borrow_mut().remove(url));
        }

        if let Some(controller) = &self.abort_controller {
            controller.abort();
        }
    }

    pub fn is_resolved(&self) -> bool {
        self.cancelled.get() || self.resolve_status() != ResolvedStatus::NotResolved
    }

    fn resolve_status(&self) -> ResolvedStatus {
        self.resolved.get()
    }

    pub fn get_data(&self) -> Rc<RefCell<Option<R>>> {
        self.data.clone()
    }
}

use allsky::AllskyRequest;
use moc::MOCRequest;
use tile::TileRequest;
pub enum RequestType {
    Tile(TileRequest),
    Allsky(AllskyRequest),
    Moc(MOCRequest),
}

use crate::downloader::QueryId;
impl RequestType {
    pub fn id(&self) -> &QueryId {
        match self {
            RequestType::Tile(request) => &request.id,
            RequestType::Allsky(request) => &request.id,
            RequestType::Moc(request) => &request.hips_cdid,
        }
    }

    pub fn is_resolved(&self) -> bool {
        match self {
            RequestType::Tile(request) => request.request.is_resolved(),
            RequestType::Allsky(request) => request.request.is_resolved(),
            RequestType::Moc(request) => request.request.is_resolved(),
        }
    }
}

use crate::Abort;
use web_sys::RequestCredentials;

use wasm_bindgen::closure::Closure;

fn abort_error() -> JsValue {
    let err = js_sys::Error::new("The request was aborted");
    err.set_name("AbortError");
    err.into()
}

async fn query_html_image(
    url: &str,
    credentials: RequestCredentials,
    signal: &AbortSignal,
) -> Result<web_sys::HtmlImageElement, JsValue> {
    // Already cancelled before we started: don't even create the request
    if signal.aborted() {
        return Err(abort_error());
    }

    let image = web_sys::HtmlImageElement::new().unwrap_abort();
    let image_cloned = image.clone();

    let cors_value = match credentials {
        RequestCredentials::Include => Some("use-credentials"),
        RequestCredentials::Omit => Some("anonymous"),
        RequestCredentials::SameOrigin => Some(""),
        _ => None,
    };

    // Kept alive until the promise settles, then unregistered
    let mut on_abort: Option<Closure<dyn FnMut()>> = None;

    let promise =
        js_sys::Promise::new(&mut |resolve: js_sys::Function, reject: js_sys::Function| {
            image_cloned.set_cross_origin(cors_value);
            image_cloned.set_onload(Some(&resolve));
            image_cloned.set_onerror(Some(&reject));

            let img = image_cloned.clone();
            let closure = Closure::<dyn FnMut()>::new(move || {
                // Detach handlers first so the error event caused by
                // clearing src doesn't race with our AbortError
                img.set_onload(None);
                img.set_onerror(None);
                // Changing src cancels the in-flight download
                img.set_src("");
                let _ = reject.call1(&JsValue::NULL, &abort_error());
            });

            let _ =
                signal.add_event_listener_with_callback("abort", closure.as_ref().unchecked_ref());
            on_abort = Some(closure);

            image_cloned.set_src(url);
        });

    let res = JsFuture::from(promise).await;

    // Unregister the listener whatever happened, then free the closure
    if let Some(closure) = on_abort {
        let _ =
            signal.remove_event_listener_with_callback("abort", closure.as_ref().unchecked_ref());
    }

    res?;
    Ok(image)
}

use wasm_bindgen::JsCast;
use web_sys::RequestInit;
use web_sys::RequestMode;
use web_sys::Response;
#[allow(dead_code)]
async fn query_bitmap_from_blob(
    url: &str,
    mode: RequestMode,
    credentials: RequestCredentials,
    signal: &AbortSignal,
) -> Result<web_sys::ImageBitmap, JsValue> {
    let window = web_sys::window().unwrap_abort();

    let mut opts = RequestInit::new();
    opts.method("GET");
    opts.mode(mode);
    opts.credentials(credentials);
    opts.signal(Some(signal));

    let request = web_sys::Request::new_with_str_and_init(url, &opts).unwrap_abort();
    let resp_value = JsFuture::from(window.fetch_with_request(&request)).await?;
    // `resp_value` is a `Response` object.
    debug_assert!(resp_value.is_instance_of::<Response>());
    let resp: Response = resp_value.dyn_into()?;

    if resp.ok() {
        let blob = JsFuture::from(resp.blob()?)
            .await?
            .dyn_into::<web_sys::Blob>()?;
        let image_bitmap = JsFuture::from(window.create_image_bitmap_with_blob(&blob)?).await?;

        Ok(image_bitmap.into())
    } else {
        Err(JsValue::from_str(
            "Response status code not between 200-299.",
        ))
    }
}

async fn query_blob(
    url: &str,
    mode: RequestMode,
    credentials: RequestCredentials,
    signal: &AbortSignal,
) -> Result<web_sys::Blob, JsValue> {
    let window = web_sys::window().unwrap_abort();

    let mut opts = RequestInit::new();
    opts.method("GET");
    opts.mode(mode);
    opts.credentials(credentials);
    opts.signal(Some(signal));

    let request = web_sys::Request::new_with_str_and_init(url, &opts).unwrap_abort();
    let resp_value = JsFuture::from(window.fetch_with_request(&request)).await?;
    // `resp_value` is a `Response` object.
    debug_assert!(resp_value.is_instance_of::<Response>());
    let resp: Response = resp_value.dyn_into()?;

    if resp.ok() {
        let blob = JsFuture::from(resp.blob()?)
            .await?
            .dyn_into::<web_sys::Blob>()?;

        Ok(blob)
    } else {
        Err(JsValue::from_str(
            "Response status code not between 200-299.",
        ))
    }
}
