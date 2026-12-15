// Shared OrbitGuard client helpers for the examples (API 402 + MCP server).
// Talks to a deployed OrbitGuard vault on Stellar testnet via Soroban RPC.
import {
  rpc,
  Contract,
  TransactionBuilder,
  Networks,
  Keypair,
  Address,
  nativeToScVal,
  scValToNative,
} from "@stellar/stellar-sdk";

export const RPC_URL =
  process.env.SOROBAN_RPC_URL ?? "https://soroban-testnet.stellar.org";
export const CONTRACT_ID =
  process.env.ORBITGUARD_CONTRACT_ID ??
  "CAAFVRHALNBTNHH22AKYXXNVCAITSWCC4HSF6U3HQRBBPPRD7FNZ4LAE";
export const MERCHANT =
  process.env.ORBITGUARD_MERCHANT ??
  "GDGYUCSL6OJZFOS5EVAGG6K6SXLI2COJCCNNC3XZYN23CW4JMRLWXTF3";
export const XLM = 10_000_000n;
export const explorerTx = (hash) =>
  `https://stellar.expert/explorer/testnet/tx/${hash}`;

export const server = new rpc.Server(RPC_URL);
export const contract = new Contract(CONTRACT_ID);

const addrScVal = (a) => Address.fromString(a).toScVal();

// Read-only view call via simulation. `sourcePublicKey` just needs to be an
// existing testnet account; nothing is submitted.
export async function view(sourcePublicKey, fn, ...args) {
  const account = await server.getAccount(sourcePublicKey);
  const tx = new TransactionBuilder(account, {
    fee: "1000000",
    networkPassphrase: Networks.TESTNET,
  })
    .addOperation(contract.call(fn, ...args))
    .setTimeout(60)
    .build();
  const sim = await server.simulateTransaction(tx);
  if (rpc.Api.isSimulationError(sim)) {
    throw new Error(`${fn} simulation failed: ${sim.error}`);
  }
  return scValToNative(sim.result.retval);
}

export async function getBudget(sourcePublicKey) {
  const [config, spent, remaining, balance] = await Promise.all([
    view(sourcePublicKey, "get_config"),
    view(sourcePublicKey, "get_spent_today"),
    view(sourcePublicKey, "get_remaining_today"),
    view(sourcePublicKey, "balance"),
  ]);
  const toXlm = (stroops) => Number(stroops) / Number(XLM);
  return {
    contract: CONTRACT_ID,
    paused: config.paused,
    per_tx_limit_xlm: toXlm(config.per_tx_limit),
    daily_limit_xlm: toXlm(config.daily_limit),
    spent_today_xlm: toXlm(spent),
    remaining_today_xlm: toXlm(remaining),
    vault_balance_xlm: toXlm(balance),
  };
}

// Pay a merchant through the vault. The contract enforces every guardrail;
// an over-limit / non-allowlisted / paused payment is rejected and no funds
// move. Throws with the contract error code in the message on rejection.
export async function pay(agentKeypair, merchant, amountXlm, memo) {
  const account = await server.getAccount(agentKeypair.publicKey());
  const stroops = BigInt(Math.round(amountXlm * Number(XLM)));
  const tx = new TransactionBuilder(account, {
    fee: "1000000",
    networkPassphrase: Networks.TESTNET,
  })
    .addOperation(
      contract.call(
        "pay",
        addrScVal(agentKeypair.publicKey()),
        addrScVal(merchant),
        nativeToScVal(stroops, { type: "i128" }),
        nativeToScVal(memo, { type: "string" }),
      ),
    )
    .setTimeout(120)
    .build();
  let prepared;
  try {
    prepared = await server.prepareTransaction(tx);
  } catch (err) {
    const code = String(err.message ?? err).match(
      /Error\(Contract, #(\d+)\)/,
    )?.[1];
    throw new Error(
      `payment rejected by OrbitGuard guardrails${code ? ` (contract error #${code})` : ""}: ${err.message ?? err}`,
    );
  }
  prepared.sign(agentKeypair);
  const sent = await server.sendTransaction(prepared);
  if (sent.status === "ERROR") {
    throw new Error(`send failed: ${JSON.stringify(sent.errorResult)}`);
  }
  let result = await server.getTransaction(sent.hash);
  while (result.status === "NOT_FOUND") {
    await new Promise((r) => setTimeout(r, 1500));
    result = await server.getTransaction(sent.hash);
  }
  if (result.status !== "SUCCESS") {
    throw new Error(`transaction ${sent.hash} ended ${result.status}`);
  }
  return { hash: sent.hash, explorer: explorerTx(sent.hash) };
}

export function agentKeypairFromEnv() {
  const secret = process.env.ORBITGUARD_AGENT_SECRET;
  if (!secret) {
    throw new Error(
      "Set ORBITGUARD_AGENT_SECRET to the agent keypair secret (testnet). " +
        "The demo (npm run demo) creates a fresh vault + agent you can reuse.",
    );
  }
  return Keypair.fromSecret(secret);
}
