use sha2::{Sha256,Digest};
mod pixels {
//! Fixed RGB(A) center crop. The source adapter has already decoded and
//! authorized the byte buffer. This function accepts neither a path nor a URL.
pub(crate) struct Pixels(pub(super) Vec<f32>);

impl Pixels {
    pub(crate) fn center_rgb(width: u32, height: u32, alpha: bool, bytes: &[u8]) -> Option<Self> {
        if width == 0
            || height == 0
            || width > 8192
            || height > 8192
            || width * height > 3840 * 2160
        {
            return None;
        }
        const SIDE: usize = 224;
        const MEAN: [f32; 3] = [0.48145466, 0.4578275, 0.40821073];
        const STD: [f32; 3] = [0.26862954, 0.26130258, 0.27577711];
        let (w, h) = (width as usize, height as usize);
        let stride = 3 + usize::from(alpha);
        if bytes.len() != w * h * stride {
            return None;
        }
        let size = w.min(h);
        let (x0, y0) = ((w - size) / 2, (h - size) / 2);
        let span = |i: usize, base: usize| {
            let start = base + i * size / SIDE;
            start..(base + (i + 1) * size / SIDE).max(start + 1)
        };
        let mut result = vec![0.; 3 * SIDE * SIDE];
        for y in 0..SIDE {
            for x in 0..SIDE {
                let mut sum = [0u64; 3];
                let mut count = 0u64;
                for sy in span(y, y0) {
                    for sx in span(x, x0) {
                        let at = (sy * w + sx) * stride;
                        let p = &bytes[at..at + stride];
                        let a = if alpha { u64::from(p[3]) } else { 255 };
                        for c in 0..3 {
                            sum[c] += u64::from(p[c]) * a + 255 * (255 - a);
                        }
                        count += 1;
                    }
                }
                for c in 0..3 {
                    let f = sum[c] as f32 / (count * 255 * 255) as f32;
                    result[c * SIDE * SIDE + y * SIDE + x] = (f - MEAN[c]) / STD[c];
                }
            }
        }
        Some(Self(result))
    }
}


}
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
    images: Vec<CachedImage>,
}

impl Cache {
    fn empty() -> Self {
        Self {
            version: model::VERSION.to_string(),
            images: Vec::new(),
        }
    }

    fn valid(&self) -> bool {
        self.version == model::VERSION
            && self.images.len() <= MAX_JOBS
            && self.images.iter().enumerate().all(|(i, e)| {
                e.sha256.len() == 64
                    && e.sha256.bytes().all(|b| b.is_ascii_hexdigit())
                    && model::unit(&e.embedding)
                    && !self.images[..i].iter().any(|p| p.sha256 == e.sha256)
            })
    }

    fn reuse(&mut self, digest: &str) -> bool {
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


fn main() {
 let args:Vec<_>=std::env::args().collect();
 let file=std::fs::read(&args[1]).unwrap();
 let digest=format!("{:x}",Sha256::digest(&file));
 let old=std::fs::read(&args[2]).unwrap();
 let new=std::fs::read(&args[3]).unwrap();
 let old=pixels::Pixels::center_rgb(12,8,false,&old).unwrap().0;
 let new=pixels::Pixels::center_rgb(12,8,false,&new).unwrap().0;
 let count=old.iter().zip(&new).filter(|(a,b)|a.to_bits()!=b.to_bits()).count();
 let max=old.iter().zip(&new).map(|(a,b)|(a-b).abs()).fold(0.,f32::max);
 let mut v=vec![0.0;512];v[7]=1.0;
 let old=json!({"version":model::VERSION,"images":[{"sha256":digest,"embedding":v}]});
 let mut cache:Cache=serde_json::from_value(old).unwrap();
 println!("same encoded SHA256={} normalized inputs differ {}/{} float elements; max abs {}",digest,count,new.len(),max);
 println!("baseline current-valid={} baseline reuse={}", cache.valid(),cache.reuse(&digest));
 assert!(count>0);
}
