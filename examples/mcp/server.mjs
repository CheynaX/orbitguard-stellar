// Minimal MCP (Model Context Protocol) server for OrbitGuard, stdio transport,
// zero extra dependencies — plain JSON-RPC 2.0, newline-delimited.
//
// Tools:
//   get_budget  -> vault limits, spent/remaining today, balance, paused
//   pay         -> pay an allowlisted merchant through the vault
//                  (contract guardrails reject anything out of policy)
//
// Configure in an MCP client (Claude Code / Cursor / ...):
//   {
//     "mcpServers": {
//       "orbitguard": {
//         "command": "node",
//         "args": ["examples/mcp/server.mjs"],
//         "env": { "ORBITGUARD_AGENT_SECRET": "S..." }
//       }
//     }
//   }
// Optional env: ORBITGUARD_CONTRACT_ID, ORBITGUARD_MERCHANT, SOROBAN_RPC_URL.
import { createInterface } from "node:readline";
import {
  agentKeypairFromEnv,
  getBudget,
  pay,
  MERCHANT,
} from "../lib/vault.mjs";

const agent = agentKeypairFromEnv();

const TOOLS = [
  {
    name: "get_budget",
    description:
      "Check the OrbitGuard vault budget: per-tx and daily limits, spent and remaining today, vault balance, paused state. Call before paying.",
    inputSchema: { type: "object", properties: {}, additionalProperties: false },
  },
  {
    name: "pay",
    description:
      "Pay a merchant through the OrbitGuard vault on Stellar testnet. The contract enforces the owner's per-tx limit, daily limit, merchant allowlist, expiry and pause state; out-of-policy payments are rejected and no funds move.",
    inputSchema: {
      type: "object",
      properties: {
        amount_xlm: { type: "number", description: "Amount in XLM" },
        merchant: {
          type: "string",
          description: "Merchant Stellar address (defaults to the configured merchant)",
        },
        memo: { type: "string", description: "Short payment memo / reason" },
      },
      required: ["amount_xlm"],
      additionalProperties: false,
    },
  },
];

async function callTool(name, args = {}) {
  if (name === "get_budget") {
    return await getBudget(agent.publicKey());
  }
  if (name === "pay") {
    const merchant = args.merchant ?? MERCHANT;
    const result = await pay(
      agent,
      merchant,
      Number(args.amount_xlm),
      String(args.memo ?? "mcp payment"),
    );
    return { paid_xlm: Number(args.amount_xlm), merchant, ...result };
  }
  throw new Error(`unknown tool: ${name}`);
}

const send = (obj) => process.stdout.write(JSON.stringify(obj) + "\n");

const rl = createInterface({ input: process.stdin });
rl.on("line", async (line) => {
  if (!line.trim()) return;
  let msg;
  try {
    msg = JSON.parse(line);
  } catch {
    return;
  }
  const { id, method, params } = msg;
  try {
    if (method === "initialize") {
      send({
        jsonrpc: "2.0",
        id,
        result: {
          protocolVersion: params?.protocolVersion ?? "2024-11-05",
          capabilities: { tools: {} },
          serverInfo: { name: "orbitguard", version: "0.1.0" },
        },
      });
    } else if (method === "notifications/initialized") {
      // no response
    } else if (method === "tools/list") {
      send({ jsonrpc: "2.0", id, result: { tools: TOOLS } });
    } else if (method === "tools/call") {
      const result = await callTool(params.name, params.arguments);
      send({
        jsonrpc: "2.0",
        id,
        result: {
          content: [{ type: "text", text: JSON.stringify(result, null, 2) }],
        },
      });
    } else if (method === "ping") {
      send({ jsonrpc: "2.0", id, result: {} });
    } else if (id !== undefined) {
      send({
        jsonrpc: "2.0",
        id,
        error: { code: -32601, message: `method not found: ${method}` },
      });
    }
  } catch (err) {
    send({
      jsonrpc: "2.0",
      id,
      result: {
        content: [{ type: "text", text: String(err.message ?? err) }],
        isError: true,
      },
    });
  }
});
