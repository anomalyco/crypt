//! A draft as it travels: the stored form (inbox_mail::Draft's own serde, which leaves out where
//! it is saved) with `server` and `other_version` beside its fields.
use inbox_mail::{Draft, DraftServer};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Serialize)]
struct Sent<'a> {
    server: &'a DraftServer,
    other_version: &'a Option<String>,
    #[serde(flatten)]
    draft: &'a Draft,
}
#[derive(Deserialize)]
struct Read {
    #[serde(default)]
    server: DraftServer,
    #[serde(default)]
    other_version: Option<String>,
    #[serde(flatten)]
    draft: Draft,
}
pub fn serialize<S: Serializer>(v: &Draft, s: S) -> Result<S::Ok, S::Error> {
    Sent { server: &v.server, other_version: &v.other_version, draft: v }.serialize(s)
}
pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Draft, D::Error> {
    let r = Read::deserialize(d)?;
    Ok(Draft { server: r.server, other_version: r.other_version, ..r.draft })
}
