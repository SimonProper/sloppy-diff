//! owner: P0 (C-WP1) — 02 §6 C-R15, C-R16, C-R23
//! JSON on disk in the old app's shapes, atomic writes, timestamps.

use std::path::Path;

use serde::Serialize;

use crate::Result;

/// `JSON.stringify(v, null, '\t')`: tab-indented, no trailing newline.
/// ponytail: serde_json writes integral floats as `1.0` where JS wrote `1`; both read back the same
pub fn to_json_tabs<T: Serialize + ?Sized>(value: &T) -> Result<String> {
    let mut out = Vec::new();
    let mut ser =
        serde_json::Serializer::with_formatter(&mut out, serde_json::ser::PrettyFormatter::with_indent(b"\t"));
    value.serialize(&mut ser)?;
    Ok(String::from_utf8(out).expect("serde_json writes UTF-8"))
}

/// `JSON.stringify(v)`.
pub fn to_json_compact<T: Serialize + ?Sized>(value: &T) -> Result<String> {
    Ok(serde_json::to_string(value)?)
}

/// Guides, worktree scripts, agent settings: a plain `fs::write` of tab JSON (C-R16).
pub async fn write_json_tabs<T: Serialize + ?Sized>(path: &Path, value: &T) -> Result<()> {
    Ok(tokio::fs::write(path, to_json_tabs(value)?).await?)
}

/// Agent sessions: a plain `fs::write` of compact JSON.
pub async fn write_json_compact<T: Serialize + ?Sized>(path: &Path, value: &T) -> Result<()> {
    Ok(tokio::fs::write(path, to_json_compact(value)?).await?)
}

/// C-R16: create the parent dirs, write `temp`, rename it over `path`.
pub async fn atomic_write(path: &Path, bytes: &[u8], temp: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    tokio::fs::write(temp, bytes).await?;
    tokio::fs::rename(temp, path).await?;
    Ok(())
}

/// JS `new Date().toISOString()`.
pub fn now_iso() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

/// Milliseconds since the Unix epoch.
pub fn now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64() * 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_like_json_stringify() {
        let v = serde_json::json!({"version": 1, "threads": [], "a": {"b": [1, "x"]}, "e": {}});
        assert_eq!(
            to_json_tabs(&v).unwrap(),
            "{\n\t\"version\": 1,\n\t\"threads\": [],\n\t\"a\": {\n\t\t\"b\": [\n\t\t\t1,\n\t\t\t\"x\"\n\t\t]\n\t},\n\t\"e\": {}\n}"
        );
        assert_eq!(
            to_json_compact(&v).unwrap(),
            r#"{"version":1,"threads":[],"a":{"b":[1,"x"]},"e":{}}"#
        );
    }

    #[test]
    fn iso_has_millis_and_z() {
        let s = now_iso();
        assert_eq!(s.len(), 24, "{s}");
        assert!(s.ends_with('Z') && s.as_bytes()[19] == b'.');
        assert!(now_ms() > 1.7e12);
    }

    #[tokio::test]
    async fn atomic_write_creates_parents() {
        let dir = std::env::temp_dir().join(format!("sloppy-json-{}", std::process::id()));
        let path = dir.join("a/b/c.json");
        let temp = dir.join("a/b/c.json.1.tmp");
        atomic_write(&path, b"{}", &temp).await.unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{}");
        assert!(!temp.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
