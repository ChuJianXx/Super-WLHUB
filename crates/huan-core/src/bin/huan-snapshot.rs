use huan_core::device::HuanHid;

fn main() {
    match HuanHid::open_best().and_then(|mut link| {
        let snapshot = link.read_snapshot()?;
        println!("{}", serde_json::to_string_pretty(&snapshot).unwrap());
        Ok(())
    }) {
        Ok(()) => {}
        Err(err) => {
            eprintln!("snapshot failed: {err}");
            std::process::exit(1);
        }
    }
}
