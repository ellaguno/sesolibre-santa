//! Lo propio de macOS.

use std::ffi::c_void;

use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSString, NSURL};

pub fn open(url: &str) -> bool {
    unsafe {
        let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) else { return false };
        NSWorkspace::sharedWorkspace().openURL(&url)
    }
}

// winit desenfoca el fondo de las ventanas con dos funciones privadas de
// CoreGraphics, que la Mac App Store no admite. El juego no usa ese efecto:
// al definirlas aquí vacías, el programa deja de pedírselas al sistema.

#[unsafe(no_mangle)]
extern "C" fn CGSMainConnectionID() -> *mut c_void {
    std::ptr::null_mut()
}

#[unsafe(no_mangle)]
extern "C" fn CGSSetWindowBackgroundBlurRadius(_connection: *mut c_void, _window: isize, _radius: i64) -> i32 {
    0
}
