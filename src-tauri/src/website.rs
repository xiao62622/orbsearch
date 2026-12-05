use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(desktop)]
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Wry};
use url::{Origin, Url};

use crate::error::AppError;

static NEXT_WINDOW: AtomicU64 = AtomicU64::new(1);

#[tauri::command]
pub async fn open_website(app: AppHandle, url: String) -> Result<(), AppError> {
    let url = Url::parse(&url).map_err(|_| invalid_url())?;
    let app_url = app
        .config()
        .build
        .dev_url
        .as_ref()
        .filter(|_| tauri::is_dev())
        .map(Url::origin);
    if !is_website_url(&url, app_url.as_ref()) {
        return Err(invalid_url());
    }

    website_window(&app, url, app_url, false)?
        .build()
        .map_err(window_error)?;
    Ok(())
}

fn website_window(
    app: &AppHandle,
    url: Url,
    app_url: Option<Origin>,
    allow_blank: bool,
) -> Result<WebviewWindowBuilder<'_, Wry, AppHandle>, AppError> {
    let label = format!("website-{}", NEXT_WINDOW.fetch_add(1, Ordering::Relaxed));
    let title = url.host_str().map_or_else(
        || "OrbSearch".to_owned(),
        |host| format!("OrbSearch · {host}"),
    );
    let builder = WebviewWindow::builder(app, label, WebviewUrl::External(url));
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    let builder = builder.data_directory({
        app.path()
            .app_local_data_dir()
            .map_err(window_error)?
            .join("websites")
    });

    #[cfg(desktop)]
    let builder = {
        let popup_app = app.clone();
        let popup_app_url = app_url.clone();
        builder.on_new_window(move |url, features| {
            if url.as_str() != "about:blank" && !is_website_url(&url, popup_app_url.as_ref()) {
                return NewWindowResponse::Deny;
            }

            // WebView2 needs a blank webview in the opener's environment before
            // it can perform the site's navigation and link the two windows.
            let blank = Url::parse("about:blank").expect("valid blank document URL");
            let popup = website_window(&popup_app, blank, popup_app_url.clone(), true).and_then(
                |builder| {
                    builder
                        .window_features(features)
                        .build()
                        .map_err(window_error)
                },
            );
            match popup {
                Ok(window) => NewWindowResponse::Create { window },
                Err(error) => {
                    eprintln!("{error}");
                    NewWindowResponse::Deny
                }
            }
        })
    };

    Ok(builder
        .title(title)
        .inner_size(1024.0, 720.0)
        .min_inner_size(420.0, 360.0)
        .center()
        .on_navigation(move |url| {
            is_website_url(url, app_url.as_ref()) || (allow_blank && url.as_str() == "about:blank")
        })
        .on_page_load(|window, page| {
            if let Some(host) = page.url().host_str() {
                let _ = window.set_title(&format!("OrbSearch · {host}"));
            }
        }))
}

fn is_website_url(url: &Url, app_url: Option<&Origin>) -> bool {
    matches!(url.scheme(), "http" | "https")
        && !matches!(
            url.host_str(),
            None | Some("tauri.localhost" | "ipc.localhost")
        )
        && app_url != Some(&url.origin())
}

fn invalid_url() -> AppError {
    AppError::Validation("此地址无法在 OrbSearch 中打开。".into())
}

fn window_error(error: tauri::Error) -> AppError {
    AppError::Configuration(format!("无法创建网页窗口。{error}"))
}
