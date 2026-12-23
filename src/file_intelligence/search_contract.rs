//! Search request wire types and limits shared by SQLite and FIDX.
//! Snapshot selection, query execution and response publication belong to each backend.
use serde::Deserialize;

pub(super) const MAX_PAGE: u32 = 200;
const MAX_OFFSET: u32 = 1_000_000;

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Search {
    pub(super) scope: i64,
    pub(super) name: Option<String>,
    pub(super) exact: Option<bool>,
    pub(super) extension: Option<String>,
    pub(super) kind: Option<String>,
    pub(super) path: Option<String>,
    pub(super) min_bytes: Option<i64>,
    pub(super) max_bytes: Option<i64>,
    pub(super) created_after_ms: Option<i64>,
    pub(super) created_before_ms: Option<i64>,
    pub(super) modified_after_ms: Option<i64>,
    pub(super) modified_before_ms: Option<i64>,
    pub(super) sort: Option<String>,
    pub(super) descending: Option<bool>,
    pub(super) offset: Option<u32>,
    pub(super) limit: Option<u32>,
    pub(super) generation: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SearchPreview {
    pub(super) query_id: i64,
    pub(super) query: Search,
}

impl SearchPreview {
    // One-shot SQLite searches can omit generation; streaming searches may not.
    pub(super) fn pinned_generation(&self) -> Result<i64, &'static str> {
        if self.query_id <= 0 {
            return Err("Expected a positive search query identity");
        }
        self.query
            .generation
            .filter(|&generation| generation > 0)
            .ok_or("Expected the indexed snapshot generation")
    }
}

impl Search {
    pub(super) fn page(&self) -> Result<(u32, u32), &'static str> {
        let offset = self.offset.unwrap_or(0);
        let limit = self.limit.unwrap_or(50);
        if limit == 0 || limit > MAX_PAGE || offset > MAX_OFFSET {
            return Err("Result page is outside the supported range");
        }
        Ok((offset, limit))
    }

    pub(super) fn validate_text(&self) -> Result<(), &'static str> {
        for (text, maximum) in [
            (&self.name, 512),
            (&self.extension, 128),
            (&self.path, 2_048),
        ] {
            if text
                .as_ref()
                .is_some_and(|s| s.len() > maximum || s.contains('\0'))
            {
                return Err("Search text exceeds the supported range");
            }
        }
        Ok(())
    }

    pub(super) fn validate_ranges(&self) -> Result<(), &'static str> {
        if self.min_bytes.is_some_and(|v| v < 0)
            || self.max_bytes.is_some_and(|v| v < 0)
            || [
                (self.min_bytes, self.max_bytes),
                (self.created_after_ms, self.created_before_ms),
                (self.modified_after_ms, self.modified_before_ms),
            ]
            .into_iter()
            .any(|(low, high)| matches!((low, high), (Some(a), Some(b)) if a > b))
        {
            return Err("Invalid search range");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{from_value, json};

    #[test]
    fn one_shot_and_pinned_preview_keep_distinct_requirements() {
        let plain: Search = from_value(json!({"scope":4})).unwrap();
        assert_eq!(plain.generation, None);
        assert_eq!(plain.page(), Ok((0, 50)));
        for (request, expected) in [
            (
                json!({"query_id":0,"query":{"scope":4}}),
                Err("Expected a positive search query identity"),
            ),
            (
                json!({"query_id":7,"query":{"scope":4}}),
                Err("Expected the indexed snapshot generation"),
            ),
            (
                json!({"query_id":7,"query":{"scope":4,"generation":0}}),
                Err("Expected the indexed snapshot generation"),
            ),
            (
                json!({"query_id":7,"query":{"scope":4,"generation":3}}),
                Ok(3),
            ),
        ] {
            assert_eq!(
                from_value::<SearchPreview>(request)
                    .unwrap()
                    .pinned_generation(),
                expected
            );
        }
        assert!(from_value::<Search>(json!({"scope":4,"extra":true})).is_err());
        assert!(from_value::<SearchPreview>(
            json!({"query_id":7,"extra":true,"query":{"scope":4}})
        )
        .is_err());
    }

    #[test]
    fn page_limits_and_text_budgets_are_inclusive_byte_bounds() {
        let mut query = Search {
            offset: Some(1_000_000),
            limit: Some(200),
            ..Default::default()
        };
        assert_eq!(query.page(), Ok((1_000_000, 200)));
        for (offset, limit) in [(1_000_001, 50), (0, 201), (0, 0)] {
            query.offset = Some(offset);
            query.limit = Some(limit);
            assert_eq!(
                query.page(),
                Err("Result page is outside the supported range")
            );
        }
        for (field, chars) in [("name", 256), ("extension", 64), ("path", 1024)] {
            let mut raw = json!({"scope":1});
            let boundary = "é".repeat(chars);
            for (text, valid) in [
                (boundary.clone(), true),
                (boundary + "a", false),
                ("A\0B".into(), false),
            ] {
                raw[field] = json!(text);
                assert_eq!(
                    from_value::<Search>(raw.clone())
                        .unwrap()
                        .validate_text()
                        .is_ok(),
                    valid
                );
            }
        }
    }

    #[test]
    fn size_and_date_ranges_do_not_discard_pre_epoch_timestamps() {
        for (bounds, valid) in [
            (json!({"min_bytes":0,"max_bytes":0}), true),
            (
                json!({"created_before_ms":-10,"modified_after_ms":-30}),
                true,
            ),
            (json!({"min_bytes":-1}), false),
            (json!({"max_bytes":-1}), false),
            (json!({"min_bytes":20,"max_bytes":19}), false),
            (json!({"created_after_ms":0,"created_before_ms":-1}), false),
            (
                json!({"modified_after_ms":0,"modified_before_ms":-1}),
                false,
            ),
        ] {
            let mut query = bounds;
            query["scope"] = 1.into();
            assert_eq!(
                from_value::<Search>(query)
                    .unwrap()
                    .validate_ranges()
                    .is_ok(),
                valid
            );
        }
    }
}
