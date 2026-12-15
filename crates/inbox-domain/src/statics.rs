//! `&'static str` fields read from another process (serde): each distinct text is kept once for
//! the life of the process. Bounded, whatever is sent: at most 4,096 texts of at most 128 bytes (a
//! longer one is cut at a character), then one fixed text.
use serde::{Deserialize, Deserializer, Serializer};
use std::collections::BTreeSet;
use std::sync::Mutex;

/// The same type by a name of its own: serde's derive borrows a field written `&'static str` from
/// its input, whatever reads it.
pub type Text = &'static str;

const MOST: usize = 4096;
const LONGEST: usize = 128;
static KEPT: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());

/// The kept text equal to `v`.
pub fn keep(v: &str) -> &'static str {
    let mut end = v.len().min(LONGEST);
    while !v.is_char_boundary(end) {
        end -= 1;
    }
    let v = &v[..end];
    let mut kept = KEPT.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(k) = kept.get(v) {
        return k;
    }
    if kept.len() >= MOST {
        return "(too many distinct texts to keep)";
    }
    let k: &'static str = Box::leak(v.to_owned().into_boxed_str());
    kept.insert(k);
    k
}
pub fn serialize<S: Serializer>(v: &str, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(v)
}
pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<&'static str, D::Error> {
    Ok(keep(&String::deserialize(d)?))
}
/// The same for a text there may be none of.
pub mod opt {
    use super::*;
    pub fn serialize<S: Serializer>(v: &Option<&'static str>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some(v) => s.serialize_some(v),
            None => s.serialize_none(),
        }
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<&'static str>, D::Error> {
        Ok(Option::<String>::deserialize(d)?.map(|v| keep(&v)))
    }
}
/// The same for a list of texts.
pub mod vec {
    use super::*;
    pub fn serialize<S: Serializer>(v: &[&'static str], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(v)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<&'static str>, D::Error> {
        Ok(Vec::<String>::deserialize(d)?.iter().map(|v| keep(v)).collect())
    }
}
