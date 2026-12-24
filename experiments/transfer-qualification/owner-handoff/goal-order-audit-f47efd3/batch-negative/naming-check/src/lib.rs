mod batch {
    use serde::{Deserialize, Serialize};
    type Checked<T> = Result<T, &'static str>;
    #[path = "validators.rs"]
    mod local;
    mod naming;
    #[cfg(test)]
    mod qualification {
        use super::*;
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Request {
            #[serde(default, deserialize_with="naming::requested")]
            naming: Option<naming::Template>,
        }
        fn render(pattern:&str, position:u8, stem:&str) -> Checked<String> {
            let req:Request=serde_json::from_value(serde_json::json!({
                "naming":{"pattern":pattern,"position":position}
            })).unwrap();
            req.naming.unwrap().render(stem,4096,2160)
        }

        #[test]
        fn omitted_naming_is_not_explicit_null_and_shape_is_closed() {
            assert!(serde_json::from_str::<Request>("{}").unwrap().naming.is_none());
            for raw in [
                r#"{"naming":null}"#,
                r#"{"naming":{"pattern":"a","position":1,"extra":true}}"#,
                r#"{"naming":{"pattern":"a"}}"#,
                r#"{"naming":{"pattern":"a","position":1.0}}"#,
                r#"{"naming":{"pattern":"a","position":1,"position":2}}"#,
                r#"{"naming":{"pattern":"a","position":256}}"#,
            ] {
                assert!(serde_json::from_str::<Request>(raw).is_err(),"{raw}");
            }
        }

        #[test]
        fn exact_utf16_limits_after_expansion_including_astral_scalars() {
            for stem in ["🎞".repeat(125)+"x","x".repeat(251)] {
                let out=render("{name}",1,&stem).unwrap();
                assert_eq!(out.encode_utf16().count(),255);
                assert_eq!(out,format!("{stem}.png"));
            }
            for stem in ["🎞".repeat(126),"x".repeat(252),"x".repeat(255)] {
                assert!(render("{name}",1,&stem).is_err());
            }
            assert!(render(&"🎞".repeat(64),1,"ok").is_ok());
            assert!(render(&"🎞".repeat(65),1,"ok").is_err());
            // Expansion, not just template length, enforces final bound.
            assert!(render("{name}{name}",1,&"a".repeat(126)).is_err());
        }

        #[test]
        fn dynamically_inserted_leaf_cannot_escape_or_alias_reserved_device() {
            for stem in ["","..",".","a.","a ","a/b",r"a\b","a:b","CON","com¹",
                         "LPT³","NUL.backup","COM1.log","CLOCK$","a\0b","a\nb","a\x7fb"] {
                assert!(render("{name}",1,stem).is_err(),"{stem:?}");
            }
            assert!(render("{name}.{n}",1,"COM1").is_err());
            assert!(render("{name}.{n}",1,"NUL").is_err());
            assert_eq!(render("owned-{name}",1,"literal{width}}{unknown").unwrap(),
                       "owned-literal{width}}{unknown.png");
        }

        #[test]
        fn literal_1560_independent_literal_concatenations_match_exact_expected_leaf() {
            let parts=[("α","α"),("{name}","s{n}{unknown}"),
                       ("{n}","01"),("{width}","4096"),("{height}","2160")];
            for pos in [1,16] {
                for len in 1..=4 {
                    for mut ordinal in 0..5usize.pow(len) {
                        let(mut pat,mut expected)=(String::new(),String::new());
                        for _ in 0..len {
                            let (fragment,value)=parts[ordinal%5];
                            ordinal/=5;
                            pat.push_str(fragment);
                            expected.push_str(if fragment=="{n}"&&pos==16{"16"}else{value});
                        }
                        expected.push_str(".png");
                        assert_eq!(render(&pat,pos,"s{n}{unknown}").unwrap(),expected);
                    }
                }
            }
        }
    }
}
