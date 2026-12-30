//! Prints what keeps this Mac awake and which commands Yoake suggests.
//!
//! Run it with `cargo run --release -p yoake_macos --example report`.

use std::time::Instant;

fn main() {
    println!("Requests to stay awake");
    for explanation in yoake_core::explain(&yoake_macos::assertions(), 0) {
        println!(
            "  {:?} {} ({}): {}",
            explanation.kind, explanation.owner, explanation.process, explanation.reason
        );
    }

    let start = Instant::now();
    let processes = yoake_macos::processes();
    let first = start.elapsed();
    let start = Instant::now();
    yoake_macos::processes();
    let second = start.elapsed();
    println!(
        "\nCommands ({} processes in {first:.1?}, again in {second:.1?})",
        processes.len()
    );
    for process in yoake_core::suggestions(&processes) {
        println!("  {} ({})", process.title(), process.id.number);
    }

    println!("\n{:?}", yoake_macos::power());
    println!("{:?}", yoake_macos::sleep_timers());
    println!("External displays: {}", yoake_macos::external_displays());
}
