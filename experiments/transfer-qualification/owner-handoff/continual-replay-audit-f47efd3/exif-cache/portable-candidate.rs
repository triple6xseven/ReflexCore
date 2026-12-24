use serde::{Deserialize,Serialize};
use serde_json::json;
const MAX_JOBS: usize=50;
mod model {
pub(crate) const VERSION: &str = "clip-b32-6b7c523-multilingual-58edf8c-center-rgb-v1-f32";
fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

pub(crate) fn unit(v: &[f32]) -> bool {
    v.len() == 512 && (dot(v, v) - 1.).abs() < 0.001
}
}
const PREPROCESSING_EPOCH:u8=1;
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct CachedImage {
    sha256: String,
    embedding: Vec<f32>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Cache {
    version: String,
    #[serde(default)]
    preprocessing_epoch: u8,
    images: Vec<CachedImage>,
}

impl Cache {
    fn empty() -> Self {
        Self {
            version: model::VERSION.to_string(),
            preprocessing_epoch: PREPROCESSING_EPOCH,
            images: Vec::new(),
        }
    }

    fn valid(&self) -> bool {
        self.preprocessing_epoch == PREPROCESSING_EPOCH && self.known()
    }

    fn known(&self) -> bool {
        self.version == model::VERSION
            && matches!(self.preprocessing_epoch, 0 | PREPROCESSING_EPOCH)
            && self.images.len() <= MAX_JOBS
            && self.images.iter().enumerate().all(|(i, e)| {
                e.sha256.len() == 64
                    && e.sha256.bytes().all(|b| b.is_ascii_hexdigit())
                    && model::unit(&e.embedding)
                    && !self.images[..i].iter().any(|p| p.sha256 == e.sha256)
            })
    }

    // Distinguish a missing cache, a recognized old one and an unknown or
    // malformed file. Old vectors cannot supply evidence for new pixels.
    // Replace a recognized old cache only after fresh encoding is successful.
    fn resume(previous: Option<Option<Self>>) -> (Self, bool, bool) {
        let previous = previous.filter(|value| value.as_ref().is_none_or(Self::known));
        let can_save = previous.is_some();
        let replacing = matches!(previous, Some(Some(_)));
        let cache = previous.flatten().filter(Self::valid).unwrap_or_else(Self::empty);
        (cache, can_save, replacing)
    }

    fn reuse(&mut self, digest: &str) -> bool {
        if self.preprocessing_epoch != PREPROCESSING_EPOCH {
            return false;
        }
        let Some(position) = self.images.iter().position(|r| r.sha256 == digest) else {
            return false;
        };
        // Move a hit to the back so filling a full cache cannot evict
        // a digest still in use by this bounded group.
        self.images[position..].rotate_left(1);
        true
    }

    fn insert(&mut self, digest: &str, embedding: Vec<f32>) {
        if self.images.len() >= MAX_JOBS {
            self.images.remove(0);
        }
        self.images.push(CachedImage {
            sha256: digest.to_string(),
            embedding,
        });
    }
}

    #[test]
    fn cache_scopes_normalized_vectors_and_retains_recent_duplicates() {
        let unit = || {
            let mut v = vec![0.; 512];
            v[10] = 1.;
            v
        };
        let mut c = Cache::empty();
        for i in 0..MAX_JOBS {
            c.insert(&format!("{i:064x}"), unit());
        }
        let first = "0".repeat(64);
        assert!(c.reuse(&first));
        c.insert(&"a".repeat(64), unit());
        assert!(c.reuse(&first));
        assert!(!c.reuse(&format!("{:064x}", 1)));
        assert!(c.valid());
        assert_eq!(c.images.len(), MAX_JOBS);
        c.version.push('x');
        assert!(!c.valid());
        c.version.pop();
        c.images[0].embedding[3] = f32::NAN;
        assert!(!c.valid());
        c.images[0].embedding = unit();
        c.images[0].sha256 = first;
        assert!(!c.valid());
    }
    #[test]
    fn pre_orientation_vectors_do_not_survive_the_preprocessing_change() {
        let digest = "a".repeat(64);
        let mut vector = vec![0.0; 512];
        vector[7] = 1.0;
        // Exact old persisted shape: known model, no preprocessing epoch.
        let old = json!({"version":model::VERSION,"images":[{"sha256":digest,"embedding":vector}]});
        let mut legacy: Cache = serde_json::from_value(old).unwrap();
        assert!(!legacy.valid());
        assert!(!legacy.reuse(&digest));
    }

    #[test]
    fn cache_migration_preserves_only_known_replacement_authority() {
        let digest = "a".repeat(64);
        let mut vector = vec![0.0; 512];
        vector[7] = 1.0;
        let old = json!({"version":model::VERSION,"images":[{"sha256":digest,"embedding":vector}]});
        let legacy: Cache = serde_json::from_value(old.clone()).unwrap();
        assert!(legacy.known());
        let (mut cache, can_save, replacing) = Cache::resume(Some(Some(legacy)));
        assert!(can_save && replacing);
        assert!(cache.valid() && cache.images.is_empty());
        assert!(!cache.reuse(&digest));
        cache.insert(&digest, vector);
        assert!(cache.reuse(&digest));
        let current = serde_json::to_value(&cache).unwrap();
        assert_eq!(current["preprocessing_epoch"], PREPROCESSING_EPOCH);
        let (mut cache, can_save, replacing) =
            Cache::resume(Some(Some(serde_json::from_value(current).unwrap())));
        assert!(can_save && replacing && cache.valid() && cache.reuse(&digest));

        let mut unknown = old.clone();
        unknown["preprocessing_epoch"] = json!(PREPROCESSING_EPOCH + 1);
        let mut damaged = old;
        damaged["images"][0]["embedding"] = json!([1.0]);
        for value in [unknown, damaged] {
            let cache = serde_json::from_value(value).unwrap();
            let (mut cache, can_save, replacing) = Cache::resume(Some(Some(cache)));
            assert!(!can_save && !replacing && !cache.reuse(&digest));
        }
        let (_, can_save, replacing) = Cache::resume(Some(None));
        assert!(can_save && !replacing);
        let (_, can_save, replacing) = Cache::resume(None);
        assert!(!can_save && !replacing);
    }
