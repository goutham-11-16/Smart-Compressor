fn main() -> wry::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).map(String::as_str).unwrap_or("login");
    smartcompress_browser::run(mode)
}
