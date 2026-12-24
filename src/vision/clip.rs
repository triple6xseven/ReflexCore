//! Local CLIP with an immutable model package and thread-bound CPU encoders.
//! Callers supply admitted pixels and text. This module cannot select media,
//! open a browser, write a cache or authorize an effect.
use crate::local_files::{self as scope, UNSAFE_ATTRIBUTES};
use std::{
    collections::HashMap, fs::File, io::Read, os::windows::fs::MetadataExt, path::Path, rc::Rc,
};
use windows::{
    core::{Interface, HSTRING},
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
    AI::MachineLearning::{
        LearningModel, LearningModelBinding, LearningModelDevice, LearningModelDeviceKind,
        LearningModelSession, LearningModelSessionOptions, TensorFloat, TensorInt64Bit,
    },
};

mod pixels;
pub(crate) use pixels::Pixels;
type Checked<T> = Result<T, &'static str>;
pub(crate) const VERSION: &str = "clip-b32-6b7c523-multilingual-58edf8c-center-rgb-v1-f32";
const MISSING: &str =
    "Subject matching unavailable. Install or repair the verified local image model.";
const RUNTIME: &str = "Windows ML could not evaluate this subject. No match was assumed.";
const UNSUPPORTED: &str = "Use a short description in plain words, up to 48 word pieces.";
const VISION: &str = "vision_model_quantized.onnx";
const TEXT: &str = "model_quint8_avx2.onnx";
const ASSETS: [(&str, u64, &str); 4] = [
    (
        VISION,
        89117001,
        "583fd1110a514667812fee7d684952aaf82a99b959760c8d7dca7e0ab9839299",
    ),
    (
        TEXT,
        135377779,
        "fbc8fbeaa5237d96bd1bf430057c70d34de8334a463e933a5faa305f6caeed9c",
    ),
    (
        "vocab.txt",
        995526,
        "fe0fda7c425b48c516fc8f160d594c8022a0808447475c1a7c6d6479763f310c",
    ),
    (
        "model.safetensors",
        1572984,
        "d12568dc7300970a4d3dbb49068ad16cd89b99840b74b026f8e48071e9414f74",
    ),
];

struct Pin {
    file: File,
    identity: scope::FileIdentity,
}

fn check_file(file: &File, bytes: u64) -> Checked<scope::FileIdentity> {
    let info = file.metadata().map_err(|_| MISSING)?;
    if !info.is_file() || info.len() != bytes || info.file_attributes() & UNSAFE_ATTRIBUTES != 0 {
        return Err(MISSING);
    }
    scope::file_identity(file).map_err(|_| MISSING)
}

pub(crate) struct Package {
    text: Option<Encoder>,
    visual: Option<Encoder>,
    recent: Option<(Vec<i64>, Option<Vec<i64>>, Query)>,
    dir: scope::Directory,
    pins: Vec<Pin>,
    vocab: HashMap<Box<str>, i64>,
    projection: Vec<f32>,
    apartment: Rc<Apartment>,
}

impl Package {
    pub(crate) fn open(check: impl Fn() -> Checked<()>) -> Checked<Self> {
        let home = std::env::var_os("LOCALAPPDATA").ok_or(MISSING)?;
        let path = Path::new(&home)
            .join("ReflexCore")
            .join("Models")
            .join("media-clip-multi-v1");
        let dir = scope::Directory::owned_parent(&path).map_err(|_| MISSING)?;
        dir.check_index_path(UNSAFE_ATTRIBUTES)
            .map_err(|_| MISSING)?;
        let mut pins = Vec::new();
        let mut vocab = String::new();
        let mut projection = Vec::new();
        for (name, bytes, sha) in ASSETS {
            check()?;
            // Keep the exact read handle open. Its sharing denies writes,
            // deletion and replacement until all dependent sessions close.
            let mut reader = scope::open_for_readback(&dir.path.join(name)).map_err(|_| MISSING)?;
            let identity = check_file(&reader, bytes)?;
            scope::verify_sha256(&mut reader, bytes, sha, MISSING, &check)?;
            if name == "vocab.txt" {
                reader.read_to_string(&mut vocab).map_err(|_| MISSING)?;
            } else if name == "model.safetensors" {
                // Exactly the pinned bias-free linear.weight, [512,768] F32.
                // No pickle, generic checkpoint loader or executable config.
                let mut data = Vec::with_capacity(bytes as usize);
                reader.read_to_end(&mut data).map_err(|_| MISSING)?;
                if data.len() != 120 + 512 * 768 * 4 || data[..8] != 112u64.to_le_bytes() {
                    return Err(MISSING);
                }
                projection = data[120..]
                    .chunks_exact(4)
                    .map(|p| f32::from_le_bytes([p[0], p[1], p[2], p[3]]))
                    .collect();
            }
            pins.push(Pin {
                file: reader,
                identity,
            });
        }
        check()?;
        let vocab = vocab
            .lines()
            .enumerate()
            .map(|(i, w)| (Box::<str>::from(w), i as i64))
            .collect();
        check()?;
        // Never cycle the MTA between graphs. The WinRT factory cache may
        // outlive either graph individually. A retired worker exits.
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|_| RUNTIME)?;
        Ok(Self {
            text: None,
            visual: None,
            recent: None,
            dir,
            pins,
            vocab,
            projection,
            apartment: Rc::new(Apartment(std::marker::PhantomData)),
        })
    }

    pub(crate) fn recheck(&self) -> Checked<()> {
        self.dir
            .check_index_path(UNSAFE_ATTRIBUTES)
            .map_err(|_| MISSING)?;
        let current = scope::Directory::owned_parent(&self.dir.path).map_err(|_| MISSING)?;
        current
            .check_index_path(UNSAFE_ATTRIBUTES)
            .map_err(|_| MISSING)?;
        let binding = |dir: &scope::Directory| {
            dir.index_handle()
                .and_then(scope::object_identity)
                .map_err(|_| MISSING)
        };
        if binding(&current)? != binding(&self.dir)? || self.pins.len() != ASSETS.len() {
            return Err(MISSING);
        }
        for ((name, len, _), pin) in ASSETS.into_iter().zip(&self.pins) {
            let at_path =
                scope::open_for_readback(&current.path.join(name)).map_err(|_| MISSING)?;
            if check_file(&pin.file, len)? != pin.identity
                || check_file(&at_path, len)? != pin.identity
            {
                return Err(MISSING);
            }
        }
        Ok(())
    }

    pub(crate) fn queries(
        &mut self,
        include: &str,
        exclude: Option<&str>,
        keep: bool,
        check: impl Fn() -> Checked<()>,
    ) -> Checked<(Query, bool)> {
        let tokens = tokenize(include, &self.vocab)?;
        let exclude = exclude.map(|s| tokenize(s, &self.vocab)).transpose()?;
        if exclude.as_ref() == Some(&tokens) {
            return Err("Use different subjects to include and exclude.");
        }
        check()?;
        if let Some((yes, no, value)) = &self.recent {
            if *yes == tokens && *no == exclude {
                return Ok((value.clone(), true));
            }
        }
        if !keep {
            self.vocab = HashMap::new();
        }
        if self.text.is_none() {
            self.text = Some(Encoder::open(&self.apartment, &self.dir.path.join(TEXT))?);
        }
        check()?;
        let model = self.text.as_ref().ok_or(RUNTIME)?;
        let include = model.text(&tokens, &self.projection)?;
        check()?;
        let negative = exclude
            .as_deref()
            .map(|ids| model.text(ids, &self.projection))
            .transpose()?;
        let query = Query {
            include,
            exclude: negative,
        };
        check()?;
        if keep {
            self.recent = Some((tokens, exclude, query.clone()));
        } else {
            self.text = None;
        }
        Ok((query, false))
    }

    pub(crate) fn release_visual(&mut self) {
        self.visual = None;
    }

    pub(crate) fn release_text(&mut self) {
        self.text = None;
        self.recent = None;
    }

    pub(crate) fn image(
        &mut self,
        pixels: &Pixels,
        check: impl Fn() -> Checked<()>,
    ) -> Checked<Vec<f32>> {
        check()?;
        if self.visual.is_none() {
            self.visual = Some(Encoder::open(&self.apartment, &self.dir.path.join(VISION))?);
        }
        check()?;
        self.visual.as_ref().ok_or(RUNTIME)?.image(&pixels.0)
    }
}

// Cased WordPiece for short, plain descriptions. Never replace unknown
// words with a generic token or silently truncate a longer request.
fn tokenize<K: std::borrow::Borrow<str> + std::hash::Hash + Eq>(
    text: &str,
    vocab: &HashMap<K, i64>,
) -> Checked<Vec<i64>> {
    const MAX_SCALARS: usize = 96;
    if text.trim().is_empty()
        || text.chars().count() > MAX_SCALARS
        || text.chars().any(|c| c.is_control())
    {
        return Err(UNSUPPORTED);
    }
    let mut ids = vec![101];
    // Input is limited to 96 Unicode scalars, at most four UTF-8
    // bytes each. The two-byte prefix is included in this bound.
    let mut scratch = [0u8; 2 + MAX_SCALARS * 4];
    scratch[..2].copy_from_slice(b"##");
    for raw in text.split_whitespace() {
        let mut rest = raw;
        while !rest.is_empty() {
            let mut end = rest
                .find(|c: char| !c.is_alphanumeric())
                .unwrap_or(rest.len());
            if end == 0 {
                end = rest.chars().next().ok_or(UNSUPPORTED)?.len_utf8();
            }
            let mut part = &rest[..end];
            rest = &rest[end..];
            let mut continuation = false;
            while !part.is_empty() {
                // A continuation key differs from the original part only
                // by the two ASCII bytes. Build the full key once, then
                // borrow shorter UTF-8 prefixes directly.
                let (key, prefix_bytes) = if continuation {
                    let end = 2 + part.len();
                    scratch[2..end].copy_from_slice(part.as_bytes());
                    (
                        std::str::from_utf8(&scratch[..end]).map_err(|_| UNSUPPORTED)?,
                        2,
                    )
                } else {
                    (part, 0)
                };
                let (length, id) = part
                    .char_indices()
                    .rev()
                    .find_map(|(i, c)| {
                        let len = i + c.len_utf8();
                        vocab.get(&key[..prefix_bytes + len]).map(|id| (len, *id))
                    })
                    .ok_or(UNSUPPORTED)?;
                if ids.len() > 48 || id <= 103 {
                    return Err(UNSUPPORTED);
                }
                ids.push(id);
                part = &part[length..];
                continuation = true;
            }
        }
    }
    ids.push(102);
    Ok(ids)
}

struct Apartment(std::marker::PhantomData<std::rc::Rc<()>>);
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}

struct Encoder {
    session: LearningModelSession,
    _apartment: Rc<Apartment>,
}

impl Drop for Encoder {
    fn drop(&mut self) {
        let _ = self.session.Close();
    }
}

impl Encoder {
    fn open(apartment: &Rc<Apartment>, path: &Path) -> Checked<Self> {
        let path = HSTRING::from(path.to_str().ok_or(MISSING)?);
        let create = || -> windows::core::Result<LearningModelSession> {
            let model = LearningModel::LoadFromFilePath(&path)?;
            let cpu = LearningModelDevice::Create(LearningModelDeviceKind::Cpu)?;
            let options = LearningModelSessionOptions::new()?;
            options.SetCloseModelOnSessionCreation(true)?;
            LearningModelSession::CreateFromModelOnDeviceWithSessionOptions(&model, &cpu, &options)
        };
        Ok(Self {
            session: create().map_err(|_| RUNTIME)?,
            _apartment: apartment.clone(),
        })
    }

    fn output(
        &self,
        binding: &LearningModelBinding,
        key: &str,
        shape: &[i64],
    ) -> Checked<Vec<f32>> {
        let evaluated = self
            .session
            .Evaluate(binding, &HSTRING::new())
            .map_err(|_| RUNTIME)?;
        let tensor = evaluated
            .Outputs()
            .and_then(|values| values.Lookup(&HSTRING::from(key)))
            .and_then(|value| value.cast::<TensorFloat>())
            .map_err(|_| RUNTIME)?;
        let dims = tensor.Shape().map_err(|_| RUNTIME)?;
        if dims.Size().map_err(|_| RUNTIME)? as usize != shape.len()
            || shape
                .iter()
                .enumerate()
                .any(|(i, n)| dims.GetAt(i as u32).ok() != Some(*n))
        {
            return Err(RUNTIME);
        }
        let mut data = vec![0.0; shape.iter().product::<i64>() as usize];
        let raw = tensor.GetAsVectorView().map_err(|_| RUNTIME)?;
        if raw.Size().map_err(|_| RUNTIME)? as usize != data.len()
            || raw.GetMany(0, &mut data).map_err(|_| RUNTIME)? as usize != data.len()
            || data.iter().any(|x| !x.is_finite())
        {
            return Err(RUNTIME);
        }
        Ok(data)
    }

    fn text(&self, tokens: &[i64], weights: &[f32]) -> Checked<Vec<f32>> {
        let bind = LearningModelBinding::CreateFromSession(&self.session).map_err(|_| RUNTIME)?;
        let n = tokens.len() as i64;
        for (key, tensor) in [
            ("input_ids", tokens),
            ("attention_mask", &vec![1; n as usize][..]),
        ] {
            let input = TensorInt64Bit::CreateFromShapeArrayAndDataArray(&[1, n], tensor)
                .map_err(|_| RUNTIME)?;
            bind.Bind(&HSTRING::from(key), &input)
                .map_err(|_| RUNTIME)?;
        }
        let hidden = self.output(&bind, "last_hidden_state", &[1, n, 768])?;
        let mut mean = [0f32; 768];
        for row in hidden.chunks_exact(768) {
            for (dst, x) in mean.iter_mut().zip(row) {
                *dst += *x / n as f32;
            }
        }
        normalize(
            weights
                .chunks_exact(768)
                .map(|row| dot(row, &mean))
                .collect(),
        )
    }

    fn image(&self, pixels: &[f32]) -> Checked<Vec<f32>> {
        if pixels.len() != 3 * 224 * 224 {
            return Err(RUNTIME);
        }
        let bind = LearningModelBinding::CreateFromSession(&self.session).map_err(|_| RUNTIME)?;
        let input = TensorFloat::CreateFromShapeArrayAndDataArray(&[1, 3, 224, 224], pixels)
            .map_err(|_| RUNTIME)?;
        bind.Bind(&HSTRING::from("pixel_values"), &input)
            .map_err(|_| RUNTIME)?;
        normalize(self.output(&bind, "image_embeds", &[1, 512])?)
    }
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn normalize(mut v: Vec<f32>) -> Checked<Vec<f32>> {
    let norm = dot(&v, &v).sqrt();
    if v.len() != 512 || !norm.is_finite() || norm < 1e-8 {
        return Err(RUNTIME);
    }
    v.iter_mut().for_each(|x| *x /= norm);
    Ok(v)
}

pub(crate) fn unit(v: &[f32]) -> bool {
    v.len() == 512 && (dot(v, v) - 1.).abs() < 0.001
}

#[derive(Clone)]
pub(crate) struct Query {
    include: Vec<f32>,
    exclude: Option<Vec<f32>>,
}

impl Query {
    pub(crate) fn score(&self, image: &[f32]) -> (f32, Option<f32>) {
        let similarity = |text: &[f32]| dot(image, text).clamp(-1., 1.);
        (
            similarity(&self.include),
            self.exclude.as_deref().map(similarity),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Frozen scalar implementation for differential qualification.
    fn reference<K: std::borrow::Borrow<str> + std::hash::Hash + Eq>(
        text: &str,
        vocab: &HashMap<K, i64>,
    ) -> Checked<Vec<i64>> {
        if text.trim().is_empty()
            || text.chars().count() > 96
            || text.chars().any(|c| c.is_control())
        {
            return Err(UNSUPPORTED);
        }
        let mut ids = vec![101];
        for raw in text.split_whitespace() {
            let mut rest = raw;
            while !rest.is_empty() {
                let mut end = rest
                    .find(|c: char| !c.is_alphanumeric())
                    .unwrap_or(rest.len());
                if end == 0 {
                    end = rest.chars().next().ok_or(UNSUPPORTED)?.len_utf8();
                }
                let mut part = &rest[..end];
                rest = &rest[end..];
                let mut prefix = "";
                while !part.is_empty() {
                    let (length, id) = part
                        .char_indices()
                        .rev()
                        .find_map(|(i, c)| {
                            let len = i + c.len_utf8();
                            vocab
                                .get(format!("{prefix}{}", &part[..len]).as_str())
                                .map(|id| (len, *id))
                        })
                        .ok_or(UNSUPPORTED)?;
                    if ids.len() > 48 || id <= 103 {
                        return Err(UNSUPPORTED);
                    }
                    ids.push(id);
                    part = &part[length..];
                    prefix = "##";
                }
            }
        }
        ids.push(102);
        Ok(ids)
    }

    #[test]
    fn wordpiece_borrowed_prefixes_match_scalar_reference() {
        let vocab: HashMap<Box<str>, i64> = [
            ("a", 115),
            ("abc", 103),
            ("ab", 116),
            ("##c", 117),
            ("x", 118),
            ("##x", 119),
            ("##a", 120),
            ("b", 121),
            ("##b", 122),
            ("𐐀", 123),
            ("##𐐀", 124),
            ("лес", 125),
            ("##а", 126),
            ("红", 127),
            ("##色", 128),
            ("!", 129),
            ("?", 130),
            ("-", 131),
            ("é", 132),
            ("##é", 133),
            ("K", 134),
            ("##K", 135),
            ("z", -1),
            ("##bc", 101),
            ("##z", 0),
            ("—", 136),
        ]
        .into_iter()
        .map(|(key, id)| (Box::from(key), id))
        .collect();
        let fixed = [
            String::new(),
            "  ".into(),
            "abc".into(),
            "ab".into(),
            "x".repeat(48),
            "x".repeat(49),
            "x".repeat(96),
            "x".repeat(97),
            "𐐀".repeat(48),
            "𐐀".repeat(49),
            "𐐀".repeat(96),
            "𐐀".repeat(97),
            "a ".repeat(48),
            "a ".repeat(49),
            "a\t x".into(),
            "a\0x".into(),
            "леса!".into(),
            "红色 ? Ké".into(),
            "z".into(),
            "xbc".into(),
            "xz".into(),
            "леса—红色".into(),
        ];
        for text in fixed {
            assert_eq!(
                tokenize(&text, &vocab),
                reference(&text, &vocab),
                "{text:?}"
            );
        }
        assert!(tokenize("abc", &vocab).is_err()); // longest reserved id, not shorter fallback
        assert!(tokenize("xbc", &vocab).is_err()); // reserved continuation
        assert!(tokenize(&"𐐀".repeat(48), &vocab).is_ok());
        assert!(tokenize(&"𐐀".repeat(49), &vocab).is_err());

        let alphabet = [
            'a', 'b', 'c', 'x', 'z', '𐐀', 'л', 'е', 'с', 'а', '红', '色', '!', '?', '-', 'é', 'K',
            ' ', '\u{2003}',
        ];
        let mut seed = 0x49ad3f62_u32;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        let known = ['a', 'b', 'x', '𐐀', 'é', 'K', '!', '?', ' '];
        for chars in [&alphabet[..], &known[..]] {
            for _ in 0..5000 {
                let text: String = (0..next() % 101)
                    .map(|_| chars[next() as usize % chars.len()])
                    .collect();
                assert_eq!(
                    tokenize(&text, &vocab),
                    reference(&text, &vocab),
                    "{text:?}"
                );
            }
        }
    }

    #[test]
    fn tokenizer_rejects_unknown_words_and_truncation() {
        let vocabulary = [
            ("лес", 105),
            ("##а", 106),
            ("!", 107),
            ("л", 109),
            ("a", 115),
        ]
        .into_iter()
        .collect();
        assert_eq!(
            tokenize("леса!", &vocabulary).unwrap(),
            [101, 105, 106, 107, 102]
        );
        assert!(tokenize("лес?", &vocabulary).is_err());
        assert!(tokenize("Лес", &vocabulary).is_err());
        assert!(tokenize(&"a ".repeat(48), &vocabulary).is_ok());
        assert!(tokenize(&"a ".repeat(49), &vocabulary).is_err());
    }

    #[test]
    fn exclusion_is_a_competing_score_and_bad_vectors_are_rejected() {
        let mut basis = vec![0f32; 512];
        assert!(normalize(basis.clone()).is_err());
        basis[0] = 2.;
        let normalized = normalize(basis.clone()).unwrap();
        assert!(unit(&normalized));
        let query = Query {
            include: normalized.clone(),
            exclude: Some(normalized.iter().map(|x| -*x).collect()),
        };
        assert_eq!(query.score(&normalized), (1., Some(-1.)));
        basis.pop();
        assert!(normalize(basis).is_err());
    }
}
