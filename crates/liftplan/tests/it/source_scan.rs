//! The lift-plan crate never computes with a figure: it never reads a figure's `value` and never
//! turns any text into a number. A source scan, so a later change that starts doing either fails
//! here before review.

use std::path::{Path, PathBuf};

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            sources(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// `.value` used as a field (not `.values()`, not `.value_of…`).
fn reads_value_field(line: &str) -> bool {
    line.match_indices(".value").any(|(i, m)| !line[i + m.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '('))
}

#[test]
fn no_load_arithmetic_in_liftplan() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&src, &mut files);
    assert!(files.len() >= 4, "found the sources");
    let forbidden = ["parse::<f64>", "parse::<f32>", "f64::from_str", "f32::from_str", "FromStr", ".parse()"];
    for f in &files {
        let text = std::fs::read_to_string(f).unwrap_or_default();
        for (n, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or_default();
            for bad in forbidden {
                assert!(!code.contains(bad), "{}:{}: `{bad}` turns text into a number: {line}", f.display(), n + 1);
            }
            assert!(!reads_value_field(code), "{}:{}: reads a figure's value: {line}", f.display(), n + 1);
        }
    }
}
