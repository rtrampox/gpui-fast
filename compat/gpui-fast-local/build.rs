#[path = "../../crates/gpui/build.rs"]
mod upstream;

fn main() {
    upstream::main();
    println!("cargo:rerun-if-changed=../../crates/gpui/build.rs");
}
