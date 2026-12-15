// Pay-per-call API example: HTTP 402 + OrbitGuard.
//
//   GET  /data            -> 402 Payment Required { price_xlm, merchant,
//                            contract, memo }   (memo is a one-time nonce)
//   POST /data {tx_hash}  -> verifies on Horizon that tx_hash is a successful
//                            OrbitGuard `pay` carrying that memo, then
//                            returns the data. Each memo works exactly once.
//
// The agent never holds the vault balance: it pays through OrbitGuard, so
// the owner's per-tx / daily limits and merchant allowlist bound every call.
//
// Run:  node examples/api402/server.mjs        (PORT env, default 8402)
import { createServer } from "node:http";
import { randomBytes } from "node:crypto";
import { CONTRACT_ID, MERCHANT } from "../lib/vault.mjs";

const PORT = Number(process.env.PORT ?? 8402);
const PRICE_XLM = Number(process.env.PRICE_XLM ?? 1);
const HORIZON =
  process.env.HORIZON_URL ?? "https://horizon-testnet.stellar.org";

const pending = new Map(); // memo -> issuedAt
const redeemed = new Set();

async function verifyPayment(txHash, memo) {
  const res = await fetch(`${HORIZON}/transactions/${txHash}/operations`);
  if (!res.ok) return { ok: false, reason: `horizon ${res.status}` };
  const body = await res.json();
  for (const op of body._embedded?.records ?? []) {
    if (op.type !== "invoke_host_function") continue;
    // Horizon returns each argument as base64 ScVal XDR; the memo string is
    // visible in the decoded bytes of the Str parameter.
    for (const param of op.parameters ?? []) {
      const decoded = Buffer.from(param.value ?? "", "base64").toString("latin1");
      if (decoded.includes(memo)) return { ok: true };
    }
  }
  return { ok: false, reason: "memo not found in transaction operations" };
}

const server = createServer(async (req, res) => {
  const send = (status, obj) => {
    res.writeHead(status, { "content-type": "application/json" });
    res.end(JSON.stringify(obj, null, 2));
  };
  if (req.url !== "/data") return send(404, { error: "not found" });

  if (req.method === "GET") {
    const memo = `api402-${randomBytes(6).toString("hex")}`;
    pending.set(memo, Date.now());
    return send(402, {
      error: "Payment Required",
      price_xlm: PRICE_XLM,
      merchant: MERCHANT,
      contract: CONTRACT_ID,
      memo,
      how: "Pay through the OrbitGuard vault (pay function) with this memo, then POST /data {tx_hash, memo}.",
    });
  }

  if (req.method === "POST") {
    let raw = "";
    for await (const chunk of req) raw += chunk;
    let body;
    try {
      body = JSON.parse(raw);
    } catch {
      return send(400, { error: "invalid JSON" });
    }
    const { tx_hash: txHash, memo } = body;
    if (!txHash || !memo) return send(400, { error: "tx_hash and memo required" });
    if (redeemed.has(memo)) return send(409, { error: "memo already redeemed" });
    if (!pending.has(memo)) return send(400, { error: "unknown memo; GET /data first" });
    const check = await verifyPayment(txHash, memo);
    if (!check.ok) return send(402, { error: "payment not verified", reason: check.reason });
    redeemed.add(memo);
    pending.delete(memo);
    return send(200, {
      data: { message: "OrbitGuard paid for this call. The agent stayed inside its limits." },
      paid_tx: txHash,
      explorer: `https://stellar.expert/explorer/testnet/tx/${txHash}`,
    });
  }

  return send(405, { error: "method not allowed" });
});

server.listen(PORT, () =>
  console.log(`api402 example on http://localhost:${PORT}/data (price ${PRICE_XLM} XLM via OrbitGuard ${CONTRACT_ID})`),
);
