"""Generate host harness from exact production snapshots, excluding Windows lease."""
from pathlib import Path
import sys
d=Path(__file__).resolve().parent
for name,source in (("baseline","before.rs"),("candidate","after.rs")):
    s=(d/source).read_text().replace("pub(crate) mod managed;\n","")
    start=s.index("/// A Windows share-deny handle")
    stop=s.index("async fn bounded",start)
    tests=s[s.index("#[cfg(test)]"):]
    s=s[:start]+s[stop:s.index("#[cfg(test)]")]
    if name=="candidate":
        end=tests.index("    #[test]\n    fn cooperating_lease_refuses_overlap_and_recovers_on_drop()")
        s+=tests[:end]+"}\n"
    s=s.replace("fn identity(raw:","pub(crate) fn identity(raw:")
    # These wrappers replicate the exact one request-parse expression; no extra
    # clone on the measured path and same requested model comparison.
    parse="serde_json::from_str::<Value>(raw)" if name=="baseline" else "Projection::Request.parse(raw)"
    s+=f'''
pub(crate) fn request_model(raw: &str) -> (bool, Option<String>) {{
    match {parse} {{
        Ok(v) => (true, v["model"].as_str().map(str::to_owned)),
        Err(_) => (false, None)
    }}
}}
pub(crate) fn request_eq(raw: &str, model: &str) -> (bool,bool) {{
    match {parse} {{
        Ok(v) => (true, v["model"].as_str()==Some(model)),
        Err(_) => (false,false)
    }}
}}
pub(crate) fn identity_pair(raw: &str, model: &str) -> Option<(String,Option<String>)> {{
    identity(raw,model).map(|m|(m.digest,m.quantization))
}}
'''
    (d/'harness'/'src'/f'{name}.rs').write_text(s)
