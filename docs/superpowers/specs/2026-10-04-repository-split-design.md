# Moving the SPL token forwarder into its own repository

The SPL token forwarder moves out of solana-protocol-adapter into this repository, with its client code and its tests. The ERC20 forwarder also lives apart from pa-evm (anoma/dos-pm#90). The forwarder's tests are rewritten in Rust on the integration-test harness of the adapter. First, the harness learns to pass a forwarder the accounts and instructions that its calls need. The adapter repository keeps the block-time and test forwarders. It gains tests for the adapter behaviours that only the tests of the SPL forwarder covered.

The reference is the `next` branch (V2) of anomapay-erc20-forwarder. It has three parts:

- a contracts directory,
- a bindings crate that holds the deployment record,
- an integration-test crate that uses the environments of pa-evm and adds its forwarder through the setup closure.

## What this repository holds

| Path | Contents | From |
|---|---|---|
| `programs/spl-token-forwarder/` | The Anchor program, with its Rust unit tests | solana-protocol-adapter `solana-pa-prototype/programs/spl-token-forwarder/` |
| `crates/client/` | The forwarder's Rust bindings: instruction builders, PDA derivation, wire formats (`WrapMessage`, wrap and unwrap inputs), events, constants, program address, IDL | anoma-pa-solana-client (`forwarder.rs`, `wrap_message.rs`, the forwarder parts of `external_call.rs`, `events.rs`, `constants.rs`, `program_ids.rs`, `idl/spl_token_forwarder.json`) |
| `ts/` | The same surface as an npm package | anoma-pa-solana-client's `ts/` forwarder modules |
| `crates/integration-test/` | The tests, in Rust, on the adapter's harness | the adapter's TypeScript forwarder specs (listed below) |
| `scripts/` | `dev.sh` and `ops.sh` for this program: build, lint, unit tests, deterministic build, deploy, upgrade, `forwarder init`, `reinitialize`, `emergency-withdraw`, IDL publishing, and the forwarder's keys for the settlement lookup table | the adapter's `scripts/` (`forwarder.ts`, the forwarder rows of `ops.sh`, `validator-deploy.sh`, `lookup-table.ts`) |
| `env/` | The forwarder's address per cluster, and the address of the adapter it is built against | the adapter's `env/` |
| `docs/` | `OPERATIONS.md` (the adapter runbook's forwarder section) and the devnet deployment record of the forwarder | the adapter's `docs/OPERATIONS.md` and `docs/DEVNET_DEPLOYMENT.md` |
| `flake.nix` | The adapter flake's toolchain pins (Rust, Solana, Anchor) | the adapter's `flake.nix` |

The first commit moves the code as it is on `anthony/arm-v2-port`, naming the source commit, as the resource circuits moved out of anomapay-backend. The devnet deployment does not change: the forwarder stays at `BsfuXpxw8oCmZXnYijyQkUYNcCnuskFZbYizmWLnpSU7`, and its record moves here.

## How the forwarder depends on the adapter

The forwarder keeps its dependency on the program crate of the adapter (`protocol-adapter`, feature `no-entrypoint`). It depends on it by git revision of solana-protocol-adapter, as the ERC20 forwarder depends on pa-evm. It uses three things from the crate:

- the `PAStateAccount` layout, to read whether the adapter is paused before an emergency call,
- the upgrade-authority seed,
- the upgrade helpers that the `upgrade.rs` of the adapter shares with it.

Since #126, the adapter crate reads its own address at build time (`PROTOCOL_ADAPTER_PROGRAM_ID`). So `env/<cluster>.env` in this repository names the adapter that each forwarder build pairs with. In the same way, the ERC20 forwarder of each environment is initialized with the adapter proxy of the same environment.

## The forwarder's client moves here

The forwarder's bindings leave anoma-pa-solana-client, which keeps the adapter's. Their live consumer, risc0-kind-tables (the forwarder's address in its Solana deployment record, its config PDA in its integration tests), depends on this repository's crate instead. anomapay-backend and pay-interface-app are frozen prototypes and stay on the client release they pin. anoma-pa-solana-client's settlement planning stays forwarder-agnostic: it takes each external call's account segment from its caller, as it does now.

## The harness passes a forwarder its accounts

For each external call, a Solana settlement carries the accounts of the CPI to the forwarder. Sometimes it also carries instructions before the settlement. For example, a wrap needs the token accounts of the user and of the escrow, and the nonce bitmap. It also needs an ed25519 instruction that carries the signature of the user.

For each call, the proof commits the program, the instruction data, the expected output and the account count. These are in `SolanaExternalCall`, in the external payload of each resource. But the proof does not commit the accounts.

So the `ProtocolAdapter` of the harness gets a registry of forwarders. The setup of a consumer registers a function for the program of its forwarder. The function takes a call and returns the account segment of that call and its preceding instructions. `execute` does these steps:

1. It decodes the external calls of the transaction in the order that the adapter runs them.
2. It asks the forwarder of each call for its accounts.
3. It puts the preceding instructions first in the settlement transaction.
4. It passes the segments to `plan_settlement`.

A call to a program that is not registered fails before anything is sent, and the error names the program. The proof fixes the position of the ed25519 instruction of the wrap, because the wrap input names its index. So the preceding instructions keep the order that the forwarder returns.

## The tests, in Rust

`crates/integration-test` uses the `local` and `e2e` environments of the adapter harness. It adds the forwarder in the setup closure, as the tests of the ERC20 forwarder add theirs to the environments of pa-evm. The setup does these steps:

1. It deploys the forwarder. In `local`, this is the deterministic build that this repository ships, checked as the binaries of the harness are checked. In `e2e`, the forwarder is the forwarder of devnet.
2. It initializes the forwarder.
3. It creates a mint and funds the user.
4. It registers the account function of the forwarder with the harness.

The `transfer_library::action` builders of anomapay-solana-resource build the wrap and unwrap actions. The `LogicWitness` of pa-testkit wraps their transfer logic, as the tests of the ERC20 forwarder wrap theirs.

The TypeScript specs this replaces, and what each covers:

- `fresh/4-spl-token-wrap-unwrap.ts`:
  - wrap and unwrap with their events,
  - replay,
  - every rejection for an account, mint, owner or ed25519 instruction,
  - unwrap to the escrow,
  - the relay through the test forwarder,
  - the devnet kind table,
  - the refusal of the committee's instructions while the adapter runs.
- `fresh/2-forwarder-initialize.ts`: initialization's authority and argument checks, and the stored config.
- `forwarder-config.ts`: `reinitialize`, a direct `forward_call`, the emergency caller's committee check.
- `forwarder-ownership.ts`: ownership transfer and self-upgrade.
- `terminal/3-forwarder-renounce.ts`, `terminal/4-forwarder-emergency.ts`, `terminal/5-forwarder-teardown.ts`: renouncing, the emergency withdrawal, closing the escrow, bitmaps and config.
- The forwarder's halves of `version.ts`, `cluster-test-guard.ts` and `local-only.ts`.

The terminal specs pause the adapter. On the harness, each test has its own runtime, so these specs no longer need to run last.

## What the adapter repository keeps, and its new tests

solana-protocol-adapter loses these parts of the SPL forwarder: its program, specs, fixtures (`spl_token_*`), fixture-gen subcommands (`spl-token-wrap`, `spl-token-unwrap`), operator script, client builders, lookup-table keys and documentation. It keeps the block-time forwarder, which is the example forwarder of its README tutorial, and the test forwarder. The test of the adapter for every external-call path moves onto these two forwarders. Only the specs of the SPL forwarder exercised eight adapter behaviours. Each of them gets an adapter test with the test forwarder:

1. A forwarder CPI receives the segment's writable accounts as writable (a new test-forwarder mode that writes an account).
2. A settlement succeeds after other instructions in its transaction.
3. The adapter's events survive a truncated log (the test forwarder's log mode).
4. The settled event carries the actions' logic refs.
5. A settlement under an installed kind-table commitment (`set_kind_table_commitment`).
6. The largest settlement that the suite sends fits one packet as a v0 transaction. Two such settlements share some accounts. The lookup table gives each of them, except the signers and the invoked programs.
7. A segment of more than one program, in which the forwarder calls a second program. The test uses the relay mode, which relays to the test forwarder itself.
8. A forwarder's return data checked against the expected output, from a forwarder that changes state.

## Order of the work

1. The harness's forwarder registry (solana-protocol-adapter, on the harness branch).
2. This repository: the moved program, client and scripts, then the Rust tests on the harness.
3. solana-protocol-adapter: the eight adapter tests, then the removal.
4. anoma-pa-solana-client: the forwarder's bindings removed, with its consumers pointed here.
