#[cfg(test)] mod measure_baseline;
#[cfg(test)] mod measure_candidate;
#[cfg(test)] mod bench {
    use serde_json::{json,Value};
    use std::{time::Instant,hint::black_box};
    #[test] fn paired_serialization_work() {
        let cases:Vec<(&str,Value,usize)>=vec![
          ("50 rows",json!({"query_id":7,"rows":(0..50).map(|i|json!({"id":i,"name":format!("generated-{i}.txt"),"path":format!("C:/fixture/subfolder-{i}/example-file-{i}.txt"),"size_bytes":64})).collect::<Vec<_>>()}),300),
          ("200 long rows",json!({"query_id":7,"rows":(0..200).map(|i|json!({"id":i,"name":format!("generated-{i}.txt"),"path":format!("C:/fixture/{}/file-{i}.txt","x".repeat(2200)),"size_bytes":64})).collect::<Vec<_>>()}),30),
          ("exact cap",Value::String("x".repeat(8*1024*1024-2)),2),
          ("oversize",Value::String("x".repeat(12*1024*1024)),2)];
        for (name,page,reps) in cases {
            let arms:(fn(&Value)->Option<Vec<u8>>,fn(&Value)->Option<Vec<u8>>)=(super::measure_baseline::audit_first,super::measure_candidate::audit_first);
            assert_eq!(arms.0(&page),arms.1(&page));
            let mut raw=[Vec::new(),Vec::new()];
            for pair in 0..13 {
                for arm in [pair%2,1-pair%2] {
                    let f=if arm==0 {arms.0}else{arms.1};
                    let start=Instant::now();
                    for _ in 0..reps { black_box(f(black_box(&page))); }
                    if pair!=0 {raw[arm].push(start.elapsed().as_nanos()/reps as u128);}
                }
            }
            for sample in &mut raw {sample.sort_unstable();}
            println!("{name}: {} -> {} ns (middle two of 12 sorted paired runs)",(raw[0][5]+raw[0][6])/2,(raw[1][5]+raw[1][6])/2);
        }
    }
}
