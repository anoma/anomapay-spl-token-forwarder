//! Wraps through the forwarder on the local environment: a settled wrap, its
//! events and the nonce it uses up, and every account, signature and replay
//! the forwarder refuses, with no tokens moved.

use anchor_lang::Discriminator;
use anoma_pa_solana_bindings::generated::protocol_adapter::client::args::Execute;
use anoma_pa_solana_bindings::generated::protocol_adapter::events::ActionExecuted;
use anoma_pa_solana_bindings::settlement::{CallAccounts, transaction_size};
use anoma_pa_solana_integration_test::envs::local::Environment as LocalEnv;
use anoma_pa_solana_integration_test::test_forwarder;
use anoma_pa_testkit::transaction::Transaction;
use anomapay_spl_token_forwarder_bindings::generated::spl_token_forwarder::events::Wrapped;
use anomapay_spl_token_forwarder_bindings::{
    forwarder::{init_nonce_bitmap_ix, nonce_word_index},
    pda::{derive_forwarder_escrow_authority, derive_nonce_bitmap_pda},
};
use anomapay_spl_token_forwarder_integration_test::fixtures::ShieldedOwner;
use anomapay_spl_token_forwarder_integration_test::logic::logic_ref;
use anomapay_spl_token_forwarder_integration_test::refusal::{balances, refuses};
use anomapay_spl_token_forwarder_integration_test::setup::{
    self, Forwarder, OwnedForwarder, ProvenWrap, create_mint, fund, nonce_bitmap, nonce_is_used,
    sole_event, token_account,
};
use anyhow::Context;
use solana_keypair::Keypair;
use solana_message::VersionedMessage;
use solana_signer::Signer;
use spl_associated_token_account_interface::address::get_associated_token_address;
use surfpool_sdk::Pubkey;

/// 100 tokens at the mint's 6 decimals.
const AMOUNT: u64 = 100_000_000;
/// The forwarder nonce of every test's first wrap.
const NONCE: u64 = 1;

/// Where a wrap segment (`build_wrap_forwarder_accounts`) passes the config,
/// the instructions sysvar, the user's token account, the escrow's, the escrow authority, the nonce
/// bitmap and the token program.
const CONFIG: usize = 1;
const IX_SYSVAR: usize = 2;
const SOURCE: usize = 5;
const DESTINATION: usize = 6;
const ESCROW_AUTHORITY: usize = 7;
const NONCE_BITMAP: usize = 8;
const TOKEN_PROGRAM: usize = 9;

/// The runtime's refusal of a call that names an account it was not passed.
const MISSING_ACCOUNT: &str = "An account required by the instruction is missing";

/// The local environment with the forwarder, and the owner of the resources
/// its wraps create.
async fn local() -> anyhow::Result<(LocalEnv, OwnedForwarder, ShieldedOwner)> {
    let (env, local) = setup::local().await?;
    Ok((env, local, ShieldedOwner::seeded("wrap/owner")))
}

/// The first wrap of the user: the submitter passes the user's signature
/// check, then creates the nonce bitmap the wrap needs.
async fn first_wrap(
    env: &LocalEnv,
    forwarder: &Forwarder,
    owner: &ShieldedOwner,
) -> anyhow::Result<ProvenWrap> {
    forwarder
        .prove_wrap(env, owner, AMOUNT, NONCE, "wrap/first")
        .await
}

/// Settling the user's first wrap with what `rewrite`, given the forwarder
/// and the wrap, makes of the submitter's accounts fails with `error`, and
/// neither the user's tokens nor the escrow's move.
async fn refuses_first_wrap<R>(
    rewrite: impl FnOnce(&Forwarder, &ProvenWrap) -> R,
    error: &'static str,
) -> anyhow::Result<()>
where
    R: Fn(&mut CallAccounts) + Send + Sync + 'static,
{
    let (mut env, local, owner) = local().await?;
    let forwarder = &local.forwarder;
    let wrap = first_wrap(&env, forwarder, &owner).await?;
    let rewrite = rewrite(forwarder, &wrap);
    let unmoved = [forwarder.user_account(), forwarder.escrow_account()];
    refuses(&mut env, forwarder, wrap.tx, rewrite, error, &unmoved).await
}

// Mirrors ERC20Forwarder.t.sol: test_wrap_pulls_funds_from_user. The first
// wrap on a word carries init_nonce_bitmap in the same transaction, after
// the ed25519 instruction the wrap input points at (index 0).
#[tokio::test(flavor = "multi_thread")]
async fn settles_a_wrap_the_escrow_receives_the_tokens_and_the_nonce_is_used() -> anyhow::Result<()>
{
    let (mut env, local, owner) = local().await?;
    let forwarder = &local.forwarder;
    let (user, escrow) = (forwarder.user_account(), forwarder.escrow_account());
    let [user_before, escrow_before] = balances(&env, &[user, escrow]).await?[..] else {
        unreachable!("two accounts, two balances");
    };

    // An instruction before the settlement uses up the transaction's
    // program-log budget (Agave keeps 10,000 bytes, counting each line with
    // its "Program log: " prefix; the test forwarder logs 100-byte lines), so
    // the runtime truncates the settlement's log.
    let test_forwarder = env.deploy_test_forwarder()?;
    let lines = 10_000usize.div_ceil("Program log: ".len() + 100) as u8;
    forwarder.rewrite(&mut env, move |accounts| {
        accounts
            .preceding
            .push(test_forwarder::log_ix(&test_forwarder, lines))
    });
    let wrap = first_wrap(&env, forwarder, &owner).await?;
    let executed = env.protocol_adapter.settled(wrap.tx).await?;
    forwarder.restore(&mut env);

    anyhow::ensure!(
        balances(&env, &[user, escrow]).await? == [user_before - AMOUNT, escrow_before + AMOUNT],
        "the wrap moves {AMOUNT} from the user's account to the escrow's"
    );

    // Mirrors ERC20Forwarder's `Wrapped` event. It is a CPI event, part of
    // the transaction, so the truncated log cannot drop it.
    anyhow::ensure!(
        executed.logs.iter().any(|line| line == "Log truncated"),
        "the settlement's log is not truncated: {:?}",
        executed.logs
    );
    let event = sole_event::<Wrapped>(&executed, &forwarder.program)?;
    anyhow::ensure!(
        event.token == forwarder.mint
            && event.from == forwarder.user.pubkey()
            && event.amount == u128::from(AMOUNT),
        "the Wrapped event {event:?} is not the wrap of {AMOUNT}"
    );

    // Both resources carry the AnomaPay transfer logic the forwarder config
    // pins: the wrap settled under the real verifying key.
    let actions = executed.events::<ActionExecuted>(&env.protocol_adapter.program)?;
    let [action] = &actions[..] else {
        anyhow::bail!("the settlement executes {} actions, not one", actions.len());
    };
    let transfer: [u8; 32] = logic_ref().into();
    anyhow::ensure!(
        action.consumed_logic_refs == [transfer] && action.created_logic_refs == [transfer],
        "the action's resources carry the logic refs {:02x?} and {:02x?}, not the transfer \
         logic's",
        action.consumed_logic_refs,
        action.created_logic_refs
    );

    let (bitmap, bump) = derive_nonce_bitmap_pda(
        &forwarder.program,
        &forwarder.user.pubkey(),
        nonce_word_index(NONCE),
    );
    let bitmap = nonce_bitmap(&env, &bitmap).await?;
    anyhow::ensure!(
        nonce_is_used(&bitmap, NONCE),
        "the wrap's nonce is not marked used"
    );
    anyhow::ensure!(
        bitmap.bump == bump,
        "init_nonce_bitmap stores the bump {}, not the canonical {bump}",
        bitmap.bump
    );
    Ok(())
}

// The largest settlement the forwarder takes part in: the ed25519
// authorization, the bitmap init and the settle with the wrap segment. It
// settles in one v1 transaction: those instructions, then the adapter's
// `settle` carrying the input.
#[tokio::test(flavor = "multi_thread")]
async fn the_first_wrap_settles_in_one_v1_transaction() -> anyhow::Result<()> {
    let (mut env, local, owner) = local().await?;
    let forwarder = &local.forwarder;
    let wrap = first_wrap(&env, forwarder, &owner).await?;
    let executed = env.protocol_adapter.settled(wrap.tx).await?;

    let VersionedMessage::V1(message) = &executed.transaction.message else {
        anyhow::bail!("the first-wrap settlement is not a v1 transaction");
    };
    println!(
        "first-wrap settlement: {} bytes, {} accounts",
        transaction_size(message),
        message.account_keys.len()
    );
    let programs: Vec<Pubkey> = message
        .instructions
        .iter()
        .map(|ix| message.account_keys[usize::from(ix.program_id_index)])
        .collect();
    let settle = executed
        .instruction_data(&env.protocol_adapter.program)
        .context("the settlement transaction has no adapter instruction")?;
    anyhow::ensure!(
        settle[..8] == *Execute::DISCRIMINATOR,
        "the first wrap is not settled inline in one transaction"
    );
    anyhow::ensure!(
        programs.contains(&solana_sdk_ids::ed25519_program::id())
            && programs.contains(&forwarder.program),
        "the transaction lacks the wrap's signature check or bitmap init: {programs:?}"
    );
    Ok(())
}

// The adapter forwards no signer to the forwarder, so the forwarder cannot
// create the bitmap during the wrap; a wrap on a word without one fails.
#[tokio::test(flavor = "multi_thread")]
async fn refuses_a_wrap_whose_nonce_bitmap_does_not_exist() -> anyhow::Result<()> {
    refuses_first_wrap(
        |forwarder, _| {
            let program = forwarder.program;
            move |accounts: &mut CallAccounts| {
                accounts.preceding.retain(|ix| ix.program_id != program)
            }
        },
        "Error Code: NonceBitmapMissing.",
    )
    .await
}

// The destination account is chosen by the submitter, not by the proof.
#[tokio::test(flavor = "multi_thread")]
async fn refuses_a_wrap_whose_destination_the_escrow_does_not_own() -> anyhow::Result<()> {
    let (mut env, local, owner) = local().await?;
    let forwarder = &local.forwarder;
    let other = token_account(&env, &Keypair::new().pubkey(), &forwarder.mint).await?;
    let wrap = first_wrap(&env, forwarder, &owner).await?;
    let unmoved = [forwarder.user_account(), forwarder.escrow_account(), other];
    refuses(
        &mut env,
        forwarder,
        wrap.tx,
        move |accounts| accounts.segments[0][DESTINATION].pubkey = other,
        "Error Code: WrongTokenAccountOwner.",
        &unmoved,
    )
    .await
}

// The source account is chosen by the submitter, not by the proof. An
// account whose owner approved the escrow as delegate must not fund a wrap
// someone else signed: the wrap debits only the signing user.
#[tokio::test(flavor = "multi_thread")]
async fn refuses_a_wrap_whose_source_the_signing_user_does_not_own() -> anyhow::Result<()> {
    let (mut env, local, owner) = local().await?;
    let forwarder = &local.forwarder;
    let other = fund(
        &env,
        &forwarder.program,
        &forwarder.mint,
        &Keypair::new(),
        AMOUNT,
    )
    .await?;
    let wrap = first_wrap(&env, forwarder, &owner).await?;
    let unmoved = [other, forwarder.escrow_account()];
    refuses(
        &mut env,
        forwarder,
        wrap.tx,
        move |accounts| accounts.segments[0][SOURCE].pubkey = other,
        "Error Code: WrongTokenAccountOwner.",
        &unmoved,
    )
    .await
}

// An address without an account has no data to hold a mint.
#[tokio::test(flavor = "multi_thread")]
async fn refuses_a_wrap_whose_source_is_no_token_account() -> anyhow::Result<()> {
    refuses_first_wrap(
        |_, _| {
            let empty = Pubkey::new_unique();
            move |accounts: &mut CallAccounts| accounts.segments[0][SOURCE].pubkey = empty
        },
        "Error Code: WrongTokenAccountMint.",
    )
    .await
}

// The caller check reads the instructions sysvar, so an account that the
// submitter wrote must not stand in for it.
#[tokio::test(flavor = "multi_thread")]
async fn refuses_a_wrap_with_another_account_as_the_instructions_sysvar() -> anyhow::Result<()> {
    refuses_first_wrap(
        |_, _| {
            let other = Pubkey::new_unique();
            move |accounts: &mut CallAccounts| accounts.segments[0][IX_SYSVAR].pubkey = other
        },
        "AnchorError caused by account: ix_sysvar. Error Code: ConstraintAddress.",
    )
    .await
}

// The transfer names the escrow authority and the token program itself, so
// the runtime refuses it when the submitter passes others.
#[tokio::test(flavor = "multi_thread")]
async fn refuses_a_wrap_without_the_escrow_authority() -> anyhow::Result<()> {
    refuses_first_wrap(
        |_, _| {
            let other = Pubkey::new_unique();
            move |accounts: &mut CallAccounts| accounts.segments[0][ESCROW_AUTHORITY].pubkey = other
        },
        MISSING_ACCOUNT,
    )
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn refuses_a_wrap_without_the_token_program() -> anyhow::Result<()> {
    refuses_first_wrap(
        |_, _| {
            let other = Pubkey::new_unique();
            move |accounts: &mut CallAccounts| accounts.segments[0][TOKEN_PROGRAM].pubkey = other
        },
        MISSING_ACCOUNT,
    )
    .await
}

// Every transfer names its mint only through the input; SPL Transfer checks
// only that source and destination share a mint. A wrap of this mint must
// not move tokens of another one.
#[tokio::test(flavor = "multi_thread")]
async fn refuses_a_wrap_that_moves_tokens_of_another_mint() -> anyhow::Result<()> {
    let (mut env, local, owner) = local().await?;
    let forwarder = &local.forwarder;
    let other_mint = create_mint(&env, &forwarder.program).await?;
    let user_other = fund(
        &env,
        &forwarder.program,
        &other_mint,
        &forwarder.user,
        AMOUNT,
    )
    .await?;
    let (escrow_authority, _) = derive_forwarder_escrow_authority(&forwarder.program);
    let escrow_other = get_associated_token_address(&escrow_authority, &other_mint);
    let wrap = first_wrap(&env, forwarder, &owner).await?;
    let unmoved = [user_other, escrow_other, forwarder.escrow_account()];
    refuses(
        &mut env,
        forwarder,
        wrap.tx,
        move |accounts| {
            accounts.segments[0][SOURCE].pubkey = user_other;
            accounts.segments[0][DESTINATION].pubkey = escrow_other;
        },
        "Error Code: WrongTokenAccountMint.",
        &unmoved,
    )
    .await
}

// The wrap input names the user and the index of the ed25519 instruction that
// authorizes it; the submitter supplies that instruction. Each of these
// reaches the authorization check (the bitmap exists, the accounts are the
// user's and the escrow's) and must stop there with no tokens moved.

#[tokio::test(flavor = "multi_thread")]
async fn refuses_a_wrap_authorized_by_another_keys_signature_over_the_wrap_message()
-> anyhow::Result<()> {
    refuses_first_wrap(
        |_, wrap| {
            let other = Keypair::new();
            let signature = other.sign_message(&wrap.signed_message);
            let ed25519 = solana_ed25519_program::new_ed25519_instruction_with_signature(
                &wrap.signed_message,
                &<[u8; 64]>::from(signature),
                &other.pubkey().to_bytes(),
            );
            move |accounts: &mut CallAccounts| accounts.preceding[0] = ed25519.clone()
        },
        "Error Code: Ed25519PubkeyMismatch.",
    )
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn refuses_a_wrap_whose_authorization_is_the_users_signature_over_another_message()
-> anyhow::Result<()> {
    refuses_first_wrap(
        |forwarder, wrap| {
            let mut message = wrap.signed_message.clone();
            message[0] ^= 1;
            let signature = forwarder.user.sign_message(&message);
            let ed25519 = solana_ed25519_program::new_ed25519_instruction_with_signature(
                &message,
                &<[u8; 64]>::from(signature),
                &forwarder.user.pubkey().to_bytes(),
            );
            move |accounts: &mut CallAccounts| accounts.preceding[0] = ed25519.clone()
        },
        "Error Code: Ed25519MessageMismatch.",
    )
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn refuses_a_wrap_whose_authorization_is_not_at_the_instruction_index_its_input_names()
-> anyhow::Result<()> {
    refuses_first_wrap(
        // [ed25519, init_nonce_bitmap] becomes [init_nonce_bitmap, ed25519].
        |_, _| |accounts: &mut CallAccounts| accounts.preceding.reverse(),
        "Error Code: InvalidEd25519Instruction.",
    )
    .await
}

// Two wraps of adjacent nonces in the bitmap's second word (nonces 256 to
// 511), across a byte of it, mark exactly those two nonces used.
#[tokio::test(flavor = "multi_thread")]
async fn wraps_mark_exactly_their_nonces_used() -> anyhow::Result<()> {
    let (mut env, local, owner) = local().await?;
    let forwarder = &local.forwarder;
    forwarder
        .wrap(&mut env, &owner, AMOUNT, 263, "wrap/263")
        .await?;
    fund(
        &env,
        &forwarder.program,
        &forwarder.mint,
        &forwarder.user,
        AMOUNT,
    )
    .await?;
    forwarder
        .wrap(&mut env, &owner, AMOUNT, 264, "wrap/264")
        .await?;

    let (address, _) = derive_nonce_bitmap_pda(
        &forwarder.program,
        &forwarder.user.pubkey(),
        nonce_word_index(263),
    );
    let bitmap = nonce_bitmap(&env, &address).await?;
    for (nonce, used) in [(262, false), (263, true), (264, true), (265, false)] {
        anyhow::ensure!(
            nonce_is_used(&bitmap, nonce) == used,
            "nonce {nonce} is {}used",
            if used { "not " } else { "" }
        );
    }
    Ok(())
}

// An ed25519 instruction verifying no signature (`[0, 0]`, which the
// precompile accepts) authorizes nothing.
#[tokio::test(flavor = "multi_thread")]
async fn refuses_a_wrap_whose_ed25519_instruction_verifies_no_signature() -> anyhow::Result<()> {
    refuses_first_wrap(
        |_, _| {
            let empty = solana_instruction::Instruction {
                program_id: solana_sdk_ids::ed25519_program::ID,
                accounts: vec![],
                data: vec![0, 0],
            };
            move |accounts: &mut CallAccounts| accounts.preceding[0] = empty.clone()
        },
        "Error Code: InvalidEd25519Instruction.",
    )
    .await
}

// The precompile verifies data an ed25519 instruction locates in another
// instruction (here: itself, at index 0, named by index rather than by
// u16::MAX); the forwarder reads the public key and message only from the
// instruction's own data, so it refuses any other instruction index. Each of
// the signature's, the public key's and the message's index in turn.
#[tokio::test(flavor = "multi_thread")]
async fn refuses_a_wrap_whose_ed25519_instruction_locates_its_data_by_instruction_index()
-> anyhow::Result<()> {
    // The u16 instruction-index fields of the first signature's offsets.
    for index_field in [4usize, 8, 14] {
        refuses_first_wrap(
            |forwarder, wrap| {
                let signature = forwarder.user.sign_message(&wrap.signed_message);
                let mut ed25519 = solana_ed25519_program::new_ed25519_instruction_with_signature(
                    &wrap.signed_message,
                    &<[u8; 64]>::from(signature),
                    &forwarder.user.pubkey().to_bytes(),
                );
                ed25519.data[index_field..index_field + 2].copy_from_slice(&0u16.to_le_bytes());
                move |accounts: &mut CallAccounts| accounts.preceding[0] = ed25519.clone()
            },
            "Error Code: InvalidEd25519Instruction.",
        )
        .await
        .with_context(|| format!("instruction index field at byte {index_field}"))?;
    }
    Ok(())
}

/// The environment after the user's first wrap settled, and a second wrap
/// under the same nonce, with the user holding and approving its amount, so
/// any account substitution that let it through would move tokens.
async fn replay() -> anyhow::Result<(LocalEnv, OwnedForwarder, Transaction)> {
    let (mut env, local, owner) = local().await?;
    let forwarder = &local.forwarder;
    forwarder
        .wrap(&mut env, &owner, AMOUNT, NONCE, "wrap/first")
        .await?;
    fund(
        &env,
        &forwarder.program,
        &forwarder.mint,
        &forwarder.user,
        AMOUNT,
    )
    .await?;
    let replay = forwarder
        .prove_wrap(&env, &owner, AMOUNT, NONCE, "wrap/replay")
        .await?;
    Ok((env, local, replay.tx))
}

// init_nonce_bitmap of a bitmap that exists does nothing: it succeeds, so a
// submitter can send it with every wrap, and the nonces the bitmap records
// stay used.
#[tokio::test(flavor = "multi_thread")]
async fn init_nonce_bitmap_of_an_existing_bitmap_leaves_its_nonces_used() -> anyhow::Result<()> {
    let (mut env, local, owner) = local().await?;
    let forwarder = &local.forwarder;
    forwarder
        .wrap(&mut env, &owner, AMOUNT, NONCE, "wrap/existing-bitmap")
        .await?;
    let user = forwarder.user.pubkey();
    let payer = env.protocol_adapter.payer_pubkey();
    let word = nonce_word_index(NONCE);
    env.send(
        &[init_nonce_bitmap_ix(
            &forwarder.program,
            &payer,
            &user,
            word,
        )],
        &[],
    )
    .await
    .context("init_nonce_bitmap of an existing bitmap must succeed")?;

    let (bitmap, _) = derive_nonce_bitmap_pda(&forwarder.program, &user, word);
    let bitmap = nonce_bitmap(&env, &bitmap).await?;
    anyhow::ensure!(
        nonce_is_used(&bitmap, NONCE),
        "the second init_nonce_bitmap cleared the used nonce {NONCE}"
    );
    Ok(())
}

// Mirrors ERC20Forwarder.t.sol: test_wrap_reverts_if_the_signature_was_already_used
#[tokio::test(flavor = "multi_thread")]
async fn refuses_a_wrap_that_replays_a_used_nonce() -> anyhow::Result<()> {
    let (mut env, local, tx) = replay().await?;
    let forwarder = &local.forwarder;
    let unmoved = [forwarder.user_account(), forwarder.escrow_account()];
    refuses(
        &mut env,
        forwarder,
        tx,
        |_| {},
        "Error Code: InvalidNonce.",
        &unmoved,
    )
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn refuses_a_replay_that_supplies_the_users_bitmap_of_another_word() -> anyhow::Result<()> {
    let (mut env, local, tx) = replay().await?;
    let forwarder = &local.forwarder;
    let (program, user) = (forwarder.program, forwarder.user.pubkey());
    let payer = env.protocol_adapter.payer_pubkey();
    let word = nonce_word_index(NONCE) + 1;
    let unmoved = [forwarder.user_account(), forwarder.escrow_account()];
    refuses(
        &mut env,
        forwarder,
        tx,
        move |accounts| {
            accounts.segments[0][NONCE_BITMAP].pubkey =
                derive_nonce_bitmap_pda(&program, &user, word).0;
            accounts
                .preceding
                .push(init_nonce_bitmap_ix(&program, &payer, &user, word));
        },
        "Error Code: InvalidNonceBitmapPda.",
        &unmoved,
    )
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn refuses_a_replay_that_supplies_another_users_bitmap_of_the_nonces_word()
-> anyhow::Result<()> {
    let (mut env, local, tx) = replay().await?;
    let forwarder = &local.forwarder;
    let program = forwarder.program;
    let other = Keypair::new().pubkey();
    let payer = env.protocol_adapter.payer_pubkey();
    let word = nonce_word_index(NONCE);
    let unmoved = [forwarder.user_account(), forwarder.escrow_account()];
    refuses(
        &mut env,
        forwarder,
        tx,
        move |accounts| {
            accounts.segments[0][NONCE_BITMAP].pubkey =
                derive_nonce_bitmap_pda(&program, &other, word).0;
            accounts
                .preceding
                .push(init_nonce_bitmap_ix(&program, &payer, &other, word));
        },
        "Error Code: InvalidNonceBitmapPda.",
        &unmoved,
    )
    .await
}

// Not read as an all-zero bitmap in which the nonce is unused.
#[tokio::test(flavor = "multi_thread")]
async fn refuses_a_replay_whose_nonce_bitmap_is_an_account_of_another_program() -> anyhow::Result<()>
{
    let (mut env, local, tx) = replay().await?;
    let forwarder = &local.forwarder;
    let user_account = forwarder.user_account();
    let unmoved = [user_account, forwarder.escrow_account()];
    refuses(
        &mut env,
        forwarder,
        tx,
        move |accounts| accounts.segments[0][NONCE_BITMAP].pubkey = user_account,
        "Error Code: NonceBitmapMissing.",
        &unmoved,
    )
    .await
}

// The config the forwarder checks the caller and logic ref against is at a
// fixed address; another account there is refused in account validation.
#[tokio::test(flavor = "multi_thread")]
async fn refuses_a_forward_call_whose_config_is_an_account_of_another_program() -> anyhow::Result<()>
{
    let (mut env, local, tx) = replay().await?;
    let forwarder = &local.forwarder;
    let mint = forwarder.mint;
    let unmoved = [forwarder.user_account(), forwarder.escrow_account()];
    refuses(
        &mut env,
        forwarder,
        tx,
        move |accounts| accounts.segments[0][CONFIG].pubkey = mint,
        "AnchorError caused by account: config. Error Code: AccountOwnedByWrongProgram.",
        &unmoved,
    )
    .await
}
