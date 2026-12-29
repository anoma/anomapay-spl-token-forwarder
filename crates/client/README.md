[![CI](https://github.com/anoma/anomapay-spl-token-forwarder/actions/workflows/ci.yml/badge.svg)](https://github.com/anoma/anomapay-spl-token-forwarder/actions/workflows/ci.yml) [![License](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

# AnomaPay SPL Token Forwarder Bindings

This crate provides [Rust](https://www.rust-lang.org/) bindings to the AnomaPay SPL token forwarder, which is the Solana program in this repository. The bindings for the adapter itself are in [anoma-pa-solana-bindings](https://github.com/anoma/anoma-pa-solana-client).

## Contents of the crate

The crate contains:

- The bindings that Anchor's `declare_program!` generates from the IDLs of the program in `idls/` (module `generated`, one module for each build). They give the id of the program, its accounts, events, constants and errors, and the accounts and arguments of each instruction.
- Builders for the instructions that the program accepts. They use the generated accounts and arguments, and they derive the addresses of the program from the seeds that the IDLs declare.
- The accounts that the submitter of a settlement supplies for each call to the forwarder.
- The instructions that a settlement transaction must carry before the settlement itself.
- Encoders and decoders for the data that the program receives. This data is the message that authorizes a wrap, and the inputs of a wrap, an unwrap and a migration.
- The decoder of the `VulnerableLogicRefs` account of the emergency-migrating build. The IDL does not declare this account.
- The deployment record and the program instances, which the next two sections describe.

The events of the program decode as the generated event types with the `decode_cpi_event` function of the adapter client.

### The deployment record

The deployment record is `deployments.json` (module `addresses`, the name that the bindings of anomapay-erc20-forwarder use). The record works as follows:

- It has one entry for each environment: staging on devnet and production on mainnet-beta.
- For each environment, it names the program on each cluster under the CAIP-2 chain id of the cluster, with the slot of its first deployment. The slot is `null` until the program is deployed.
- The crate reads it with the `DeploymentRecord` of the adapter client.
- `spl_token_forwarder_address(environment, cluster)` returns the program that an environment records on a `solana-cluster-type` `ClusterType`.
- `spl_token_forwarder_deployments_map(environment)` returns every recorded program of the environment, by cluster.
- `Environment` is the type of the adapter client, so one value names an environment to both clients.

### The program at an address

The module `contract` gives the program at an address, as the EVM bindings return the ERC20 forwarder:

- `spl_token_forwarder(rpc, environment)` returns the `SplTokenForwarderInstance` that the environment records on the cluster behind `rpc`. It finds the cluster by its genesis hash.
- `SplTokenForwarderInstance::new(address, rpc)` and `EmergencyMigratingSplTokenForwarderInstance::new(address, rpc)` take any address. `address()` returns that address.
- Each instance answers the reads of the EVM forwarder in snake case: `get_logic_ref`, `get_protocol_adapter`, `owner`, `get_implementation`, and `version`. `get_implementation` gives the hash of the code that the forwarder runs, which is the hash in the `Upgraded` event. Each instance gets `version` by a simulation of the `version` instruction.
- The emergency-migrating instance also answers `is_logic_ref_vulnerable`, `is_nullifier_migrated` and `legacy_forwarder`.
- Each instance builds the instructions of its build at its address.

If the crate cannot make an instance, it returns the `BindingsError` of the module `error` (with `BindingsResult<T>`), as the EVM bindings do. The variants are `ChainIdUnknown`, `RpcTransportError` and `UnsupportedChain`. The reads of an instance fail as the instance calls of alloy fail: they return the `contract::Error` of the adapter client (`TransportError`, `AccountMissing`, `Decode`, `Simulation`).

## Prerequisites

The Nix shell of the repository gives the Rust version that CI uses, so you must install only [Nix](https://nixos.org/):

```sh
curl --proto '=https' --tlsv1.2 -L https://nixos.org/nix/install | sh -s -- --daemon
```

On macOS, remove `-s -- --daemon` from the command. In a checkout of this repository, the commands below run in the Nix shell through `./scripts/dev.sh`. This script turns on the flakes support that the shell needs.

## Usage

### Add the dependency

Each `bindings/v*` tag from `bindings/v0.16.0` on has a release of the crate on crates.io at the version of the tag:

```toml
anomapay-spl-token-forwarder-bindings = "0.16.0"
```

### Build

Run

```sh
./scripts/dev.sh run cargo build -p anomapay-spl-token-forwarder-bindings --all-features
```

### Features

The crate has two features:

- `solana` (on by default) adds everything that needs the Solana SDK:
  - the instruction builders, including those of the emergency-migrating build,
  - the accounts and the preceding instructions of a settlement,
  - the addresses that are derived from the program id,
  - the deployment record.
- `rpc` adds `submitter::SplTokenForwarderCalls` and the instances in `contract`, with their errors in `error`. `SplTokenForwarderCalls` implements the `Forwarder` trait of the adapter client. During a settlement, the adapter client calls it to get the accounts for each call to this forwarder. `rpc` also turns on `solana`.

With `--no-default-features`, the crate keeps these parts, which need only `anchor-lang`:

- the encoders and decoders for the data that the program receives,
- the `VulnerableLogicRefs` decoder,
- the generated bindings.

### Test

To test the crate, run

```sh
./scripts/dev.sh run cargo test -p anomapay-spl-token-forwarder-bindings --all-features
```

The unit tests check the instruction builders, the inputs and the derived addresses:

- Each instruction builder writes the expected bytes and accounts, and matches the IDLs of the program in `idls/`.
- The derived addresses are the addresses that the IDLs declare.
- The byte layout of each input, of the `VulnerableLogicRefs` account and of the accounts that each call receives is correct.

The test in `tests/cross_package_fixture.rs` checks that the crate encodes the message that authorizes a wrap to the bytes in the repository's `fixtures/wrap_message_fixture.json`. The TypeScript package checks the same file. Thus the two packages encode the message to the same bytes.

The parser of the adapter client refuses `deployments.json` if the file has one of these errors. The error message names the entry.

- A chain id that is not the chain id of a known cluster.
- A program id that does not parse.
- A cluster that one environment records two times.

The tests of the deployment record check these properties:

- The unit tests check that the committed record loads, and that the devnet program of staging is the address of the IDLs.
- The tests in `tests/addresses.rs` check that each recorded program is the `FORWARDER_PROGRAM_ID` in the `env/<cluster>.env` of its cluster. They also check that `LEGACY_FORWARDER_PROGRAM_ID` in that file is the `LEGACY_FORWARDER` of the emergency-migrating IDL.

The integration tests of the repository test the reads of the instances against a deployed forwarder. The tests are `crates/integration-test/tests/contract_reads.rs`, and `emergency_migrating.rs` for the emergency-migrating build. In `emergency_migrating.rs`, the `the_typescript_` test also reads the build through the TypeScript package.

At each deployment and upgrade, run `tests/deployed.rs`. It checks that every recorded program exists and is executable on its cluster. It also checks that the instance of the environment on that cluster is at that program:

```sh
HELIUS_DEVNET_URL=<the Helius devnet endpoint> ./scripts/dev.sh run cargo test -p anomapay-spl-token-forwarder-bindings --all-features --test deployed -- --ignored
```
