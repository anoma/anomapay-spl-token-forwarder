# Emergency migration

The emergency-migrating build of the forwarder keeps the forwarder usable after someone finds a flaw in a circuit version of the AnomaPay transfer resource. Such a flaw lets false proofs pass. It can be, for example, in the circuit code or in the RISC Zero version that the circuit uses. The build is the `emergency-migrating` Cargo feature ([`programs/spl-token-forwarder/src/emergency_migrating.rs`](../programs/spl-token-forwarder/src/emergency_migrating.rs)). It is the port of the draft `EmergencyMigratingERC20Forwarder` of [anoma/anomapay-erc20-forwarder](https://github.com/anoma/anomapay-erc20-forwarder/tree/next) (`contracts/src/draft/`), whose `docs/emergency-migration.md` describes the same mechanism for the ERC20 forwarder. Like the EVM draft, no script deploys it.

This document lists the cases in which the forwarder moves to a new circuit version. For each case, it says how the resources move. Then it describes the build.

## Terms

- **Circuit version**: one build of the transfer resource's logic circuit, named by its logic ref (its verifying key).
- **Active version**: the circuit version the forwarder's config accepts.
- **Deprecated version**: a circuit version the kind trees list as an alias of the active one. Its resources convert into resources of the active version.
- **Vulnerable logic ref**: the logic ref of a circuit version with a flaw. The adapter denies it on both of its denylists, and the forwarder lists it.
- **Legacy-forwarder resource**: a resource with the cluster's legacy SPL token forwarder in its label, whose balances moved to this forwarder. No cluster has one: `LEGACY_FORWARDER_PROGRAM_ID` is the zero key in every `env/<cluster>.env`.
- **Soft migration**: a transaction that consumes resources of a deprecated version and creates resources of the active version, through the kind tree.
- **Emergency migration**: a transaction that creates resources of the active version for resources with a vulnerable logic ref. The adapter does not consume the old resources; the forwarder records their nullifiers, and the tokens stay in escrow.

## Cases

The examples name circuit versions with letters, in release order. Each case starts from the same state:

- **A**: a deprecated version.
- **B**: the active version.
- **C**: the version that the forwarder moves to.
- **D**: the version after C, only in [A second incident](#a-second-incident).

### Voluntary upgrade

No circuit version has a flaw. C improves B. This case needs no emergency migration. It is the rotation in [OPERATIONS.md](OPERATIONS.md) ("Rotating the logic ref"):

1. The kind trees release C with B as its alias.
2. The owner of the adapter stores the new kind tree root.
3. The owner of the forwarder upgrades the forwarder to a build that raises `CONFIG_VERSION`.
4. The owner of the forwarder calls its `reinitialize` with the logic ref of C.
5. The owners of resources of A and B soft-migrate them to C.

After an incident, every later build must keep the emergency migration, because the resources with a listed logic ref have no other way out. A voluntary upgrade then also uses an emergency-migrating build, whose `reinitialize` lists at least one vulnerable logic ref.

### Upgrade after a flaw

Each incident follows these steps:

1. The owner of the protocol adapter pauses it (the adapter's `pause`). The adapter then settles no transaction.
2. The owner of the adapter denies each vulnerable logic ref with `deny_logic_refs`, on both denylists (`consumed: true` and `consumed: false`).
3. The owner of the forwarder upgrades it in place to the emergency-migrating build. To do this, the owner writes the build to a buffer and calls the `upgrade` of the forwarder. No script builds or deploys this build, as no script deploys the EVM draft.
4. The owner of the forwarder calls its `reinitialize` with the logic ref of C and the vulnerable logic refs. [Which resources can emergency-migrate](#which-resources-can-emergency-migrate) says which logic refs to list. The owner pays the rent of the list.

   C has no flaw and has the migrate call. Only a circuit with the migrate call can start an emergency migration. So if the active version has no migrate call, the forwarder must move to a version that has one. This is true even if the active version has no flaw.
5. The kind trees release C as the active version. They keep a vulnerable version listed as deprecated. But no transaction can use its rows, because the adapter denies its logic ref. The owner of the adapter stores the new kind tree root. If B has no flaw, the owner deprecates its logic ref.
6. The owner of the adapter unpauses it.
7. Resource owners emergency-migrate their resources with a vulnerable logic ref, and soft-migrate their resources of a deprecated version.

`reinitialize` must list at least one logic ref. It checks that the adapter denies each listed logic ref on both denylists, and the logic ref of C on neither. It emits `VulnerableLogicRefListed` for each listed ref, `LogicRefReplaced` when the logic ref changes, and `Initialized` with the build's `CONFIG_VERSION`, one more than the production build's.

The cases differ in the circuit versions with the flaw:

| Flaw in | C | The adapter denies | `reinitialize` lists | Soft migration | Emergency migration |
| --- | --- | --- | --- | --- | --- |
| B, the active version | fixes B | B | B | A | B |
| A, a deprecated version | adds the migrate call to B | A | A | B | A |
| A and B, for example through a RISC Zero version that both use | fixes A and B | A and B | A and B | none | A and B |

If more deprecated versions have the flaw, the adapter denies each of them, and `reinitialize` lists them too.

### A second incident

After an incident, C is active and has the migrate call. `reinitialize` runs only once per build, so each later incident needs an upgrade to a new emergency-migrating build whose `CONFIG_VERSION` is one more again. If a later flaw is in C, the owner follows the steps of [Upgrade after a flaw](#upgrade-after-a-flaw) with D, which fixes C.

If a later flaw is only in a deprecated version, for example A, C stays active. Then the owner upgrades the forwarder, and calls `reinitialize` with the logic ref of C and the list with A. `reinitialize` can keep the logic ref. The logic refs of the first incident stay listed, so their resources can still emergency-migrate to the active version.

### Flaws that the forwarder cannot handle

- **A flaw in the RISC Zero verifier or in the compliance circuit.** It lets false proofs pass for every circuit. The owner of the adapter upgrades the adapter to a build without the flaw. An emergency migration does not help. The flaw can be in a RISC Zero version that circuit versions of the forwarder also use. Then the owner also follows the steps of [Upgrade after a flaw](#upgrade-after-a-flaw).
- **A flaw in the circuit of another application.** The owner of that application handles it. This forwarder must not list its logic ref (see [Which resources can emergency-migrate](#which-resources-can-emergency-migrate)).

## Emergency migration transactions

An emergency migration transaction consumes one ephemeral resource of the active version, which is called the trigger. It creates resources of the active version for the same total quantity. For each migrated resource, the trigger's logic proves that the commitment tree at a given root contains the resource's commitment, and computes the resource's nullifier. One signature of the resource owner over the action tree root authorizes all resources of the batch. So all of them must have the same authorization key.

The AnomaPay resource's emergency-migrating logic is this logic: the `emergency_migrating_transfer_*` crates of [anoma/anomapay-solana-resource](https://github.com/anoma/anomapay-solana-resource), the port of the ERC20 resource's `anomapay_emergency_migrating_erc20_*`. The integration test `a_migration_recovers_the_wrapped_tokens` runs a full incident with this logic:

1. a wrap under the transfer logic,
2. the denial,
3. the upgrade and `reinitialize`,
4. a migration that this logic proves,
5. the unwrap of the migrated resource.

The trigger's external call carries the forwarder instruction data `OP_MIGRATE` (2) followed by the Borsh encoding of

```rust
struct MigrateInput {
    token_mint: Pubkey,         // The mint in the label of the migrated resources.
    quantity: u64,              // The batch's total quantity, which the trigger's logic checks.
    entries: Vec<MigrateEntry>,
}

struct MigrateEntry {
    nullifier: [u8; 32],             // The nullifier of the resource.
    commitment_tree_root: [u8; 32],  // The commitment tree root that the resource is proven against.
    vulnerable_logic_ref: [u8; 32],  // The logic ref of the resource.
    forwarder: Pubkey,               // The forwarder in the resource label.
}
```

The client crate encodes this input (`encode_migrate_forwarder_input`).

The account segment of the call has `7 + 3 × entries` accounts (`forwarder_migrate_num_accounts`), and the call of the trigger commits this number. The segment contains these accounts, in this order:

1. the segment head of the forwarder,
2. the state account of the adapter,
3. the vulnerable logic refs of the forwarder,
4. for each entry: the root marker and the nullifier marker of the adapter, and the migration record of the entry.

The adapter forwards no signer to a forwarder, so the forwarder cannot create an account during the call. Thus the permissionless `init_migration_record` instruction creates the migration record of each entry before the call, as for the nonce bitmap of a wrap. The `settlement_calls` function of the client puts this instruction in the settlement transaction.

Before it reads the first entry, the forwarder checks that both denylists of the protocol adapter still contain every vulnerable logic ref that it lists. Then, for each entry, it checks that:

- the forwarder in the resource label is this forwarder or the legacy forwarder of the cluster,
- the forwarder lists the logic ref as vulnerable,
- the root is a historical root of the adapter, as the adapter's own check for a consumed resource decides it (`protocol_adapter::root::is_root_valid`),
- the adapter's marker of the nullifier, at its derived address, is not the adapter's: the adapter did not consume the resource,
- the forwarder did not migrate the resource before.

The forwarder records each nullifier before it reads the next entry, so a batch that contains one resource two times fails. It emits `Migrated` for each entry. An emergency migration moves no tokens, so an indexer that adds up the `Wrapped` and `Unwrapped` amounts must not count it as a deposit.

## Why any historical root works

The root check ties the resource to the adapter's commitment tree. Without it, a prover could build a Merkle tree around a resource that never existed. Any historical root of the adapter is enough, and the forwarder stores no root of its own:

- After the denial, no transaction can create a resource with the vulnerable logic ref, so no root contains one that an earlier root does not.
- The nullifier checks stop a second use of a resource, whichever root its proof uses.

The backend can therefore prove against the adapter's latest root.

## Which resources can emergency-migrate

The forwarder keeps its address when it is upgraded, so the label `sha256(forwarder, mint)` of its resources is the same for every circuit version. The logic ref is different, and it is part of the resource kind.

The forwarder must emergency-migrate only resources whose tokens it holds, not every resource whose logic ref the adapter denies. So an entry must meet two conditions:

- **The label names this forwarder or the legacy forwarder of the cluster.** Anyone can deploy a program that acts as a forwarder, and a resource with that program in its label can have any quantity. The forwarder holds the tokens of its own resources and of legacy-forwarder resources, because the balances of the legacy forwarder moved to it. The build takes the legacy forwarder from `env/<cluster>.env` (`LEGACY_FORWARDER_PROGRAM_ID`), the zero key on a cluster without one, where it accepts only its own resources.
- **The forwarder lists the logic ref.** `reinitialize` adds the logic refs that the owner passes, and nothing removes them. The owner must list only circuit versions of this forwarder and the logic ref of the legacy forwarder. All applications share the denylists of the adapter. A resource with the denied logic ref of another application can have the label of this forwarder and any quantity. An emergency migration of that resource would create resources for tokens that the forwarder does not hold.

## Why the adapter must deny the vulnerable logic ref

The logic ref must be on both denylists. To deprecate it is not enough, because that adds it only to the denylist for created resources. An emergency migration does not consume the resource at the adapter; the forwarder records its nullifier.

Without the entry in the denylist for consumed resources, two problems occur:

- The resource owner could also consume the resource at the adapter, for example to soft-migrate it.
- A transaction that uses the flaw could add the nullifier of the resource of another owner to the nullifier set of the adapter. That resource could then not emergency-migrate.

Without the entry in the denylist for created resources, a transaction that uses the flaw could still create resources with the vulnerable logic ref. These resources could emergency-migrate too.

 The adapter has no instruction that removes a denylist entry. If an upgrade of the adapter removes one, every emergency migration fails until the owner denies the logic ref again.

## Limits

- **No amount check.** The tokens stay in escrow, so the balance check of wrap and unwrap cannot check an emergency migration. The logic of the trigger must make sure that the created resources match the migrated resources. It must check the same token, the total quantity, and the signature of the owner over the action tree root. That signature covers the commitments of the created resources. If the logic does not check this, an emergency migration can create resources for tokens that the forwarder does not hold.
- **The owner chooses the list.** The forwarder cannot check on chain that it holds the tokens of the resources with a listed logic ref. No instruction removes a listed logic ref (see [Which resources can emergency-migrate](#which-resources-can-emergency-migrate)).
- **Resources that an attacker created or stole can emergency-migrate.** Nobody can tell them from correct resources: resources are private, and a transaction that uses the flaw looks correct on chain. An earlier root would exclude them. But the choice of that root needs the start of the attack, which is usually unknown. That root would also block every correct resource created after it. Because nobody can tell the blocked resources apart, their tokens could not be returned fairly either.
- **Soft migration carries a flaw into the active version.** A deprecated version can have a flaw. Until the adapter denies it, resources that an attacker created or stole with the flaw can soft-migrate to the active version. Nobody can tell them from correct resources of the active version.
- **No replacement of withdrawn tokens.** If someone used the flaw to unwrap tokens, the escrow holds fewer tokens than the resources represent. Unwraps then succeed in the order they execute until the escrow does not hold enough tokens, and the unwraps after that fail.
- **Consumed resources cannot emergency-migrate.** A resource whose nullifier the adapter holds cannot emergency-migrate. This includes resources whose nullifier an attacker added with the flaw.
- **A batch fits one settlement.** Each entry adds three accounts to the call's segment, and the call commits the segment's size as a `u8`.

## Notes on the build

- The build is a Cargo feature of the forwarder program, not a separate program. An upgrade on Solana replaces the code of a program at its address, as the upgrade of the EVM proxy replaces its implementation. `dev.sh test-program` writes it for the integration tests (`crates/integration-test/tests/emergency_migrating.rs`); `dev.sh typecheck` checks its IDL (`crates/client/idls/emergency_migrating_spl_token_forwarder.json`).
- Its `CONFIG_VERSION` is one more than the production build's, as the EVM draft's `reinitializer(2)` is one more than `ERC20Forwarder.initialize`'s version. `reinitialize` is owner-only: if the owner does not call it right after the upgrade, nobody else can choose the logic ref and the list.
- Its `reinitialize` replaces the production build's, which takes only a logic ref; the EVM draft's `reinitialize` likewise has the vulnerable list.
- The production build accepts no `Migrate` call (`UnknownOperation`), as the EVM `ERC20Forwarder`'s call type has no `Migrate`.
