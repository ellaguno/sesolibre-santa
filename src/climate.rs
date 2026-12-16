//! Clima medio del mes: hasta dónde baja la nieve en cada parte del mundo.
//! Datos: medias 1991-2020 del reanálisis NCEP/NCAR (ver tools/clima.py).

static DATA: &[u8] = include_bytes!("../assets/clima.bin");
const LATS: usize = 73;
const LONS: usize = 144;

/// Grados que pierde el aire por metro de subida.
const LAPSE: f64 = 5.5e-3;
/// Media mensual con la que la nieve suele aguantar en el suelo.
const SNOW_TEMP: f64 = 2.0;
/// Altura típica del nivel de 1000 hPa al que se refieren los datos (m).
const BASE: f64 = 110.0;

/// Temperatura media (°C) cerca del nivel del mar en esa fecha.
pub fn sea_level_temp(lat: f64, lon: f64, unix: f64) -> f64 {
    let y = ((90.0 - lat) / 2.5).clamp(0.0, (LATS - 1) as f64);
    let x = lon.rem_euclid(360.0) / 2.5;
    let at = |m: usize, i: usize, j: usize| DATA[(m * LATS + i.min(LATS - 1)) * LONS + j % LONS] as i8 as f64 * 0.5;
    let (i, j) = (y as usize, x as usize);
    let (fy, fx) = (y.fract(), x.fract());
    let month = |m: usize| {
        let row = |i: usize| at(m, i, j) * (1.0 - fx) + at(m, i, j + 1) * fx;
        row(i) * (1.0 - fy) + row(i + 1) * fy
    };
    // Los datos valen a mitad de mes; entre medias se interpola.
    let t = ((unix / (365.2425 * 86_400.0)).rem_euclid(1.0) * 12.0 - 0.5).rem_euclid(12.0);
    let m = t as usize % 12;
    month(m) * (1.0 - t.fract()) + month((m + 1) % 12) * t.fract()
}

/// Altitud (m) a partir de la cual hay nieve, y calidez del lugar (0 frío,
/// 1 cálido: los árboles siguen verdes).
pub fn snow(lat: f64, lon: f64, unix: f64) -> (f32, f32) {
    let t = sea_level_temp(lat, lon, unix);
    ((BASE + (t - SNOW_TEMP) / LAPSE) as f32, ((t - 7.0) / 6.0).clamp(0.0, 1.0) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nieve_en_nochebuena() {
        let t = crate::astro::unix_from_civil(2026, 12, 24, 21, 30);
        let line = |lat, lon| snow(lat, lon, t).0;
        assert!(line(47.27, 11.39) < 500.0, "Innsbruck (570 m) nevado");
        assert!(line(46.81, -71.21) < 0.0, "Quebec nevado");
        assert!(line(48.86, 2.35) > 300.0, "Paris (35 m) sin nieve");
        assert!(line(19.43, -99.13) > 3500.0, "Mexico (2240 m) sin nieve");
        assert!(line(-33.45, -70.67) > 2500.0, "Santiago en verano");
    }
}
