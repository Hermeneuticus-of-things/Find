//! Read-only in-process search for a Rust host. Keep one instance per worker.
use crate::catalog::Catalog;
use serde_json::Value;
use std::path::Path;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub struct AnchorSearch(Catalog);
impl AnchorSearch {
    pub fn open(store: &Path) -> Result<Self> {
        if !store.is_absolute() {
            return Err("absolute catalog required".into());
        }
        let catalog = Catalog::open(store)?;
        catalog.catalog_id()?;
        Ok(Self(catalog))
    }
    pub fn suggest(&self, query: &str, limit: usize) -> Result<Value> {
        suggestions(&self.0, query, limit)
    }
    pub fn status(&self) -> Result<(String, u64)> {
        Ok((self.0.catalog_id()?, self.0.generation()?))
    }
}
pub fn suggestions(db: &Catalog, query: &str, limit: usize) -> Result<Value> {
    if !(1..=50).contains(&limit) {
        return Err("invalid limit".into());
    }
    let mut response = db.search("auto", query)?;
    response["hits"]
        .as_array_mut()
        .ok_or("invalid result")?
        .truncate(limit);
    Ok(response)
}
