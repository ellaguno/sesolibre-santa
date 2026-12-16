//! Descarga de teselas de elevación con caché en disco.
//!
//! Fuente: Terrain Tiles de AWS Open Data (formato Terrarium de Mapzen),
//! sin llave. Datos de SRTM, GMTED, NED, ETOPO1 y otros; ver
//! https://github.com/tilezen/joerd/blob/master/docs/attribution.md

use std::{path::PathBuf, time::Duration};

use anyhow::{Context, Result};

use crate::geo::TileKey;

const URL: &str = "https://s3.amazonaws.com/elevation-tiles-prod/terrarium";

pub fn cache_dir() -> PathBuf {
    let var = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let base = var("XDG_CACHE_HOME")
        .or_else(|| var("LOCALAPPDATA"))
        .or_else(|| var("HOME").map(|h| if cfg!(target_os = "macos") { h.join("Library/Caches") } else { h.join(".cache") }))
        .unwrap_or_else(std::env::temp_dir);
    base.join("trineo")
}

/// PNG de una tesela: del disco si ya se bajó; si no, de la red.
pub fn terrarium(key: TileKey) -> Result<Vec<u8>> {
    let path = cache_dir().join(format!("terrarium/{}/{}/{}.png", key.z, key.x, key.y));
    if let Ok(bytes) = std::fs::read(&path) {
        return Ok(bytes);
    }
    let url = format!("{URL}/{}/{}/{}.png", key.z, key.x, key.y);
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(20))).build().into();
    let bytes = agent.get(&url).call().with_context(|| url.clone())?.body_mut().with_config().limit(8 << 20).read_to_vec()?;
    if let Some(dir) = path.parent() {
        // Escritura atómica: otro hilo o proceso nunca ve un archivo a medias.
        let tmp = path.with_extension(format!("tmp{}", std::process::id()));
        if std::fs::create_dir_all(dir).is_ok() && std::fs::write(&tmp, &bytes).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
    Ok(bytes)
}
