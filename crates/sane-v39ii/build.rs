//! Ajustes de ligação que o SANE espera de um backend.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-cdylib-link-arg=-Wl,-soname,libsane-v39ii.so.1");
    // O SANE descarrega o backend em sane_exit, mas a thread de eventos do nusb
    // continua viva. Sem isto, ela executaria código que já saiu da memória.
    println!("cargo:rustc-cdylib-link-arg=-Wl,-z,nodelete");
}
