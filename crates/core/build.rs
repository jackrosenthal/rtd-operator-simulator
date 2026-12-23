fn main() {
    // Embedding tracks changes to known files, but not new files.
    println!("cargo::rerun-if-changed=../../assets");
}
