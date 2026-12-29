//! Only the adapter itself may call the forwarder: another program that calls
//! it (the adapter's test forwarder, in relay mode) is refused, and no tokens
//! move, whether the adapter invokes that program during a settlement or a
//! transaction calls it directly.

use std::sync::Arc;

use anchor_lang::InstructionData;
use anoma_pa_solana_bindings::external_call::{OutputMode, SolanaExternalCall};
use anoma_pa_solana_bindings::forwarders::{CallAccountsFuture, Forwarder};
use anoma_pa_solana_bindings::settlement::CallAccounts;
use anoma_pa_solana_integration_test::envs::local::Environment as LocalEnv;
use anoma_pa_solana_integration_test::test_forwarder::{RELAY_OK, relay_input};
use anoma_pa_testkit::assert::{Needle, expect_integration_panic};
use anoma_pa_testkit::fixtures::passthrough;
use anoma_pa_testkit::{execute_tx, prove_actions};
use anoma_rm_risc0::utils::bytes_to_words;
use anomapay_spl_token_forwarder_bindings::generated::spl_token_forwarder::client::args;
use anomapay_spl_token_forwarder_bindings::{
    constants::FORWARDER_UNWRAP_NUM_ACCOUNTS, forwarder::build_unwrap_forwarder_accounts,
    input::encode_unwrap_forwarder_input,
};
use anomapay_spl_token_forwarder_integration_test::logic::logic_ref;
use anomapay_spl_token_forwarder_integration_test::refusal::balances;
use anomapay_spl_token_forwarder_integration_test::setup::{self, mint_to, token_account};
use solana_instruction::{AccountMeta, Instruction};
use solana_keypair::Keypair;
use solana_rpc_client::nonblocking::rpc_client::RpcClient;
use solana_signer::Signer;
use surfpool_sdk::Pubkey;

/// An unwrap that the test forwarder relays to the forwarder. The escrow holds
/// what it names, and the recipient has a token account, so only the caller
/// check stands between them.
struct RelayedUnwrap {
    test_forwarder: Pubkey,
    /// The test forwarder's input: the forwarder's `forward_call` to relay.
    input: Vec<u8>,
    /// The forwarder's unwrap segment, whose first account is the relay's
    /// target.
    segment: Vec<AccountMeta>,
    /// The token accounts of the escrow and the recipient.
    token_accounts: [Pubkey; 2],
}

impl RelayedUnwrap {
    async fn new(env: &LocalEnv, forwarder: &setup::Forwarder) -> anyhow::Result<Self> {
        let amount = 1_000;
        let escrow = forwarder.escrow_account();
        mint_to(env, &forwarder.mint, &escrow, amount).await?;
        let recipient = Keypair::new().pubkey();
        let recipient_account = token_account(env, &recipient, &forwarder.mint).await?;
        let unwrap = encode_unwrap_forwarder_input(
            &forwarder.mint.to_bytes(),
            amount,
            &recipient.to_bytes(),
        );
        Ok(Self {
            test_forwarder: env.deploy_test_forwarder()?,
            input: relay_input(logic_ref().into(), &unwrap),
            segment: build_unwrap_forwarder_accounts(
                &forwarder.program,
                &recipient,
                &forwarder.mint,
            ),
            token_accounts: [escrow, recipient_account],
        })
    }
}

/// How a submitter passes the test forwarder a relayed unwrap: the test
/// forwarder, then the unwrap's segment.
struct RelaySegment(Vec<AccountMeta>);

impl Forwarder for RelaySegment {
    fn call_accounts<'a>(
        &'a self,
        _rpc: &'a RpcClient,
        calls: &'a [SolanaExternalCall],
        _preceding_start: usize,
    ) -> CallAccountsFuture<'a> {
        Box::pin(async move {
            Ok(CallAccounts {
                segments: vec![self.0.clone(); calls.len()],
                preceding: vec![],
            })
        })
    }
}

/// `sent` failed because the forwarder `program`, called at `depth`, refused
/// its caller.
fn expect_refused_caller<T: std::fmt::Debug>(
    sent: anyhow::Result<T>,
    program: &Pubkey,
    depth: usize,
) -> anyhow::Result<()> {
    let reached = format!("Program {program} invoke [{depth}]");
    if let Err(error) = &sent {
        anyhow::ensure!(
            format!("{error:?}").contains(&reached),
            "the forwarder was not called through the relay ({reached}): {error:?}"
        );
    }
    expect_integration_panic(Needle::Static("Error Code: ProtocolAdapterMismatch."))(sent)
}

// The adapter runs at depth 1, the test forwarder at 2, and the relayed call
// reaches the forwarder at 3.
#[tokio::test(flavor = "multi_thread")]
async fn refuses_a_forward_call_relayed_by_a_program_the_adapter_invokes() -> anyhow::Result<()> {
    let (mut env, local) = setup::local().await?;
    let forwarder = &local.forwarder;
    let relayed = RelayedUnwrap::new(&env, forwarder).await?;

    let call = SolanaExternalCall {
        program_id: relayed.test_forwarder.to_bytes(),
        instruction_data: relayed.input,
        expected_output: vec![RELAY_OK],
        output_mode: OutputMode::ReturnData,
        num_accounts: FORWARDER_UNWRAP_NUM_ACCOUNTS + 1,
    };
    let mut segment = vec![AccountMeta::new_readonly(relayed.test_forwarder, false)];
    segment.extend(relayed.segment);
    env.protocol_adapter
        .forwarders
        .register(relayed.test_forwarder, Arc::new(RelaySegment(segment)));

    let action = passthrough::build(
        1,
        vec![bytes_to_words(&call.encode())],
        passthrough::Overrides::default(),
    )?
    .witnesses;
    let tx = prove_actions(&env, &[action]).await?;

    let before = balances(&env, &relayed.token_accounts).await?;
    expect_refused_caller(execute_tx(&mut env, tx).await, &forwarder.program, 3)?;
    anyhow::ensure!(
        balances(&env, &relayed.token_accounts).await? == before,
        "the relayed unwrap moved tokens"
    );
    Ok(())
}

// The test forwarder runs at depth 1, where the adapter would, and calls the
// forwarder at 2, as the adapter does: only its program id tells them apart.
#[tokio::test(flavor = "multi_thread")]
async fn refuses_a_forward_call_from_a_program_in_the_adapters_place() -> anyhow::Result<()> {
    let (env, local) = setup::local().await?;
    let forwarder = &local.forwarder;
    let relayed = RelayedUnwrap::new(&env, forwarder).await?;

    // The test forwarder's `forward_call` takes the arguments of the
    // forwarder's.
    let data = args::ForwardCall {
        logic_ref: [0; 32],
        input: relayed.input,
    }
    .data();
    let relay = Instruction::new_with_bytes(relayed.test_forwarder, &data, relayed.segment);

    let before = balances(&env, &relayed.token_accounts).await?;
    expect_refused_caller(env.send(&[relay], &[]).await, &forwarder.program, 2)?;
    anyhow::ensure!(
        balances(&env, &relayed.token_accounts).await? == before,
        "the relayed unwrap moved tokens"
    );
    Ok(())
}
