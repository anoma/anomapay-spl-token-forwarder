//! A submitter that tampers with what the forwarder's client supplies.

use std::sync::Arc;

use anoma_pa_solana_bindings::external_call::SolanaExternalCall;
use anoma_pa_solana_bindings::forwarders::{CallAccountsFuture, Forwarder};
use anoma_pa_solana_bindings::settlement::CallAccounts;
use anomapay_spl_token_forwarder_bindings::submitter::SplTokenForwarderCalls;
use solana_rpc_client::nonblocking::rpc_client::RpcClient;

/// A submitter passing the forwarder what `rewrite` makes of the accounts and
/// instructions `SplTokenForwarderCalls` supplies: another account in a
/// segment, an instruction dropped, reordered or added.
pub struct Rewritten<F> {
    pub submitter: Arc<SplTokenForwarderCalls>,
    pub rewrite: F,
}

impl<F: Fn(&mut CallAccounts) + Send + Sync> Forwarder for Rewritten<F> {
    fn call_accounts<'a>(
        &'a self,
        rpc: &'a RpcClient,
        calls: &'a [SolanaExternalCall],
        preceding_start: usize,
    ) -> CallAccountsFuture<'a> {
        Box::pin(async move {
            let mut accounts = self
                .submitter
                .call_accounts(rpc, calls, preceding_start)
                .await?;
            (self.rewrite)(&mut accounts);
            Ok(accounts)
        })
    }
}
