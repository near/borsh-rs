use cfg_aliases::cfg_aliases;

fn main() {
    cfg_aliases! {
        hash_collections: { any(feature = "hashbrown", feature = "std") },
        // Solana SBF programs have `std` but can't have writable statics, so
        // the thread-local nesting counter fails to link or load there.
        recursion_guard: { all(feature = "std", not(target_os = "solana")) },
    }
}
