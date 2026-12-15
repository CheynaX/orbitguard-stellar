// Agent side of the pay-per-call example.
//
//   ORBITGUARD_AGENT_SECRET=S... node examples/api402/client.mjs
//
// Flow: GET /data -> 402 quote -> check the vault budget -> pay through
// OrbitGuard with the quote memo -> POST the tx hash -> data unlocked.
// If the price were above the owner's per-tx limit (or the merchant were
// not allowlisted), the contract would reject the payment and the agent
// simply could not buy — that is the point of OrbitGuard.
import { agentKeypairFromEnv, getBudget, pay } from "../lib/vault.mjs";

const API = process.env.API402_URL ?? "http://localhost:8402/data";

async function main() {
  const agent = agentKeypairFromEnv();

  const quoteRes = await fetch(API);
  if (quoteRes.status !== 402) {
    console.log("Unexpected status", quoteRes.status, await quoteRes.text());
    return;
  }
  const quote = await quoteRes.json();
  console.log(`402 Payment Required: ${quote.price_xlm} XLM to merchant ${quote.merchant}`);

  const budget = await getBudget(agent.publicKey());
  console.log(
    `Vault budget: remaining today ${budget.remaining_today_xlm} XLM ` +
      `(per-tx limit ${budget.per_tx_limit_xlm}, paused: ${budget.paused})`,
  );
  if (quote.price_xlm > budget.per_tx_limit_xlm) {
    console.log("Price exceeds the owner's per-tx limit — not even attempting payment.");
    return;
  }

  const { hash, explorer } = await pay(agent, quote.merchant, quote.price_xlm, quote.memo);
  console.log(`Paid through OrbitGuard: ${explorer}`);

  const dataRes = await fetch(API, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ tx_hash: hash, memo: quote.memo }),
  });
  console.log(`POST /data -> ${dataRes.status}`);
  console.log(await dataRes.text());
}

main().catch((err) => {
  console.error(err.message ?? err);
  process.exit(1);
});
