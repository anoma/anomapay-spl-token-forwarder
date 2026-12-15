# Program addresses and keypairs

The files in this directory give the addresses that the forwarder build reads at compile time. The scripts export the five variables below from these files.

The forwarder and the adapter crate that it builds against read their addresses at compile time:

- `FORWARDER_PROGRAM_ID`: the `declare_id!` of the forwarder.
- `PROTOCOL_ADAPTER_PROGRAM_ID`: the `declare_id!` of the adapter crate.

The adapter crate also reads the verifier router and selector that its build compiles in:

- `RISC_ZERO_VERIFIER_ROUTER` and `RISC_ZERO_VERIFIER_SELECTOR`. These are the values that `env/<cluster>.env` in the adapter repository gives to the adapter of that cluster.

The emergency-migrating build also reads one more address:

- `LEGACY_FORWARDER_PROGRAM_ID`: the legacy SPL token forwarder of the cluster. The build also migrates the resources of that forwarder, as the EVM draft takes the legacy ERC20 forwarder of the chain. If the cluster has no legacy forwarder, the value is the zero key (`11111111111111111111111111111111`).

## Files

- `localnet.env`: the addresses on a local runtime, where the tests load the forwarder and the adapter.
- `<cluster>.env` (`devnet.env`, and `mainnet.env` from the first mainnet deploy): the forwarder that is deployed to that cluster. The file also gives the adapter of the same cluster, which the forwarder is initialized with.

## The program keypair

Do not commit the keypair of the forwarder. The keypair is necessary only to create the program at its address, on its first deploy to a cluster. Upgrades use the address. Each operator writes the keypair path in the uncommitted file `<cluster>.keys.env`:

```
FORWARDER_PROGRAM_KEYPAIR=/path/outside/the/repository/spl_token_forwarder-keypair.json
```

A deploy refuses a keypair if its address is not the forwarder address in `<cluster>.env`.
