use worker::{
    AbortSignal, Fetch, Headers, Method, Request, RequestInit, RequestRedirect, Response,
};

pub(crate) async fn send(
    url: &str,
    method: Method,
    headers: Headers,
    body: Option<String>,
) -> worker::Result<Response> {
    let mut init = RequestInit::new();
    init.with_method(method)
        .with_headers(headers)
        .with_redirect(RequestRedirect::Manual);
    if let Some(body) = body {
        init.with_body(Some(body.into()));
    }
    let request = Request::new_with_init(url, &init)?;
    let timeout = AbortSignal::from(web_sys::AbortSignal::timeout_with_u32(10_000));
    Fetch::Request(request).send_with_signal(&timeout).await
}
