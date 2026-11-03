use tauri::WebviewWindow;

use crate::error::AppError;

#[cfg(target_os = "windows")]
pub fn set_collapsed(window: &WebviewWindow, collapsed: bool) -> Result<(), AppError> {
    use std::{ffi::c_void, ptr::null_mut};

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetClientRect(window: *mut c_void, rect: *mut Rect) -> i32;
        fn SetWindowRgn(window: *mut c_void, region: *mut c_void, redraw: i32) -> i32;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateEllipticRgn(left: i32, top: i32, right: i32, bottom: i32) -> *mut c_void;
        fn DeleteObject(object: *mut c_void) -> i32;
    }

    let window = window.hwnd().map_err(|error| {
        AppError::Configuration(format!("window handle is unavailable: {error}"))
    })?;
    let hwnd = window.0;

    if !collapsed {
        let applied = unsafe { SetWindowRgn(hwnd, null_mut(), 1) };
        return if applied != 0 {
            Ok(())
        } else {
            Err(AppError::Configuration(
                "window shape could not be removed".into(),
            ))
        };
    }

    let mut rect = Rect {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    if unsafe { GetClientRect(hwnd, &mut rect) } == 0 {
        return Err(AppError::Configuration(
            "window client size is unavailable".into(),
        ));
    }

    let region = unsafe { CreateEllipticRgn(0, 0, rect.right, rect.bottom) };
    if region.is_null() {
        return Err(AppError::Configuration(
            "window shape could not be created".into(),
        ));
    }

    if unsafe { SetWindowRgn(hwnd, region, 1) } == 0 {
        unsafe {
            DeleteObject(region);
        }
        return Err(AppError::Configuration(
            "window shape could not be applied".into(),
        ));
    }

    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn set_collapsed(_window: &WebviewWindow, _collapsed: bool) -> Result<(), AppError> {
    Ok(())
}
