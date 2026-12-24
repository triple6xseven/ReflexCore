use serde::Deserialize;
use serde_json::Value;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Directory {
    schema: u8,
    routes: Vec<Route>,
}

#[derive(Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Route {
    component: String,
    topic: String,
    shard: String,
    keys: Vec<String>,
    #[serde(default)]
    record_ids: Vec<String>,
}

// Schema 2 is the normal committed directory. A successful strict typed
// parse needs no intermediate Value tree. Preserve the old discriminator and
// diagnostic order for legacy, malformed, duplicate or unsupported schemas.
pub fn parse_directory(bytes: &[u8]) -> Result<Option<Directory>> {
    let typed = serde_json::from_slice::<Directory>(bytes);
    if !matches!(&typed, Ok(directory) if directory.schema == 2) {
        let header: Value = serde_json::from_slice(bytes)?;
        if header["schema"] == 1 {
            return Ok(None);
        }
    }
    let directory = typed?;
    if directory.schema != 2 || directory.routes.len() > 512 {
        return Err("Invalid catalogue directory".into());
    }
    Ok(Some(directory))
}


pub fn previous(bytes:&[u8])->Result<Option<Directory>> {
 let header:Value=serde_json::from_slice(bytes)?;
 if header["schema"]==1 {return Ok(None);}
 let directory:Directory=serde_json::from_slice(bytes)?;
 if directory.schema!=2||directory.routes.len()>512{return Err("Invalid catalogue directory".into());}
 Ok(Some(directory))
}

#[cfg(test)] use serde_json::json;
#[cfg(test)]
mod directory_parse_tests {
    use super::*;

    #[test]
    fn typed_directory_keeps_routes_and_legacy_discriminator() {
        let directory = parse_directory(br#"{"schema":2,"routes":[{"component":"universal","topic":"fixture","shard":"fixture","keys":["local"],"record_ids":["fixture-01"]}]}"#)
            .unwrap().unwrap();
        assert_eq!(directory.routes.len(), 1);
        let route = &directory.routes[0];
        assert_eq!((&route.component[..], &route.topic[..], &route.shard[..]),
            ("universal", "fixture", "fixture"));
        assert_eq!(route.keys, ["local"]);
        assert_eq!(route.record_ids, ["fixture-01"]);
        assert!(parse_directory(br#"{"schema":1,"records":[]}"#).unwrap().is_none());
        assert!(parse_directory(br#"{"schema":2,"schema":1,"routes":[]}"#)
            .unwrap().is_none());
        assert!(parse_directory(br#"{"schema":1,"schema":2,"routes":[]}"#).is_err());
    }

    #[test]
    fn malformed_and_oversized_directories_are_not_admitted() {
        for bytes in [
            &br#"{"schema":2,"routes":null}"#[..],
            &br#"{"schema":2,"routes":[],"unknown":1}"#[..],
            &br#"{"schema":2.0,"routes":[]}"#[..],
            &br#"{"schema":3,"routes":[]}"#[..],
        ] {
            assert!(parse_directory(bytes).is_err());
        }
        let route = json!({"component":"universal","topic":"fixture","shard":"fixture","keys":[]});
        let bytes = serde_json::to_vec(&json!({"schema":2,"routes":vec![route;513]})).unwrap();
        assert!(matches!(parse_directory(&bytes), Err(e) if e.to_string() == "Invalid catalogue directory"));
    }
}
