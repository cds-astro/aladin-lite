// A request image should not be used outside this module
// but contained inside a more specific type of query (e.g. for a tile or allsky)
pub mod allsky;
pub mod moc;
pub mod on_resolved;
pub mod tile;

use wasm_bindgen_futures::JsFuture;

use crate::downloader::request::on_resolved::call_on_resolved_cb;
use crate::time::Time;
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::rc::Rc;
use wasm_bindgen::JsValue;
use web_sys::{AbortController, AbortSignal};

pub type Url = String;
pub struct Request<R> {
    pub data: Rc<RefCell<Option<R>>>,
    pub time_request: Time,
    resolved: Rc<Cell<ResolvedStatus>>,
    // Only present when the request was built with `new_abortable`
    abort_controller: Option<AbortController>,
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
    /// Non-abortable request: `cancel()` will discard the result,
    /// but the underlying network request keeps running.
    pub fn new<F>(f: F) -> Self
    where
        F: Future<Output = Result<R, JsValue>> + 'static,
    {
        Self::spawn(f, None)
    }

    /// Abortable request: `make_fut` receives an `AbortSignal` that must be
    /// passed to the fetch (via `RequestInit::set_signal`).
    pub fn new_abortable<C, F>(make_fut: C) -> Result<Self, JsValue>
    where
        C: FnOnce(AbortSignal) -> F,
        F: Future<Output = Result<R, JsValue>> + 'static,
    {
        let controller = AbortController::new()?;
        let f = make_fut(controller.signal());
        Ok(Self::spawn(f, Some(controller)))
    }

    fn spawn<F>(f: F, abort_controller: Option<AbortController>) -> Self
    where
        F: Future<Output = Result<R, JsValue>> + 'static,
    {
        let resolved = Rc::new(Cell::new(ResolvedStatus::NotResolved));
        let data = Rc::new(RefCell::new(None));
        let time_request = Time::now();

        {
            let data_cloned = data.clone();
            let resolved_cloned = resolved.clone();

            wasm_bindgen_futures::spawn_local(async move {
                let resp = f.await;

                // The request was cancelled while in flight: an aborted fetch
                // rejects with an AbortError, so don't turn that into `Failed`
                // and don't store any late result.
                if resolved_cloned.get() == ResolvedStatus::Cancelled {
                    return;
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
        }
    }

    /// Cancel the request. Does nothing if it already resolved.
    pub fn cancel(&self) {
        if self.resolved.get() != ResolvedStatus::NotResolved {
            return;
        }

        self.resolved.set(ResolvedStatus::Cancelled);

        if let Some(controller) = &self.abort_controller {
            controller.abort();
        }
    }

    pub fn is_resolved(&self) -> bool {
        self.resolve_status() != ResolvedStatus::NotResolved
    }

    pub fn has_failed(&self) -> bool {
        self.resolve_status() == ResolvedStatus::Failed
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
