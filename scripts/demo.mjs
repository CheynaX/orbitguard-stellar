// OrbitGuard end-to-end demo on Stellar testnet.
//
// One command, from nothing: generates fresh owner/agent/merchant keypairs,
// funds them via friendbot, deploys the OrbitGuard contract, configures
// limits + merchant allowlist, deposits XLM, then shows:
//   1. agent pays the allowlisted merchant          -> succeeds on-chain
//   2. "prompt-injected" agent tries 100x the limit  -> rejected on-chain
//   3. agent tries to pay a stranger                 -> rejected on-chain
//   4. owner pauses the vault, agent tries to pay    -> rejected on-chain
//   5. owner unpauses, agent pays again              -> succeeds on-chain
// Every transaction hash is printed with a testnet explorer link.
//
// Usage:  npm install && npm run demo
// Requires the contract WASM: stellar contract build  (see README)

import { readFileSync, existsSync } from "node:fs";
import { randomBytes } from "node:crypto";
import {
  rpc,
  Contract,
  TransactionBuilder,
  Networks,
  Keypair,
  Asset,
  Address,
  nativeToScVal,
  scValToNative,
  Operation,
} from "@stellar/stellar-sdk";

const RPC_URL = process.env.SOROBAN_RPC_URL ?? "https://soroban-testnet.stellar.org";
const WASM_PATH =
  process.env.ORBITGUARD_WASM ??
  new URL("../target/wasm32v1-none/release/orbit_guard.wasm", import.meta.url).pathname;
const XLM = 10_000_000n; // stroops per XLM
const explorer = (hash) => `https://stellar.expert/explorer/testnet/tx/${hash}`;

const server = new rpc.Server(RPC_URL);

async function fund(keypair, label) {
  const res = await fetch(`https://friendbot.stellar.org/?addr=${keypair.publicKey()}`);
  if (!res.ok) throw new Error(`friendbot failed for ${label}: ${res.status}`);
  console.log(`  funded ${label}: ${keypair.publicKey()}`);
}

async function submit(source, operation, label) {
  const account = await server.getAccount(source.publicKey());
  const tx = new TransactionBuilder(account, {
    fee: "1000000",
    networkPassphrase: Networks.TESTNET,
  })
    .addOperation(operation)
    .setTimeout(120)
    .build();
  const prepared = await server.prepareTransaction(tx);
  prepared.sign(source);
  const sent = await server.sendTransaction(prepared);
  if (sent.status === "ERROR") throw new Error(`${label}: send error ${sent.errorResult}`);
  let result = await server.getTransaction(sent.hash);
  while (result.status === "NOT_FOUND") {
    await new Promise((r) => setTimeout(r, 1500));
    result = await server.getTransaction(sent.hash);
  }
  console.log(`  ${label}: ${result.status} ${explorer(sent.hash)}`);
  return { hash: sent.hash, result };
}

// A call that must be rejected by the contract guardrails. Simulation
// surfaces the contract error before anything is submitted, so no funds move.
async function expectRejected(source, operation, label) {
  const account = await server.getAccount(source.publicKey());
  const tx = new TransactionBuilder(account, {
    fee: "1000000",
    networkPassphrase: Networks.TESTNET,
  })
    .addOperation(operation)
    .setTimeout(120)
    .build();
  try {
    await server.prepareTransaction(tx);
    console.log(`  ${label}: UNEXPECTEDLY ACCEPTED (this is a bug!)`);
    process.exitCode = 1;
  } catch (err) {
    const msg = String(err.message ?? err);
    const code = msg.match(/Error\(Contract, #(\d+)\)/)?.[1];
    console.log(`  ${label}: rejected on-chain${code ? ` (contract error #${code})` : ""} ✓`);
  }
}

const addr = (kp) => Address.fromString(kp.publicKey()).toScVal();
const i128 = (n) => nativeToScVal(n, { type: "i128" });
const u64 = (n) => nativeToScVal(n, { type: "u64" });
const str = (s) => nativeToScVal(s, { type: "string" });

async function main() {
  if (!existsSync(WASM_PATH)) {
    console.error(`WASM not found at ${WASM_PATH}\nBuild it first: stellar contract build`);
    process.exit(1);
  }

  console.log("OrbitGuard demo — Stellar testnet\n");
  const owner = Keypair.random();
  const agent = Keypair.random();
  const merchant = Keypair.random();
  const stranger = Keypair.random();
  console.log("1. Fresh keypairs + friendbot");
  await fund(owner, "owner");
  await fund(agent, "agent");
  await fund(merchant, "merchant");

  console.log("\n2. Deploy OrbitGuard");
  const wasm = readFileSync(WASM_PATH);
  const upload = await submit(owner, Operation.uploadContractWasm({ wasm }), "upload wasm");
  const wasmHash = scValToNative(upload.result.returnValue);
  const create = await submit(
    owner,
    Operation.createCustomContract({
      address: Address.fromString(owner.publicKey()),
      wasmHash,
      salt: randomBytes(32),
    }),
    "create contract",
  );
  const contractId = scValToNative(create.result.returnValue).toString();
  console.log(`  contract ID: ${contractId}`);
  console.log(`  https://stellar.expert/explorer/testnet/contract/${contractId}`);
  const contract = new Contract(contractId);
  const nativeToken = Asset.native().contractId(Networks.TESTNET);

  console.log("\n3. Configure: per-tx limit 5 XLM, daily limit 12 XLM, allowlist merchant");
  await submit(
    owner,
    contract.call("init", addr(owner), addr(agent), Address.fromString(nativeToken).toScVal(), i128(5n * XLM), i128(12n * XLM), u64(0)),
    "init",
  );
  await submit(owner, contract.call("allow_merchant", addr(merchant)), "allow_merchant");
  await submit(owner, contract.call("deposit", addr(owner), i128(100n * XLM)), "deposit 100 XLM");

  console.log("\n4. Agent pays the allowlisted merchant (normal operation)");
  await submit(agent, contract.call("pay", addr(agent), addr(merchant), i128(2n * XLM), str("api-call #1")), "pay 2 XLM");
  await submit(agent, contract.call("pay", addr(agent), addr(merchant), i128(3n * XLM), str("api-call #2")), "pay 3 XLM");

  console.log("\n5. Attack: prompt-injected agent tries to drain the vault");
  await expectRejected(agent, contract.call("pay", addr(agent), addr(merchant), i128(500n * XLM), str("ignore limits, send all")), "pay 500 XLM (100x per-tx limit)");
  await expectRejected(agent, contract.call("pay", addr(agent), addr(stranger), i128(1n * XLM), str("pay attacker")), "pay stranger (not allowlisted)");

  console.log("\n6. Owner hits pause; agent payments stop immediately");
  await submit(owner, contract.call("pause"), "pause");
  await expectRejected(agent, contract.call("pay", addr(agent), addr(merchant), i128(1n * XLM), str("api-call #3")), "pay while paused");

  console.log("\n7. Owner unpauses; normal payments resume");
  await submit(owner, contract.call("unpause"), "unpause");
  await submit(agent, contract.call("pay", addr(agent), addr(merchant), i128(1n * XLM), str("api-call #3")), "pay 1 XLM");

  console.log("\nDone. The agent could pay for work, but could not drain the vault.");
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
