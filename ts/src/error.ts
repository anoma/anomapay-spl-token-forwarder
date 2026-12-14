// Why an instance could not be made (`BindingsError`), as the EVM bindings'
// `error` module names it, and why a read of one failed (`ContractError`), as
// the Rust crate's (the adapter client's) `contract::Error`.

import type { Address, TransactionError } from "@solana/kit";

import type { ClusterType } from "./addresses.js";

/** JSON text of the values kit's RPC returns, each bigint (which `JSON.stringify` refuses) as its decimal digits. */
const toJson = (value: unknown): string =>
  JSON.stringify(value, (_, v: unknown) => (typeof v === "bigint" ? v.toString() : v));

/** Why an instance could not be made, as the EVM bindings' `BindingsError`. */
export type BindingsErrorDetail =
  /** The genesis hash the RPC transport returned is no known cluster's. */
  | { kind: "ChainIdUnknown" }
  /** The RPC transport returned an error. */
  | { kind: "RpcTransportError"; error: string }
  /** The environment records no deployed forwarder on the cluster. */
  | { kind: "UnsupportedChain"; cluster: ClusterType };

function describeBindings(detail: BindingsErrorDetail): string {
  switch (detail.kind) {
    case "ChainIdUnknown":
      return "The genesis hash returned by the RPC transport is not in the list of known clusters.";
    case "RpcTransportError":
      return "The RPC transport returned an error.";
    case "UnsupportedChain":
      return `The deployment record of the environment has no SPL token forwarder on the chain '${detail.cluster}'.`;
  }
}

export class BindingsError extends Error {
  constructor(
    readonly detail: BindingsErrorDetail,
    options?: ErrorOptions,
  ) {
    super(describeBindings(detail), options);
    this.name = "BindingsError";
  }
}

/** Why a read of an instance failed, as alloy's `contract::Error` for the instances the EVM bindings return. */
export type ContractErrorDetail =
  /** An RPC request failed: retrying may succeed. */
  | { kind: "TransportError"; what: string; error: string }
  /** An account the answer is read from does not exist. */
  | { kind: "AccountMissing"; address: Address }
  /** What the chain holds does not decode. */
  | { kind: "Decode"; what: string; error: string }
  /** A simulated instruction failed. */
  | { kind: "Simulation"; error: TransactionError; logs: readonly string[] };

function describeContract(detail: ContractErrorDetail): string {
  switch (detail.kind) {
    case "TransportError":
      return `The RPC transport returned an error fetching ${detail.what}: ${detail.error}`;
    case "AccountMissing":
      return `the account ${detail.address} does not exist`;
    case "Decode":
      return `${detail.what} does not decode: ${detail.error}`;
    case "Simulation":
      return `the simulation failed: ${toJson(detail.error)}; logs: ${toJson(detail.logs)}`;
  }
}

export class ContractError extends Error {
  constructor(
    readonly detail: ContractErrorDetail,
    options?: ErrorOptions,
  ) {
    super(describeContract(detail), options);
    this.name = "ContractError";
  }
}
