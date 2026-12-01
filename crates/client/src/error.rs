//! Why an instance could not be made, as pa-evm's forwarder bindings'
//! `error` module names it. The instance's reads fail with the adapter
//! client's `contract::Error`, as alloy's instance calls fail with alloy's.

use solana_cluster_type::ClusterType;
use solana_rpc_client_api::client_error::Error as ClientError;
use thiserror::Error;

pub type BindingsResult<T> = Result<T, BindingsError>;

#[derive(Error, Debug)]
pub enum BindingsError {
    #[error(
        "The genesis hash returned by the RPC transport is not in the list of known clusters."
    )]
    ChainIdUnknown,
    #[error("The RPC transport returned an error.")]
    RpcTransportError(ClientError),
    #[error(
        "The deployment record of the environment has no SPL token forwarder on the chain \
         '{0:?}'."
    )]
    UnsupportedChain(ClusterType),
}
