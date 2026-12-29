# Operating the SPL token forwarder

The SPL token forwarder holds the wrapped SPL tokens of AnomaPay in escrow. It executes the wrap and unwrap calls that the adapter forwards to it. The forwarder has one authority, the **owner**, which its config PDA records at initialization. The owner upgrades the program and rotates the logic ref. While the adapter is paused, the owner can also close the accounts of the forwarder.

The procedures of the adapter (its deployment, owner, pause and kind tree) are in the [docs/OPERATIONS.md](https://github.com/anoma/solana-protocol-adapter/blob/main/solana-pa-prototype/docs/OPERATIONS.md) of the adapter repository.

## How to run the commands

Run the commands through `./scripts/dev.sh`, which enters the Nix shell. Follow these rules:

- Cluster operations take `--cluster <localnet|devnet|mainnet>`. `scripts/ops.sh` lists every flag.
- Operations on devnet and mainnet go through the RPC provider of the operator. Pass `--url <rpc>` or set `DEVNET_RPC_URL` / `MAINNET_RPC_URL`. There is no default public endpoint.
- The forwarder commands take their parameters as `STF_*` environment variables. `scripts/forwarder.ts` lists them.

## The owner

The `initialize` instruction of the forwarder sets the owner (`STF_OWNER`). The config stores the owner, as the state of the adapter stores the owner of the adapter. The forwarder works as the OwnableUpgradeable and UUPS contracts of the EVM V2 forwarder do:

- The upgrade authority of the forwarder is its own PDA.
- Only the owner can call `upgrade`, `reinitialize`, `transfer_ownership` and `renounce_ownership`.
- The forwarder emits `OwnershipTransferred` and `Upgraded`.

Transfer or renounce the ownership by hand. No command of the repository changes an authority on a live cluster.

## Deploy and initialize

```sh
export STF_LOGIC_REF=<32-byte hex verifying key of the AnomaPay resource logic>
export STF_OWNER=<the owner's pubkey>
export STF_TOKEN_MINT=<base58 mint>          # optional: also creates the mint's escrow ATA
./scripts/dev.sh deploy --cluster devnet     # publishes the IDL, then initializes
```

A first deploy reads the path of the forwarder keypair from the uncommitted file `env/<cluster>.keys.env` ([env/README.md](../env/README.md)).

On devnet and mainnet, `deploy` publishes the IDL of the forwarder before `initialize`. Only the upgrade authority can write the canonical metadata accounts of the program, and `initialize` gives the upgrade authority to the program. Thus the IDL account keeps the IDL that the deploy published. On localnet, `deploy` publishes no IDL.

The upgrade authority of the program, the deployer, initializes the config, as the EVM proxy runs its initializer at deployment. No other signer can initialize it. The initialization gives the upgrade authority to the PDA of the program.

The config pins three values:

- the program id of the adapter (`env/<cluster>.env`),
- the logic ref,
- the owner.

The forwarder executes a wrap only when the adapter forwards it for a resource that carries that logic ref.

One escrow authority, a PDA of the forwarder, owns the escrow of every mint. The escrow of a mint is the associated token account of the authority and the mint. The EVM forwarder holds every token at its own address in the same way. `forwarder init` with `STF_TOKEN_MINT` creates the escrow account of a mint. Run the same command later to add more mints.

## Record and check a deployment

The deployment record of the client, `crates/client/deployments.json`, names the program that each environment runs on each cluster. Staging runs on devnet and production on mainnet-beta. The record also gives the slot of the first deployment, which is `null` until the program is deployed. The clients find the forwarder of a cluster in this record.

After a first deployment, write its slot into its entry. Then check the recorded programs and their reads with the Helius endpoint:

```sh
HELIUS_DEVNET_URL=<the Helius devnet endpoint> ./scripts/dev.sh run cargo test -p anomapay-spl-token-forwarder-bindings --all-features --test deployed -- --ignored
HELIUS_DEVNET_URL=<the Helius devnet endpoint> ./scripts/dev.sh run npm --prefix ts run test:deployed
```

Run the same checks after every upgrade.

## Nonce bitmaps

A bitmap account protects wraps against replay. There is one bitmap for each user and each word of 256 nonces. The submitter must create the bitmap before the wrap:

1. The adapter forwards no signer to the forwarder, so the forwarder cannot create the bitmap account during a wrap.
2. The submitter creates it with the permissionless `init_nonce_bitmap` instruction. Any account can pay.
3. If the bitmap of the word exists, `init_nonce_bitmap` does nothing. Thus a submitter can send it with every wrap and does not need to read the chain first.
4. If the bitmap does not exist, the wrap fails with `NonceBitmapMissing`.

The `init_nonce_bitmap` instruction fits in the settlement transaction itself. It comes after the ed25519 instructions that the wrap inputs point at. The `settlement_calls` function of the client builds the transaction in this order.

## Rotating the logic ref

The logic ref changes each time the resource circuit is rebuilt. Rotate it as the EVM forwarder rotates its logic ref: the owner upgrades the proxy to an implementation whose `reinitializer(n)` writes the new ref.

The config of the forwarder records the version at which it was last initialized. `reinitialize` writes the new ref only while that version is below the `CONFIG_VERSION` of the build. Then it records `CONFIG_VERSION`, so each build rotates the ref one time.

To rotate the ref, do these steps:

1. Make a new build that raises `CONFIG_VERSION` by one.
2. With the wallet of the owner, upgrade the program in place.
3. With the wallet of the owner, run `reinitialize`.

```sh
./scripts/dev.sh upgrade --cluster <c>                                                                # owner wallet
STF_LOGIC_REF=<new 32-byte hex verifying key> ./scripts/dev.sh forwarder reinitialize --cluster <c>   # owner wallet
```

The rotation does not change the escrow or the nonce bitmaps. The instruction emits `Initialized` with the new version, as the reinitializer of OpenZeppelin does. Read the new ref from the config account.

Resources that were wrapped under the previous ref leave through the new ref. This works when the kind tree of the adapter lists the previous version as an alias of the new version (anoma/risc0-kind-trees ADR-0008, rule R2). A transaction then converts each resource into a resource under the new ref, and that resource can unwrap. The adapter must first install the root of that tree, through its `set_kind_tree_root` instruction (its `set-kind-tree-root` command). Until then, the resources stay in escrow and cannot unwrap or convert.

## Checking a devnet deployment with a wrap and an unwrap

`./scripts/dev.sh integration-test --e2e` settles wraps, unwraps and a transfer between shielded owners with real proofs (`crates/integration-test/tests/wrap_unwrap.rs`). The queue proves them (`QUEUE_BASE_URL`, `QUEUE_AUTH_TOKEN`), or this machine proves them (`E2E_PROVER=local`).

By default, the command runs on a local runtime. There, the Groth16 verifier of devnet checks the proofs. The test deploys the forwarder and initializes it for the logic ref that the tests build.

With `E2E_RUNTIME=devnet` and `DEVNET_RPC_URL`, the command runs on a fork of devnet. It uses the forwarder and the adapter that run on devnet, and the state that they hold. First, it checks that the devnet forwarder serves the devnet adapter and that logic ref.

Its cases of the owner operations (the upgrade and `reinitialize` of the emergency migration) run on the forwarder of devnet in the fork. The keypair of the owner at `E2E_OWNER` signs them. Thus they rehearse the operations on the state of devnet, but nothing reaches devnet.

## Upgrading the forwarder

Upgrade the forwarder in place, as the proxy of the EVM forwarder is upgraded through `upgradeToAndCall`. The program id, the config, the escrow and the nonce bitmaps stay.

The owner upgrades the forwarder with `./scripts/dev.sh upgrade --cluster <c>`. This command writes the new build to a buffer and calls the `upgrade` instruction of the forwarder. Before `initialize`, the wallet of the deployer is still the upgrade authority, so the command upgrades through the loader. `--prebuilt` ships the deterministic build of `verify-build`.

A release that changes an account layout must ship two more items:

- Owner-only migration instructions, which run one time, right after the upgrade. They are the counterpart of the call that the EVM owner passes to `upgradeToAndCall`.
- A test that runs the upgrade path from the previous build.

## After a flaw in a circuit version

A circuit version of the transfer resource can have a flaw that lets false proofs pass. Then the owner of the adapter denies its logic ref, and the owner of the forwarder upgrades the forwarder to the emergency-migrating build. The resources with that logic ref can then migrate to a fixed version without a movement of tokens. [EMERGENCY_MIGRATION.md](EMERGENCY_MIGRATION.md) gives the procedure and its limits.

## Retiring the forwarder

Retirement closes accounts permanently, so do it by hand on a live cluster.

The closing instructions recover the rent of accounts that EVM storage does not have, so they have no EVM counterpart. Only the owner can call them, and the owner can already replace the code of the program. Each closing instruction refuses to run while the adapter is not paused.

When the adapter is paused, the owner signs these instructions in this order:

1. `close_nonce_bitmaps_batch` over every nonce bitmap that the forwarder owns. This ends the replay protection of wraps. The forwarder cannot be initialized again, because its upgrade authority is its own PDA.
2. `close_escrow` for the escrow of each mint. It moves the tokens of the escrow to a token account that the owner names, and closes the escrow.
3. `close_config`. This also ends the ownership of the forwarder: without a config, `upgrade` and `reinitialize` cannot run.

The program stays on chain, and its upgrade authority stays its own PDA.
