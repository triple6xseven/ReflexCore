fn main() {
    println!(
        "{}",
        serde_json::to_string_pretty(&portable_adapter_contract::panel()).unwrap()
    );
}
