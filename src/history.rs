//! Transkriptlar tarixi: har biri alohida JSON fayl.
use crate::transcript::Transcript;
use std::path::PathBuf;

pub fn dir() -> PathBuf {
    let d = crate::tools::data_dir().join("history");
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn save(t: &Transcript) -> Result<(), String> {
    let p = dir().join(format!("{}.json", t.id));
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(t).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
}

pub fn load(id: &str) -> Option<Transcript> {
    let s = std::fs::read(dir().join(format!("{id}.json"))).ok()?;
    serde_json::from_slice(&s).ok()
}

pub fn delete(id: &str) {
    let _ = std::fs::remove_file(dir().join(format!("{id}.json")));
}

#[derive(Clone)]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub created: String,
    pub duration: f32,
    pub engine: String,
    pub preview: String,
    pub search: String,
}

pub fn list() -> Vec<Entry> {
    let mut v = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir()) {
        for e in rd.filter_map(|e| e.ok()) {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "json") {
                if let Ok(b) = std::fs::read(&p) {
                    if let Ok(t) = serde_json::from_slice::<Transcript>(&b) {
                        v.push(entry(&t));
                    }
                }
            }
        }
    }
    v.sort_by(|a, b| b.created.cmp(&a.created));
    v
}

pub fn entry(t: &Transcript) -> Entry {
    let text = t.plain_text();
    Entry {
        id: t.id.clone(),
        title: t.title.clone(),
        created: t.created.clone(),
        duration: t.duration,
        engine: t.engine.clone(),
        preview: text.chars().take(160).collect(),
        search: format!("{} {}", t.title, text).to_lowercase(),
    }
}
