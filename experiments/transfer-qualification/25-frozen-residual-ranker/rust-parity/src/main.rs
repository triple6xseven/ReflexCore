use portable_model_abi::*;
use std::path::Path;
fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        eprintln!("usage: portable-model-abi PANEL_JSON EXPECTED_SHA256");
        std::process::exit(2);
    }
    match read_bounded(Path::new(&args[0])).and_then(|b| evaluate(&b, &args[1])) {
        Ok(r) => {
            println!("{}", serde_json::to_string_pretty(&r).unwrap());
            if !parity_passed(&r) {
                std::process::exit(1);
            }
        }
        Err(e) => {
            eprintln!("REFUSED: {}", e);
            std::process::exit(2);
        }
    }
}
