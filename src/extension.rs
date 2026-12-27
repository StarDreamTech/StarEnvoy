use anyhow::{Context, Result};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

// Keep Chrome's unpacked path stable across Homebrew replacements and NSIS upgrades.
// Publish the manifest last so Chrome only sees the new version after its files exist.
const FILES: &[(&str, &[u8])] = &[
    ("worker.js", include_bytes!("../extension/worker.js")),
    ("popup.html", include_bytes!("../extension/popup.html")),
    ("popup.css", include_bytes!("../extension/popup.css")),
    ("popup.js", include_bytes!("../extension/popup.js")),
    ("page.js", include_bytes!("page.js")),
    ("yupao.js", include_bytes!("yupao.js")),
    ("icon.png", include_bytes!("../assets/logo.png")),
    (
        "manifest.json",
        include_bytes!("../extension/manifest.json"),
    ),
];

pub fn prepare(root: &Path) -> Result<PathBuf> {
    let dir = root.join("StarEnvoy-Extension");
    fs::create_dir_all(&dir).context("无法创建星使扩展目录")?;
    for &(name, bytes) in FILES {
        let path = dir.join(name);
        if fs::read(&path).is_ok_and(|data| data == bytes) {
            continue;
        }
        let mut file = NamedTempFile::new_in(&dir)?;
        file.write_all(bytes)?;
        file.persist(&path)
            .with_context(|| format!("无法更新扩展文件 {name}"))?;
    }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installation_and_upgrade_keep_the_same_complete_chrome_folder() {
        let root = tempfile::tempdir().unwrap();
        let dir = prepare(root.path()).unwrap();
        let manifest = dir.join("manifest.json");
        let current: serde_json::Value =
            serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
        assert_eq!(current["version"], env!("CARGO_PKG_VERSION"));
        for entry in [
            &current["background"]["service_worker"],
            &current["action"]["default_popup"],
            &current["icons"]["128"],
        ] {
            assert!(dir.join(entry.as_str().unwrap()).is_file());
        }
        fs::write(&manifest, "{}").unwrap();
        fs::remove_file(dir.join("page.js")).unwrap();
        fs::write(dir.join("popup.js"), "old").unwrap();
        assert_eq!(dir, prepare(root.path()).unwrap());
        for &(name, bytes) in FILES {
            assert_eq!(fs::read(dir.join(name)).unwrap(), bytes);
        }
    }
}
