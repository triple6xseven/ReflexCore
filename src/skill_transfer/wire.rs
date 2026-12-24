//! Bounded decoding for the closed Skill Transfer wire formats. The caller
//! still validates identities, chain semantics and aggregate bounds on the
//! resulting value. This helper never grants authority or truncates input.
use serde::de::{DeserializeSeed, Error, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::{fmt, marker::PhantomData};

/// Refuse at the start of the first over-budget element, before decoding its
/// potentially nested contents. In particular, do not deserialize N+1 and
/// then discard it. Size hints are not a reason to allocate untrusted bytes.
pub(super) fn bounded_seq<'de, D, T>(
    input: D,
    limit: usize,
    error: &'static str,
) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Excess(&'static str);
    impl<'de> DeserializeSeed<'de> for Excess {
        type Value = ();

        fn deserialize<D: Deserializer<'de>>(self, _input: D) -> Result<(), D::Error> {
            Err(D::Error::custom(self.0))
        }
    }

    struct Bounded<T> {
        limit: usize,
        error: &'static str,
        element: PhantomData<T>,
    }
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Bounded<T> {
        type Value = Vec<T>;

        fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(out, "a sequence of at most {} elements", self.limit)
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            if seq.size_hint().is_some_and(|len| len > self.limit) {
                return Err(A::Error::custom(self.error));
            }
            let mut values = Vec::new();
            while values.len() < self.limit {
                match seq.next_element()? {
                    Some(value) => values.push(value),
                    None => return Ok(values),
                }
            }
            // Exactly N elements is valid; the seed is invoked only when
            // another element exists. It always rejects before decoding it.
            if seq.next_element_seed(Excess(self.error))?.is_some() {
                return Err(A::Error::custom(self.error));
            }
            Ok(values)
        }
    }
    input.deserialize_seq(Bounded {
        limit,
        error,
        element: PhantomData,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Deserialize)]
    struct Example {
        #[serde(deserialize_with = "three")]
        items: Vec<u8>,
    }
    fn three<'de, D: Deserializer<'de>>(input: D) -> Result<Vec<u8>, D::Error> {
        bounded_seq(input, 3, "example exceeds element limit")
    }

    #[test]
    fn exact_bound_and_early_excess_are_distinct() {
        for (wire, expected) in [
            (r#"{"items":[]}"#, vec![]),
            (r#"{"items":[1,2,3]}"#, vec![1, 2, 3]),
        ] {
            assert_eq!(serde_json::from_str::<Example>(wire).unwrap().items, expected);
        }
        let error =
            serde_json::from_str::<Example>(r#"{"items":[1,2,3,{"not":"a byte"}]}"#)
                .unwrap_err();
        assert!(error.to_string().contains("example exceeds element limit"));
        assert!(serde_json::from_str::<Example>(r#"{"items":["bad"]}"#).is_err());
        let error =
            serde_json::from_value::<Example>(serde_json::json!({"items":[1,2,3,{}]})).unwrap_err();
        assert!(error.to_string().contains("example exceeds element limit"));
    }
}
