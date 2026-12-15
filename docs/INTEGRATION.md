# Integrating with the SPL token forwarder

## Events

The forwarder emits its events in the same way as the adapter emits its own events ([solana-protocol-adapter's `docs/INTEGRATION.md`](https://github.com/anoma/solana-protocol-adapter/blob/main/solana-pa-prototype/docs/INTEGRATION.md)). Each event is an inner instruction whose program is the forwarder, with the same tag, discriminator and Borsh layout as the events of the adapter.

- During the wrap or unwrap call of a settlement, the forwarder emits `Wrapped { token, from, amount: u128 }` and `Unwrapped { token, to, amount: u128 }`. These are the events of the EVM forwarder. `token` is the SPL mint.
- Its own instructions emit these events:
  - `Initialized { version: u64 }`.
  - `OwnershipTransferred { previous_owner, new_owner }`, from `initialize` (from the zero key), `transfer_ownership`, and `renounce_ownership` (to the zero key).
  - `Upgraded { implementation_hash: [u8;32] }`, from `upgrade`, as the `Upgraded` event of the adapter.
  - `initialize` emits `OwnershipTransferred` before `Initialized`, as the initializer of the EVM forwarder does.
- The emergency-migrating build ([EMERGENCY_MIGRATION.md](EMERGENCY_MIGRATION.md)) emits the events of the EVM draft `EmergencyMigratingERC20Forwarder`:
  - `VulnerableLogicRefListed { logic_ref }` and `LogicRefReplaced { previous_logic_ref, new_logic_ref }`, from its `reinitialize`.
  - `Migrated { token, vulnerable_logic_ref, nullifier }`, during the migrate call of a settlement.

A migration moves no tokens. An indexer that adds up the `Wrapped` and `Unwrapped` amounts must not count a migration.

## Accounts of the call segments

Each forwarder instruction that emits an event carries two more accounts. These are the event authority of the forwarder (`["__event_authority"]` under the forwarder) and the address of the forwarder. In a settlement, these two accounts come after the config and the instructions sysvar in the call segment of the forwarder. Thus the segments have these sizes:

- A wrap segment has 10 accounts.
- An unwrap segment has 9 accounts.
- A migrate segment has 7 accounts, plus 3 accounts for each migrated resource.

The client crate (`crates/client`) and the TypeScript package (`ts/`) decode the events and build the segments.
