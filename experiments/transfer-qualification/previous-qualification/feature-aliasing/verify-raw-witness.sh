#!/usr/bin/env bash
# Audit-only source derivation, never modify the original P0 snapshot.
set -euo pipefail
root="$(cd "$(dirname "$0")" && pwd)"
generated="$(mktemp -d)"
trap 'rm -rf -- "$generated"' EXIT
cp "$root/Cargo.toml" "$root/Cargo.lock" "$generated/"
cp -a "$root/src" "$generated/"
# This transient unit test has access to the frozen synthetic simulator's
# private plan descriptors. It verifies source arithmetic and does not change
# plan execution, the frozen holdout, features, fit, selection or outcomes.
cat >> "$generated/src/transfer_lab/fixtures.rs" <<'RS'
#[cfg(test)]
mod aliasing_raw_witness {
    use super::*;
    #[test]
    fn exact_private_synthetic_descriptor_arithmetic() {
        let c=cases(Panel::TargetAdapt).into_iter().find(|c|c.observation.id==12884901891).unwrap();
        let Environment::Target(ref e)=c.environment else{panic!("wrong fixture")};
        let raw=|id:usize|{
            let p=&e.plans[id];
            e.pending*(p.stage_cost+1)+p.setup+e.reconnect_delay
        };
        let observed=|id:u8| c.observation.candidates.iter().find(|x|x.id==id).unwrap();
        assert_eq!(e.pending,17);
        assert!(observed(0).legal && observed(1).legal);
        assert_eq!((e.reconnect_delay,e.plans[0].setup,e.plans[1].setup),(1,1,1));
        assert_eq!((e.plans[0].stage_cost,e.plans[1].stage_cost),(3,2));
        assert_eq!((raw(0),raw(1),RESOURCE),(70,53,48));
        assert_eq!(observed(0).features[5],fraction(raw(0),RESOURCE));
        assert_eq!(observed(1).features[5],fraction(raw(1),RESOURCE));
        assert_eq!(observed(0).features,observed(1).features);
        println!("verified raw pre-action estimates: ID0={} ID1={} budget={}",raw(0),raw(1),RESOURCE);
    }
}
RS
cd "$generated"
cargo test --release --locked --offline aliasing_raw_witness::exact_private_synthetic_descriptor_arithmetic -- --nocapture
