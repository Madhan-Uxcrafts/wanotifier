use laravel::http::{File, Next, middleware};
use laravel::prelude::*;

/// Serves files such as `/favicon.ico` from `public`, which would otherwise be taken for a company's address. Browsers
/// may ask for them without cookies, so a page's answer would replace the session of whoever is signed in.
#[middleware]
pub async fn serve_root_files(request: Request, next: Next) -> Response {
    let name = request.uri().path().trim_start_matches('/');
    // Company addresses never have a dot...
    let is_file = name.contains('.') && !name.contains('/');
    if !is_file {
        return next.run(request).await;
    }

    let is_safe = !name.starts_with('.')
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'));
    if !is_safe {
        return StatusCode::NOT_FOUND.into_response();
    }

    File::new(format!("public/{name}")).into_response()
}
