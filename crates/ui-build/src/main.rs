//! `cargo run -p neutron-ui-build -- <folder> [features]`: the window, built into the folder.

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(web) = args.next() else {
        eprintln!("usage: neutron-ui-build <folder> [features of crates/ui]");
        std::process::exit(2);
    };
    if let Err(error) = neutron_ui_build::build(std::path::Path::new(&web), &args.next().unwrap_or_default()) {
        eprintln!("{error}");
        std::process::exit(1);
    }
    println!("{web}");
}
