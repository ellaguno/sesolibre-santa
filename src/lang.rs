//! Idioma de los textos: español o inglés, según el sistema.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static ENGLISH: AtomicBool = AtomicBool::new(false);

/// Toma el idioma del sistema: español si está en español; si no, inglés.
pub fn detect() {
    let locale = sys_locale::get_locale().unwrap_or_default().to_lowercase();
    set_english(!locale.starts_with("es"));
}

pub fn set_english(on: bool) {
    ENGLISH.store(on, Relaxed);
}

pub fn english() -> bool {
    ENGLISH.load(Relaxed)
}

/// El texto en el idioma actual.
pub fn t<'a>(es: &'a str, en: &'a str) -> &'a str {
    if english() { en } else { es }
}
