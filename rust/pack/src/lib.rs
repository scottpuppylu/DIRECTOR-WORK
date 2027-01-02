//! What dw-pack does; main.rs has its words.
pub mod git;
pub mod make;
pub mod out;
pub mod ready;

const EDITIONS: &str = include_str!("../data/editions.json");

pub struct Edition {
    pub id: &'static str,
    /// its line of editions.json: it goes into the pack, and dw install reads the platform there
    pub row: serde_json::Value,
}

pub fn edition(name: &str) -> Option<Edition> {
    let id = out::EDITIONS.into_iter().find(|e| *e == name)?;
    let mut row = serde_json::from_str::<serde_json::Value>(EDITIONS).ok()?.get(id)?.clone();
    row.as_object_mut()?.insert("id".into(), id.into());
    Some(Edition { id, row })
}

impl Edition {
    pub fn word(&self, name: &str) -> &str {
        self.row.get(name).and_then(serde_json::Value::as_str).unwrap_or("")
    }
    /// OWNER/NAME, as gh wants it
    pub fn slug(&self) -> Result<&str, String> {
        self.word("repo").strip_prefix("https://github.com/").ok_or_else(|| format!("editions.json: the repository of {} is no address of GitHub", self.id))
    }
}
