//! Client bindings for the AnomaPay SPL Token Forwarder. Its id, accounts,
//! events, constants, errors and instruction accounts and arguments are
//! generated from its IDLs ([`generated`]); the rest is what the IDLs do not
//! describe: the instruction builders over the generated code with the PDAs
//! they derive, the CPI segments a settlement passes the forwarder, its wire
//! formats (the wrap authorization message, the wrap, unwrap and migrate
//! inputs), and the emergency-migrating build's `VulnerableLogicRefs`
//! account. The emergency-migrating build's instructions are in
//! [`emergency_migrating`]. The deployment record is [`addresses`], and the
//! program at an address, with its reads and builders, is [`contract`], as
//! anomapay-erc20-forwarder's bindings name them, with its errors
//! ([`error`]). The adapter's own bindings are anoma-pa-solana-bindings's; its
//! `decode_cpi_event` reads the generated events.

pub mod accounts;
pub mod constants;
pub mod generated;
pub mod input;
pub mod wrap_message;

#[cfg(feature = "solana")]
pub mod addresses;
#[cfg(feature = "rpc")]
pub mod contract;
#[cfg(feature = "solana")]
pub mod emergency_migrating;
#[cfg(feature = "rpc")]
pub mod error;
#[cfg(feature = "solana")]
pub mod forwarder;
#[cfg(feature = "solana")]
pub mod pda;
#[cfg(feature = "solana")]
pub mod settlement;
#[cfg(feature = "rpc")]
pub mod submitter;

/// The vendored IDLs, which the unit tests of the instruction builders and
/// the PDA helpers check them against.
#[cfg(all(test, feature = "solana"))]
mod idl {
    pub(crate) fn idl() -> serde_json::Value {
        serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/idls/spl_token_forwarder.json"
        )))
        .unwrap()
    }

    /// The emergency-migrating build's IDL.
    pub(crate) fn emergency_migrating_idl() -> serde_json::Value {
        serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/idls/emergency_migrating_spl_token_forwarder.json"
        )))
        .unwrap()
    }
}
