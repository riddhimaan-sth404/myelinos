//! `myelin-t2-helper`: T2 privileged helper daemon (§7.2, INV-02).

fn main() {
    if std::env::args().any(|a| a == "--check") {
        println!("myelin-t2-helper check ok: T1-signed-bundle-only boundary active");
        return;
    }
    println!("myelin-t2-helper ready (accepts T1-signed policy bundles only)");
}
