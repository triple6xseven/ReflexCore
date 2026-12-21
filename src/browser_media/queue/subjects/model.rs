//! Fixed CPU encoder pair. No runtime download, custom ops or caller paths.
//! The parent and all four original files stay pinned while a model is used.
use super::*;
use windows::{
    core::{Interface, HSTRING},
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
    AI::MachineLearning::{
        LearningModel, LearningModelBinding, LearningModelDevice, LearningModelDeviceKind,
        LearningModelSession, LearningModelSessionOptions, TensorFloat, TensorInt64Bit,
    },
};

pub(super) const VERSION: &str = "clip-b32-6b7c523-multilingual-58edf8c-center-rgb-v1-f32";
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

pub(super) struct Package {
    dir: scope::Directory,
    _pins: Vec<File>,
    vocab: String,
    projection: Vec<f32>,
    apartment: Apartment,
}

impl Package {
    pub(super) fn open(home: &Path, stop: &watch::Receiver<()>) -> Checked<Self> {
        let path = home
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
            active(stop)?;
            let item = dir.path.join(name);
            let pin = scope::open(&item, false, 1).map_err(|_| MISSING)?;
            let info = pin.metadata().map_err(|_| MISSING)?;
            if !info.is_file()
                || info.len() != bytes
                || info.file_attributes() & UNSAFE_ATTRIBUTES != 0
            {
                return Err(MISSING);
            }
            let id = scope::file_identity(&pin).map_err(|_| MISSING)?;
            let file = scope::open_for_readback(&item).map_err(|_| MISSING)?;
            let mut reader = Witness {
                bytes,
                sha256: sha.into(),
            }
            .verify_while(file, id, || active(stop))
            .map_err(|error| if error == CANCEL { CANCEL } else { MISSING })?;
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
            pins.push(pin);
        }
        // One package per rank worker. The windows crate caches agile
        // factories across both loads. Ending the apartment with the text
        // session can unload WinML before the visual factory is reused.
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|_| RUNTIME)?;
        Ok(Self {
            dir,
            _pins: pins,
            vocab,
            projection,
            apartment: Apartment(std::marker::PhantomData),
        })
    }

    pub(super) fn queries(
        &self,
        include: &str,
        exclude: Option<&str>,
        stop: &watch::Receiver<()>,
    ) -> Checked<Query> {
        // Drop the cased vocabulary before loading the text graph.
        let vocab = self
            .vocab
            .lines()
            .enumerate()
            .map(|(i, w)| (w, i as i64))
            .collect::<std::collections::HashMap<_, _>>();
        let tokens = tokenize(include, &vocab)?;
        let exclude = exclude.map(|s| tokenize(s, &vocab)).transpose()?;
        if exclude.as_ref() == Some(&tokens) {
            return Err("Use different subjects to include and exclude.");
        }
        drop(vocab);
        active(stop)?;
        let model = Encoder::open(&self.apartment, &self.dir.path.join(TEXT))?;
        active(stop)?;
        let include = model.text(&tokens, &self.projection)?;
        active(stop)?;
        let exclude = exclude
            .map(|ids| model.text(&ids, &self.projection))
            .transpose()?;
        Ok(Query { include, exclude })
    }

    pub(super) fn visual(&self) -> Checked<Encoder<'_>> {
        Encoder::open(&self.apartment, &self.dir.path.join(VISION))
    }
}

// Cased WordPiece for short, plain descriptions. Never replace unknown
// words with a generic token or silently truncate a longer request.
fn tokenize(text: &str, vocab: &std::collections::HashMap<&str, i64>) -> Checked<Vec<i64>> {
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

pub(super) struct Encoder<'a> {
    session: LearningModelSession,
    _apartment: &'a Apartment,
}

impl Drop for Encoder<'_> {
    fn drop(&mut self) {
        let _ = self.session.Close();
    }
}

impl<'a> Encoder<'a> {
    fn open(apartment: &'a Apartment, path: &Path) -> Checked<Self> {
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
            _apartment: apartment,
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

    pub(super) fn image(&self, pixels: &[f32]) -> Checked<Vec<f32>> {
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

pub(super) fn unit(v: &[f32]) -> bool {
    v.len() == 512 && (dot(v, v) - 1.).abs() < 0.001
}

pub(super) struct Query {
    include: Vec<f32>,
    exclude: Option<Vec<f32>>,
}

impl Query {
    pub(super) fn score(&self, image: &[f32]) -> (f32, Option<f32>) {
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
