# AnomaPay SPL token forwarder

This repository holds the Solana program that moves SPL tokens into and out of AnomaPay. The Anoma protocol adapter ([solana-protocol-adapter](https://github.com/anoma/solana-protocol-adapter)) calls it. It is the Solana counterpart of [anomapay-erc20-forwarder](https://github.com/anoma/anomapay-erc20-forwarder/tree/next).

- A wrap puts a user's tokens in escrow for a resource that the same transaction creates.
- An unwrap releases tokens from escrow for a resource that the transaction consumes.

The adapter calls the forwarder through the external calls that the resources of a settled transaction commit to. The forwarder accepts a call only if both of these conditions are true:

- The caller is the adapter that the forwarder was initialized with.
- The call is for the logic ref of the AnomaPay transfer resource that the forwarder was initialized with.

## Contents of the repository

| Path | Contents |
|---|---|
| `programs/spl-token-forwarder/` | The Anchor program and its Rust unit tests |
| `crates/client/` | `anomapay-spl-token-forwarder-bindings`, which contains: the bindings generated from the IDLs of both builds (the program id, accounts, events, constants, and the accounts and arguments of each instruction); builders for the instructions that the program accepts; the CPI segments that a settlement passes to the program; its wire formats (the message that authorizes a wrap, and the wrap, unwrap and migrate inputs); the deployment record (`deployments.json`, module `addresses`); the program at an address with its reads (`contract`); and the IDLs |
| `ts/` | `@anomaorg/anomapay-spl-token-forwarder`, the TypeScript counterpart of the client crate. It contains the coders of the IDLs, the deployment record, the instances with their reads and instruction builders, the CPI segments, the message that authorizes a wrap, and the event decoder. It carries copies of the IDLs and of the deployment record, which its `copy-data` script copies from `crates/client/` |
| `crates/program-tests/` | Tests of the encoders, decoders and PDA derivations of the client crate against both builds of the program. This crate is not published |
| `crates/integration-test/` | The integration tests of the forwarder on the test harness of the adapter, and the test programs that they load |
| `env/` | The address of the forwarder on each cluster, and the address of the adapter that the forwarder is built against ([env/README.md](env/README.md)) |
| `fixtures/` | The message that authorizes a wrap. Every client must serialize it to the same bytes |
| `scripts/` | `dev.sh` (enters the Nix shell), `ops.sh` (the commands) and the operator scripts (TypeScript) |
| `client/` | The cluster helpers of the operator scripts: the provider, the records of the loader for a program, the events of a transaction, and the metadata account of the IDL. The operator scripts build instructions with the instance of the TypeScript bindings |
| `docs/` | [OPERATIONS.md](docs/OPERATIONS.md) (how to deploy and operate the forwarder), [INTEGRATION.md](docs/INTEGRATION.md) (its events and call segments), [EMERGENCY_MIGRATION.md](docs/EMERGENCY_MIGRATION.md) (the emergency-migrating build, for a flaw in a circuit version) and [DEVNET_DEPLOYMENT.md](docs/DEVNET_DEPLOYMENT.md) (the record of the devnet deployment) |

The program builds against the program crate of the adapter. `Cargo.toml` pins that crate by release tag. The program uses the crate for three purposes:

- `forward_call` takes its caller check from the crate. The check decides who can move the tokens in escrow.
- It uses the upgrade helpers that the adapter shares with its forwarders.
- The emergency-migrating build reads the denylists and the commitment tree root of the adapter from the state account of the adapter.

## Development commands

Run all commands in the Nix dev shell of the repository. The shell pins the Rust, Solana and Anchor versions that the adapter builds with. `./scripts/dev.sh` enters the shell.

| Command | What it does |
|---|---|
| `./scripts/dev.sh shell` / `run <cmd>` | Starts an interactive Nix shell / runs one command in the shell. Both export the local addresses |
| `./scripts/dev.sh fmt` / `clippy` | Format check / lints with the flags of CI |
| `./scripts/dev.sh unit-test` | Runs the Rust unit tests, the tests of the client with all its features, and the tests of the client against both builds of the program |
| `./scripts/dev.sh build-dev` | Development build, with the `dev-config-version` instruction enabled |
| `./scripts/dev.sh build-release` | Production build. It checks that its IDL is the development IDL without the dev-only instruction |
| `./scripts/dev.sh verify-build` | The deterministic solana-verify build |
| `./scripts/dev.sh integration-test [--e2e]` | Runs the integration tests on a local runtime. With `--e2e`, it runs their cases with real proofs on a local runtime. With `E2E_RUNTIME=devnet`, it runs them on a fork of devnet |
| `./scripts/dev.sh test-program [--check]` | Writes (or checks) the deterministic production and development builds that the integration tests load |
| `./scripts/dev.sh typecheck` | Type-checks and format-checks the operator scripts against the types of the production IDL |
| `./scripts/dev.sh script-test` | Runs the operator scripts against a local runtime |
| `./scripts/dev.sh ts-test` | Type-checks and tests the TypeScript bindings (`ts/`). At each deployment and upgrade, the procedure in [docs/OPERATIONS.md](docs/OPERATIONS.md) checks the recorded programs and their reads on devnet |

## Cluster operations

To deploy, initialize, upgrade or operate the forwarder on a cluster, run `./scripts/dev.sh <command> --cluster <localnet\|devnet\|mainnet>`. The commands are `deploy`, `upgrade`, `forwarder <init\|reinitialize>`, `idl-publish` and `status`. [docs/OPERATIONS.md](docs/OPERATIONS.md) gives the procedures.
