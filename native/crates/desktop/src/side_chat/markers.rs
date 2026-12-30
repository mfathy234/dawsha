use super::CopyMarker;

#[derive(serde::Serialize, serde::Deserialize)]
struct SavedMarkers {
    version: u64,
    markers: Vec<CopyMarker>,
}

/// Where copied conversation markers are kept between app runs.
pub fn marker_path() -> std::path::PathBuf {
    dawsha_supervisor::paths::data_dir().join("side-chat-copies.json")
}

/// Reads saved markers, keeping damaged or newer data aside before returning an error.
pub fn load_markers(path: &std::path::Path) -> Result<Vec<CopyMarker>, String> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("Could not read copy markers: {error}")),
    };
    let saved: SavedMarkers = serde_json::from_slice(&bytes).map_err(|_| preserve_markers(path))?;
    if saved.version != 1 {
        return Err(preserve_markers(path));
    }
    Ok(saved.markers)
}

/// Saves known copies without replacing a damaged marker file.
pub fn save_markers(path: &std::path::Path, markers: &[CopyMarker]) -> Result<(), String> {
    if !dawsha_core::local_path::is_local(path) || !dawsha_core::local_path::stays_local(path) {
        return Err("The copy marker file must be local.".into());
    }
    if path.exists() {
        load_markers(path)?;
    }
    let saved = SavedMarkers {
        version: 1,
        markers: markers.to_vec(),
    };
    let bytes = serde_json::to_vec_pretty(&saved).map_err(|error| error.to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("Could not save copy markers: {error}"))?;
    }
    dawsha_store::write_atomic(path, &bytes)
        .map_err(|error| format!("Could not save copy markers: {error}"))
}

fn preserve_markers(path: &std::path::Path) -> String {
    let mut suffix = 0_u32;
    loop {
        let base = path.file_name().unwrap_or_default().to_string_lossy();
        let name = if suffix == 0 {
            format!("{base}.damaged")
        } else {
            format!("{base}.damaged-{suffix}")
        };
        let aside = path.with_file_name(name);
        if aside.exists() {
            suffix = suffix.saturating_add(1);
            continue;
        }
        return match std::fs::rename(path, aside) {
            Ok(()) => "The saved copy markers were damaged or newer and were kept aside.".into(),
            Err(_) => {
                "The saved copy markers were damaged or newer and could not be kept aside.".into()
            }
        };
    }
}

/// Whether a session is a copied conversation and should be excluded from personal session counts.
pub fn is_copy(session_id: &str, markers: &[CopyMarker]) -> bool {
    markers
        .iter()
        .any(|marker| marker.copy_session_id == session_id)
}
