//! Read-only access to the official Minecraft 26.4 client jar resources.
use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::Mutex;
use zip::ZipArchive;

pub struct Assets {
    archive: Mutex<ZipArchive<File>>,
    names: HashSet<String>,
}

impl Assets {
    pub fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
        let archive = ZipArchive::new(file).map_err(|e| format!("read zip: {e}"))?;
        let names = archive.file_names().map(|s| s.to_string()).collect();
        Ok(Self { archive: Mutex::new(archive), names })
    }

    pub fn has(&self, path: &str) -> bool {
        self.names.contains(path)
    }

    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        let mut archive = self.archive.lock().ok()?;
        let mut file = archive.by_name(path).ok()?;
        let mut out = Vec::new();
        file.read_to_end(&mut out).ok()?;
        Some(out)
    }

    pub fn read_text(&self, path: &str) -> Option<String> {
        let bytes = self.read(path)?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.names.iter().map(|s| s.as_str())
    }
}

/// Split an identifier like `minecraft:block/stone` into namespace and path.
pub fn split_id(id: &str) -> (&str, &str) {
    match id.split_once(':') {
        Some((ns, path)) => (ns, path),
        None => ("minecraft", id),
    }
}

/// Resolve a namespaced or default-namespace resource id to `namespace:path`.
pub fn normalize_id(id: &str) -> String {
    let (ns, path) = split_id(id.trim());
    format!("{ns}:{path}")
}
