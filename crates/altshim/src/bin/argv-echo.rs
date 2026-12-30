// Test helper: prints argv (minus argv[0]) joined by '|' and exits 7.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    println!("{}", args.join("|"));
    std::process::exit(7);
}
