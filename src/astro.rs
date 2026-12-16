//! Efemérides de baja precisión (método de Paul Schlyter, error < 0.1° para la
//! luna con las perturbaciones mayores). Suficiente para que el cielo coincida
//! con el real a simple vista.
//!
//! Ejes del mundo: +X este, +Y arriba, -Z norte.

use glam::{DVec3, Mat3, Vec3};

pub struct Sky {
    /// Rotación de vectores ecuatoriales (x hacia el punto vernal, z al polo norte) a mundo.
    pub equ_to_world: Mat3,
    pub sun_dir: Vec3,
    pub moon_dir: Vec3,
    /// Fracción iluminada del disco lunar, 0..1.
    pub moon_phase: f32,
}

/// Segundos Unix (UTC) de una fecha civil.
pub fn unix_from_civil(y: i64, m: i64, d: i64, hh: i64, mm: i64) -> f64 {
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    (days * 86_400 + hh * 3600 + mm * 60) as f64
}

/// Interpreta "AAAA-MM-DDTHH:MM" como UTC.
pub fn parse_utc(s: &str) -> Option<f64> {
    let (date, time) = s.split_once('T')?;
    let mut d = date.split('-').map(|v| v.parse::<i64>().ok());
    let mut t = time.split(':').map(|v| v.parse::<i64>().ok());
    Some(unix_from_civil(d.next()??, d.next()??, d.next()??, t.next()??, t.next()??))
}

fn rev(deg: f64) -> f64 {
    deg.rem_euclid(360.0)
}

fn kepler(m_deg: f64, e: f64) -> f64 {
    let m = m_deg.to_radians();
    let mut ea = m + e * m.sin() * (1.0 + e * m.cos());
    for _ in 0..6 {
        ea -= (ea - e * ea.sin() - m) / (1.0 - e * ea.cos());
    }
    ea
}

pub fn compute(unix_utc: f64, lat_deg: f64, lon_deg: f64) -> Sky {
    let d = unix_utc / 86_400.0 + 2_440_587.5 - 2_451_543.5;
    let ecl = (23.4393 - 3.563e-7 * d).to_radians();

    // Sol.
    let ws = 282.9404 + 4.70935e-5 * d;
    let es = 0.016709 - 1.151e-9 * d;
    let ms = rev(356.0470 + 0.985_600_258_5 * d);
    let ea = kepler(ms, es);
    let (xv, yv) = (ea.cos() - es, (1.0 - es * es).sqrt() * ea.sin());
    let lon_sun = yv.atan2(xv) + ws.to_radians();
    let sun_ecl = DVec3::new(lon_sun.cos(), lon_sun.sin(), 0.0);

    // Luna.
    let nm = rev(125.1228 - 0.052_953_808_3 * d);
    let im = 5.1454f64.to_radians();
    let wm = rev(318.0634 + 0.164_357_322_3 * d);
    let em = 0.0549;
    let mm = rev(115.3654 + 13.064_992_950_9 * d);
    let ea = kepler(mm, em);
    let (xv, yv) = (ea.cos() - em, (1.0 - em * em).sqrt() * ea.sin());
    let vw = yv.atan2(xv) + wm.to_radians();
    let n = nm.to_radians();
    let xh = n.cos() * vw.cos() - n.sin() * vw.sin() * im.cos();
    let yh = n.sin() * vw.cos() + n.cos() * vw.sin() * im.cos();
    let zh = vw.sin() * im.sin();
    let mut lon = yh.atan2(xh).to_degrees();
    let mut lat = zh.atan2((xh * xh + yh * yh).sqrt()).to_degrees();
    let ls = ms + ws;
    let lm = mm + wm + nm;
    let dd = (lm - ls).to_radians();
    let f = (lm - nm).to_radians();
    let (msr, mmr) = (ms.to_radians(), mm.to_radians());
    lon += -1.274 * (mmr - 2.0 * dd).sin() + 0.658 * (2.0 * dd).sin() - 0.186 * msr.sin()
        - 0.059 * (2.0 * mmr - 2.0 * dd).sin()
        - 0.057 * (mmr - 2.0 * dd + msr).sin()
        + 0.053 * (mmr + 2.0 * dd).sin()
        + 0.046 * (2.0 * dd - msr).sin()
        + 0.041 * (mmr - msr).sin()
        - 0.035 * dd.sin()
        - 0.031 * (mmr + msr).sin()
        - 0.015 * (2.0 * f - 2.0 * dd).sin()
        + 0.011 * (mmr - 4.0 * dd).sin();
    lat += -0.173 * (f - 2.0 * dd).sin() - 0.055 * (mmr - f - 2.0 * dd).sin() - 0.046 * (mmr + f - 2.0 * dd).sin()
        + 0.033 * (f + 2.0 * dd).sin()
        + 0.017 * (2.0 * mmr + f).sin();
    let (lon, lat) = (lon.to_radians(), lat.to_radians());
    let moon_ecl = DVec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin());

    let ecl_to_equ = |v: DVec3| DVec3::new(v.x, v.y * ecl.cos() - v.z * ecl.sin(), v.y * ecl.sin() + v.z * ecl.cos());
    let sun_equ = ecl_to_equ(sun_ecl);
    let moon_equ = ecl_to_equ(moon_ecl);

    // Tiempo sidéreo local y rotación ecuatorial -> horizonte local.
    let ut_hours = (unix_utc / 3600.0).rem_euclid(24.0);
    let lst = (rev(ls + 180.0) + ut_hours * 15.0 + lon_deg).to_radians();
    let phi = lat_deg.to_radians();
    let to_world = |v: DVec3| {
        let x = v.x * lst.cos() + v.y * lst.sin(); // hacia el meridiano
        let east = -v.x * lst.sin() + v.y * lst.cos();
        let north = v.z * phi.cos() - x * phi.sin();
        let up = v.z * phi.sin() + x * phi.cos();
        DVec3::new(east, up, -north)
    };
    let col = |v: DVec3| to_world(v).as_vec3();
    Sky {
        equ_to_world: Mat3::from_cols(col(DVec3::X), col(DVec3::Y), col(DVec3::Z)),
        sun_dir: col(sun_equ),
        moon_dir: col(moon_equ),
        moon_phase: ((1.0 - sun_equ.dot(moon_equ)) * 0.5) as f32,
    }
}
