//! `craneye-cad-mcp`: the program a coding agent starts to work in Craneye CAD.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(craneye_cad_mcp::run(&args));
}
