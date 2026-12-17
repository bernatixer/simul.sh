//! Match Foundation's ISO 8601 representation on disk. Keep subsecond times
//! in memory for matching Codex launches against millisecond timestamps.
use jiff::Timestamp;
use serde::{Deserialize, Deserializer, Serializer, ser::Error as _};

fn parse<E: serde::de::Error>(text: &str) -> Result<f64, E> {
    text.parse::<Timestamp>()
        .map(|t| t.as_nanosecond() as f64 / 1e9)
        .map_err(E::custom)
}

pub(super) fn deserialize<'de, D: Deserializer<'de>>(reader: D) -> Result<f64, D::Error> {
    parse(&String::deserialize(reader)?)
}

pub(super) fn serialize<S: Serializer>(value: &f64, writer: S) -> Result<S::Ok, S::Error> {
    if !value.is_finite() {
        return Err(S::Error::custom("Invalid session timestamp"));
    }
    let time = Timestamp::from_second(value.floor() as i64).map_err(S::Error::custom)?;
    writer.collect_str(&time)
}

pub(super) mod optional {
    use super::*;

    pub(in crate::model) fn deserialize<'de, D: Deserializer<'de>>(
        reader: D,
    ) -> Result<Option<f64>, D::Error> {
        Option::<String>::deserialize(reader)?
            .as_deref()
            .map(parse)
            .transpose()
    }

    pub(in crate::model) fn serialize<S: Serializer>(
        value: &Option<f64>,
        writer: S,
    ) -> Result<S::Ok, S::Error> {
        match value {
            Some(time) => super::serialize(time, writer),
            None => writer.serialize_none(),
        }
    }
}
