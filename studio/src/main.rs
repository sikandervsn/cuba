//! Cuba Studio. With arguments it runs headless commands (`rect 0 0 40 20 extrude 10 stl out.stl`);
//! without, it opens the window.

mod model;
#[cfg(feature = "gui")]
mod gui;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        #[cfg(feature = "gui")]
        {
            if let Err(e) = gui::run() {
                eprintln!("cuba-studio: {e}");
                std::process::exit(1);
            }
            return;
        }
        #[cfg(not(feature = "gui"))]
        {
            eprintln!("usage: cuba-studio rect X0 Y0 X1 Y1 extrude D stl OUT.stl");
            std::process::exit(2);
        }
    }
    let mut doc = model::Doc::default();
    let cmds = match model::parse(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("cuba-studio: {e}");
            std::process::exit(2);
        }
    };
    for c in cmds {
        if let Err(e) = doc.run(c) {
            eprintln!("cuba-studio: {e}");
            std::process::exit(1);
        }
        println!("{}", doc.status);
    }
}
