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

/// Decode exactly the already SHA-verified, read-pinned projection. Avoid a
/// second heap-sized byte copy: only the returned f32 payload is retained.
fn read_projection(reader: &mut impl Read) -> Checked<Vec<f32>> {
    const FLOATS: usize = 512 * 768;
    let mut header = [0u8; 120];
    reader.read_exact(&mut header).map_err(|_| MISSING)?;
    if header[..8] != 112u64.to_le_bytes() {
        return Err(MISSING);
    }
    let mut projection = Vec::with_capacity(FLOATS);
    let mut block = [0u8; 32768];
    let mut left = FLOATS * 4;
    while left != 0 {
        let count = left.min(block.len());
        reader
            .read_exact(&mut block[..count])
            .map_err(|_| MISSING)?;
        projection.extend(
            block[..count]
                .chunks_exact(4)
                .map(|p| f32::from_le_bytes([p[0], p[1], p[2], p[3]])),
        );
        left -= count;
    }
    // Preserve the original read-to-EOF requirement without retaining any
    // extra payload. A transient interrupted read is retried like read_to_end.
    loop {
        match reader.read(&mut [0u8; 1]) {
            Ok(0) => break,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            _ => return Err(MISSING),
        }
    }
    Ok(projection)
}

/// Stream complete UTF-8 lines without retaining the whole pinned vocabulary.
/// A partial line (including a split CRLF or code point) carries across blocks.
/// Preserve str::lines and last-wins vocabulary IDs.
fn read_vocab(reader: &mut impl Read) -> Checked<HashMap<Box<str>, i64>> {
    fn insert(bytes: &[u8], vocab: &mut HashMap<Box<str>, i64>, index: &mut i64) -> Checked<()> {
        for word in std::str::from_utf8(bytes).map_err(|_| MISSING)?.lines() {
            vocab.insert(Box::<str>::from(word), *index);
            *index += 1;
        }
        Ok(())
    }

    let mut vocab = HashMap::new();
    let mut index = 0i64;
    let mut block = [0u8; 32768];
    let mut carry = Vec::new();
    loop {
        let count = match reader.read(&mut block) {
            Ok(0) => break,
            Ok(n) => n,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(MISSING),
        };
        let mut bytes = &block[..count];
        if !carry.is_empty() {
            if let Some(first) = bytes.iter().position(|&b| b == b'\n') {
                carry.extend_from_slice(&bytes[..=first]);
                insert(&carry, &mut vocab, &mut index)?;
                carry.clear();
                bytes = &bytes[first + 1..];
            } else {
                carry.extend_from_slice(bytes);
                continue;
            }
        }
        if let Some(last) = bytes.iter().rposition(|&b| b == b'\n') {
            insert(&bytes[..=last], &mut vocab, &mut index)?;
            bytes = &bytes[last + 1..];
        }
        carry.extend_from_slice(bytes);
    }
    insert(&carry, &mut vocab, &mut index)?;
    Ok(vocab)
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
        let mut vocab_pin = None;
        let mut projection = Vec::new();
        for (name, bytes, sha) in ASSETS {
            check()?;
            // Keep the exact read handle open. Its sharing denies writes,
            // deletion and replacement until all dependent sessions close.
            let mut reader = scope::open_for_readback(&dir.path.join(name)).map_err(|_| MISSING)?;
            let identity = check_file(&reader, bytes)?;
            scope::verify_sha256(&mut reader, bytes, sha, MISSING, &check)?;
            if name == "vocab.txt" {
                vocab_pin = Some(pins.len());
            } else if name == "model.safetensors" {
                // Exactly the pinned bias-free linear.weight, [512,768] F32.
                // No pickle, generic checkpoint loader or executable config.
                projection = read_projection(&mut reader)?;
            }
            pins.push(Pin {
                file: reader,
                identity,
            });
        }
        check()?;
        // The vocabulary handle remains read-pinned and rewound by verification.
        // Parse after all assets are verified and the existing stop check.
        let vocab = read_vocab(&mut pins.get_mut(vocab_pin.ok_or(MISSING)?).ok_or(MISSING)?.file)?;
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
    if text.trim().is_empty() || text.chars().count() > 96 || text.chars().any(|c| c.is_control()) {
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
