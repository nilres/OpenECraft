//! Sends the requests of the background clients. A web page sets how its requests are
//! prepared ([`set_prepare`]): the browser sends no cookies unless asked, and the
//! sign-in of Cloudflare Access in front of the page's own servers is a cookie.

use ehttp::streaming::Part;
use std::ops::ControlFlow;
use std::sync::OnceLock;

static PREPARE: OnceLock<fn(&mut ehttp::Request)> = OnceLock::new();

/// Sets how every request is prepared before it is sent (once, at the start).
pub fn set_prepare(prepare: fn(&mut ehttp::Request)) {
    let _ = PREPARE.set(prepare);
}

/// The request as it is sent.
pub fn prepared(mut request: ehttp::Request) -> ehttp::Request {
    if let Some(prepare) = PREPARE.get() {
        prepare(&mut request);
    }
    request
}

/// Sends a request in the background (`ehttp::fetch`), prepared. A request Require
/// encryption refuses ([`crate::encryption`]) fails without being sent. With the feature
/// `pinning` (the native applications) the certificate is checked by [`crate::pinned`].
pub fn fetch(request: ehttp::Request, on_done: impl 'static + Send + FnOnce(ehttp::Result<ehttp::Response>)) {
    #[cfg(feature = "pinning")]
    if crate::encryption::refused(&request.url).is_none() {
        return crate::pinned::fetch(prepared(request), on_done);
    }
    fetch_public(request, on_done)
}

/// As [`fetch`], but only a certificate of a public authority counts: for the updates of
/// the program, which no pin and no answer of the user may redirect.
pub fn fetch_public(request: ehttp::Request, on_done: impl 'static + Send + FnOnce(ehttp::Result<ehttp::Response>)) {
    match crate::encryption::refused(&request.url) {
        // An address ehttp cannot send to fails like any request: later, off the caller's
        // stack, so that callers holding a lock the answer takes do not deadlock.
        Some(why) => ehttp::fetch(ehttp::Request::get("refused:"), move |_| on_done(Err(why))),
        None => ehttp::fetch(prepared(request), move |answer| on_done(crate::encryption::checked(answer))),
    }
}

/// Sends a request in the background; `on_data` gets the answer piece by piece
/// (`ehttp::streaming::fetch`), under the same rules as with [`fetch`].
pub fn stream(request: ehttp::Request, on_data: impl 'static + Send + Fn(ehttp::Result<Part>) -> ControlFlow<()>) {
    if let Some(why) = crate::encryption::refused(&request.url) {
        return ehttp::fetch(ehttp::Request::get("refused:"), move |_| {
            let _ = on_data(Err(why));
        });
    }
    // An answer a redirect led to plain http:// is refused.
    let checked = move |part| match part {
        Ok(Part::Response(head)) => match crate::encryption::refused(&head.url) {
            Some(why) => {
                let _ = on_data(Err(why));
                ControlFlow::Break(())
            }
            None => on_data(Ok(Part::Response(head))),
        },
        part => on_data(part),
    };
    #[cfg(feature = "pinning")]
    if crate::pinned::https(&request.url) {
        return crate::pinned::stream(request, checked);
    }
    ehttp::streaming::fetch(request, checked)
}

#[cfg(test)]
mod tests;
