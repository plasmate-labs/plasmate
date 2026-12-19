use plasmate::som::diff::{diff_soms, render_summary};
use plasmate::som::types::Som;
use std::fs::File;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let old: Som = serde_json::from_reader(File::open("old.json")?)?;
    let new: Som = serde_json::from_reader(File::open("new.json")?)?;
    let diff = diff_soms(&old, &new, false);
    println!("{}", render_summary(&diff.summary));
    Ok(())
}
