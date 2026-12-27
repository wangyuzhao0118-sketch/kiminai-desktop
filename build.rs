fn main() {
    println!("cargo:rerun-if-changed=Inline.m");
    println!("cargo:rerun-if-changed=Sound.m");
    println!("cargo:rustc-link-lib=framework=AVFoundation");
    cc::Build::new().file("Sound.m").file("Inline.m").flag("-fobjc-arc").compile("study_inline");
    println!("cargo:rustc-link-lib=framework=WebKit");
    println!("cargo:rustc-link-lib=framework=AppKit");
}
