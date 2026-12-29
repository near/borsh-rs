//! Local items named `std`, `core`, `borsh` or `__budget` must not clash with the generated
//! bounded decoder.

/// Regression for <https://github.com/near/borsh-rs/issues/11>.
/// Skipped fields cover the `Default` value and the `Default` bound of a skipped generic field.
mod std_and_core {
    mod std {}
    mod core {}

    #[allow(dead_code)]
    #[derive(borsh::BorshDeserializeBounded)]
    struct Named<T, U> {
        x: u64,
        y: alloc::vec::Vec<T>,
        #[borsh(skip)]
        z: U,
    }

    #[allow(dead_code)]
    #[derive(borsh::BorshDeserialize, borsh::BorshDeserializeBounded)]
    #[borsh(use_discriminant = true)]
    #[repr(u8)]
    enum WithFields<T> {
        X {
            f: T,
            #[borsh(skip)]
            g: u8,
        } = 3,
        Y(u8),
        Z = 10,
    }
}

mod shadowed_borsh {
    #[allow(dead_code)]
    mod borsh {}

    mod reexport {
        pub use ::borsh as renamed;
    }

    #[allow(dead_code)]
    #[derive(::borsh::BorshDeserialize, ::borsh::BorshDeserializeBounded)]
    #[borsh(crate = "::borsh")]
    struct Absolute<T> {
        x: T,
        #[borsh(skip)]
        y: u8,
    }

    #[allow(dead_code)]
    #[derive(::borsh::BorshDeserialize, ::borsh::BorshDeserializeBounded)]
    #[borsh(crate = "reexport::renamed")]
    enum Renamed<T> {
        A(T),
        B { x: u8 },
    }
}

/// The generated budget binding must not capture a custom decoder named `__budget`.
mod budget_names {
    #![allow(dead_code)]

    use borsh::io::{Read, Result};
    use borsh::{BorshDeserializeBounded, Budget};

    fn __budget<R: Read>(reader: &mut R, budget: &mut Budget) -> Result<u8> {
        u8::deserialize_bounded_alloc(reader, budget)
    }

    #[derive(borsh::BorshDeserializeBounded)]
    struct WithFunction {
        #[borsh(deserialize_with_bounded = "__budget")]
        x: u8,
    }
}
