use laravel::http::Request;
use laravel::inertia::{self, Props, RootPage, props};
use laravel::view::Html;

use crate::config::SpintoConfig;

/// Renders Spinto's pages in its own document with its own prebuilt assets, so the host's
/// frontend, Vite setup and root view are never involved.
pub struct SpintoInertia;

impl inertia::Middleware for SpintoInertia {
    fn root_view(&self, page: &RootPage<'_>) -> laravel::Result<Html> {
        let script = laravel::url::vendor_asset("spinto", "app.js");
        let style = laravel::url::vendor_asset("spinto", "app.css");

        Ok(Html::raw(format!(
            r#"<!DOCTYPE html>
<html lang="en" class="h-full">
    <head>
        <meta charset="utf-8">
        <meta name="viewport" content="width=device-width, initial-scale=1">
        <meta name="robots" content="noindex, nofollow">
        <script>
            (() => {{
                const stored = localStorage.getItem('flux.appearance');
                const dark = stored === 'dark' || ((!stored || stored === 'system') && matchMedia('(prefers-color-scheme: dark)').matches);
                document.documentElement.classList.toggle('dark', dark);
            }})();
        </script>
        <link rel="stylesheet" href="{style}">
        <script type="module" src="{script}"></script>
        {head}
    </head>
    <body class="h-full antialiased">
        {body}
    </body>
</html>"#,
            head = page.head(),
            body = page.body(),
        )))
    }

    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let settings = laravel::config().section::<SpintoConfig>().clone();
        let _ = request;

        Ok(props! {
            spinto => super::handlers::shared(&settings),
        })
    }
}
