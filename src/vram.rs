//! Memoria de la tarjeta gráfica: quedarse sin ella no debe cerrar el juego.
//!
//! El terreno y las poblaciones se cargan bajo vigilancia: lo que no cabe se
//! descarta y se reintenta después. Cualquier otro faltante se anota y la
//! ventana responde bajando la calidad.

use std::sync::{
    atomic::{AtomicBool, Ordering::Relaxed},
    Arc,
};

/// Lo que siempre debe quedar libre: si la memoria llega a cero al mandar un
/// cuadro, wgpu da por perdida la tarjeta y ya no hay remedio.
const RESERVE: u64 = 96 << 20;
/// Cada cuánto crecimiento se comprueba la reserva.
const STEP: u64 = 24 << 20;
/// Ningún límite baja de aquí.
const FLOOR: u64 = 128 << 20;
/// Cuadros antes de reintentar lo que no cupo.
pub const RETRY: u64 = 120;

static SHORT: AtomicBool = AtomicBool::new(false);
static EVER: AtomicBool = AtomicBool::new(false);

/// Sin esto, wgpu cierra el programa ante cualquier error.
pub fn watch(device: &wgpu::Device) {
    device.on_uncaptured_error(Arc::new(|e: wgpu::Error| match e {
        wgpu::Error::OutOfMemory { .. } => {
            note();
            SHORT.store(true, Relaxed);
        }
        // Lo que no cupo deja errores en cadena hasta que se rehace.
        e if EVER.load(Relaxed) => log::debug!("tras faltar memoria gráfica: {e}"),
        e => panic!("error de la tarjeta gráfica: {e}"),
    }));
    // Para probar: ocupa tantos MB, como si otros programas los usaran.
    let hog: u64 = std::env::var("TRINEO_OCUPAR").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let taken = (0..hog / 64).map_while(|_| guarded(device, || block(device, 64 << 20)).map(std::mem::forget)).count();
    if hog > 0 {
        log::info!("memoria gráfica ocupada a propósito: {} MB", taken * 64);
        EVER.store(false, Relaxed);
    }
}

fn block(device: &wgpu::Device, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor { label: Some("reserva"), size, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
}

fn note() {
    if !EVER.swap(true, Relaxed) {
        log::warn!("falta memoria en la tarjeta gráfica: se carga menos detalle. Cerrar otros programas ayuda");
    }
}

/// ¿Faltó memoria para algo indispensable desde la última pregunta?
pub fn take_short() -> bool {
    SHORT.swap(false, Relaxed)
}

/// Crea recursos; `None` si no cupieron.
pub fn guarded<T>(device: &wgpu::Device, make: impl FnOnce() -> T) -> Option<T> {
    let invalid = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let made = make();
    let memory = pollster::block_on(memory.pop());
    let invalid = pollster::block_on(invalid.pop());
    if memory.is_some() {
        note();
        return None;
    }
    if let Some(e) = invalid {
        panic!("error de la tarjeta gráfica: {e}");
    }
    Some(made)
}

/// Como `create_buffer_init`, que entra en pánico si no hay memoria.
pub fn buffer(device: &wgpu::Device, queue: &wgpu::Queue, label: &str, contents: &[u8], usage: wgpu::BufferUsages) -> wgpu::Buffer {
    let buf = device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: contents.len() as u64, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    queue.write_buffer(&buf, 0, contents);
    buf
}

/// Lo que ocupa un conjunto de teselas y hasta dónde puede crecer.
pub struct Budget {
    pub used: u64,
    limit: u64,
    /// Lo ocupado cuando se comprobó la reserva por última vez.
    checked: u64,
}

impl Budget {
    pub fn new(megabytes: u64) -> Self {
        Self { used: 0, limit: megabytes << 20, checked: 0 }
    }

    /// ¿Cabe algo más sin tocar la reserva?
    pub fn room(&mut self, device: &wgpu::Device) -> bool {
        self.checked = self.checked.min(self.used);
        if self.used < self.checked + STEP {
            return true;
        }
        let free = guarded(device, || block(device, RESERVE)).is_some();
        if free {
            self.checked = self.used;
        }
        free
    }

    /// No cupo: de aquí en adelante, conformarse con menos.
    pub fn tighten(&mut self) {
        self.limit = self.limit.min(self.used / 10 * 8).max(FLOOR);
    }

    /// Claves que hay que soltar, de la más olvidada a la más reciente.
    /// `idle` trae (clave, último uso, bytes) de lo que no está en uso.
    pub fn excess<K>(&self, mut idle: Vec<(K, u64, u64)>) -> Vec<K> {
        idle.sort_by_key(|t| t.1);
        let mut over = self.used.saturating_sub(self.limit);
        idle.into_iter().map_while(|(k, _, b)| (over > 0).then(|| { over = over.saturating_sub(b); k })).collect()
    }

    /// Metros que conviene mover el alcance en este cuadro.
    pub fn lean(&self) -> f64 {
        if self.over() {
            -20.0
        } else if self.used < self.limit / 3 {
            2.0
        } else {
            0.0
        }
    }

    pub fn over(&self) -> bool {
        self.used > self.limit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suelta_primero_lo_olvidado() {
        let mut b = Budget::new(200);
        b.used = 230 << 20;
        let idle = vec![('a', 9, 20 << 20), ('b', 1, 20 << 20), ('c', 5, 20 << 20)];
        assert_eq!(b.excess(idle), ['b', 'c']);
        b.used = 200 << 20;
        assert!(!b.over() && b.excess(vec![('a', 1, 1)]).is_empty());
        b.tighten();
        assert!(b.over());
    }
}
