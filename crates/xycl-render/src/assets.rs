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
    /// Resource packs layered over the client jar, checked in reverse order (last pack wins).
    packs: Vec<(Mutex<ZipArchive<File>>, HashSet<String>)>,
}

impl Assets {
    pub fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
        let archive = ZipArchive::new(file).map_err(|e| format!("read zip: {e}"))?;
        let names = archive.file_names().map(|s| s.to_string()).collect();
        Ok(Self { archive: Mutex::new(archive), names, packs: Vec::new() })
    }

    /// Layer a zip resource pack over the jar. Entries use the usual `assets/<namespace>/...` paths.
    /// Returns the number of files in the pack.
    pub fn add_pack(&mut self, path: &Path) -> Result<usize, String> {
        let file = File::open(path).map_err(|e| format!("open pack {}: {e}", path.display()))?;
        let archive = ZipArchive::new(file).map_err(|e| format!("read pack zip: {e}"))?;
        let names: HashSet<String> = archive.file_names().map(|s| s.to_string()).collect();
        let count = names.len();
        self.packs.push((Mutex::new(archive), names));
        Ok(count)
    }

    pub fn has(&self, path: &str) -> bool {
        self.names.contains(path) || self.packs.iter().any(|(_, names)| names.contains(path))
    }

    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        for (pack, names) in self.packs.iter().rev() {
            if names.contains(path) {
                if let Ok(mut archive) = pack.lock() {
                    if let Ok(mut file) = archive.by_name(path) {
                        let mut out = Vec::new();
                        if file.read_to_end(&mut out).is_ok() {
                            return Some(out);
                        }
                    }
                }
            }
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    #[test]
    fn resource_pack_overrides_client_jar_entries() {
        let dir = std::env::temp_dir();
        let jar = dir.join(format!("xycl_assets_test_{}.zip", std::process::id()));
        let pack = dir.join(format!("xycl_pack_test_{}.zip", std::process::id()));
        let jar_files = vec![("assets/minecraft/a.txt", "jar"), ("assets/minecraft/b.txt", "only-jar")];
        let pack_files = vec![("assets/minecraft/a.txt", "pack")];
        for (path, files) in [(&jar, jar_files), (&pack, pack_files)] {
            let file = File::create(path).unwrap();
            let mut z = zip::ZipWriter::new(file);
            let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            for (name, text) in files {
                z.start_file(name, opts).unwrap();
                z.write_all(text.as_bytes()).unwrap();
            }
            z.finish().unwrap();
        }
        let mut assets = Assets::open(&jar).unwrap();
        assert_eq!(assets.read_text("assets/minecraft/a.txt").as_deref(), Some("jar"));
        assert_eq!(assets.add_pack(&pack).unwrap(), 1);
        assert_eq!(assets.read_text("assets/minecraft/a.txt").as_deref(), Some("pack"));
        assert_eq!(assets.read_text("assets/minecraft/b.txt").as_deref(), Some("only-jar"));
        assert!(assets.has("assets/minecraft/a.txt"));
        let _ = std::fs::remove_file(&jar);
        let _ = std::fs::remove_file(&pack);
    }
}
