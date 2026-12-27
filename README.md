# OrbitGuard — a spending-limit vault for AI agents on Stellar

**x402 lets agents pay. OrbitGuard makes sure they can't drain you.**

Built solo by **Bos Bao (BosBa0)** from Kediri, Indonesia, for Stellar Hacks. **Try it in 1 minute:** open the live dashboard below to see the vault rules on testnet, then watch the 86-second video of an agent payment being allowed inside the limit and rejected outside it.

AI agents increasingly pay for APIs and services on their own — but handing an
agent a funded private key means one prompt injection or one buggy loop can
empty the wallet. OrbitGuard is a Soroban vault that sits between the agent
and the money: the owner deposits XLM and sets the rules on-chain, and the
agent can only spend inside them.

**▶ [Video demo (86 seconds)](https://youtu.be/eygB1iOW3cg)** ·
**[Live dashboard](https://cheynax.github.io/orbitguard-stellar/)** ·
**[Contract on testnet explorer](https://stellar.expert/explorer/testnet/contract/CAAFVRHALNBTNHH22AKYXXNVCAITSWCC4HSF6U3HQRBBPPRD7FNZ4LAE)**

> **Proof at a glance (all live on Stellar testnet):**
> contract `CAAFVRHA…Z4LAE` deployed and funded with 100 XLM ·
> agent pays allowlisted merchant 2 XLM
> ([tx 5a96e716…](https://stellar.expert/explorer/testnet/tx/5a96e7162747c2f39050d98c295849e2fda893346beeb2ce2a1d86f980a32af5)) ·
> agent buys an HTTP 402 API call through the vault
> ([tx 8c5363c9…](https://stellar.expert/explorer/testnet/tx/8c5363c90cf132b88fac528377fe1406aa8e6eae6ad8b1912653f228376d1daf)) ·
> over-limit / stranger / paused payments rejected by the contract
> (errors #7 / #6 / #5, no funds move) ·
> 16/16 unit tests cover every rejection path (`cargo test`) ·
> full scenario from a clean clone in one command (`npm install && npm run demo`) ·
> MCP `get_budget`/`pay` tools + HTTP 402 example + read-only dashboard included below.

## How it works

```
 Owner ──deposit + set rules──▶ ┌──────────── OrbitGuard vault ────────────┐
                                │  per-tx limit · daily limit · allowlist  │
 Agent ──pay(merchant, amt)───▶ │  expiry · pause · revoke · audit events  │ ──▶ Merchant
                                └──────────────────────────────────────────┘
 Owner ──pause / revoke / withdraw (any time)──▶ vault
```

Every `pay` call is checked on-chain, in order:

1. Caller is the registered agent (and it has not been revoked)
2. Vault is not paused and not expired
3. Merchant is on the owner's allowlist
4. Amount ≤ per-transaction limit
5. Amount ≤ remaining daily budget (resets each UTC day)
6. Vault balance covers it

If any check fails, the transaction is rejected by the contract and no funds
move. Every action emits an on-chain event (`Paid`, `Deposited`,
`PauseUpdated`, …), so the agent's full spending history is auditable by
anyone.

### Threat model

| Threat | What happens with OrbitGuard |
| --- | --- |
| Prompt-injected agent tries to send everything to an attacker | Merchant not allowlisted → rejected; amount over per-tx limit → rejected |
| Agent key leaks | Attacker is still bound by limits + allowlist; owner revokes the agent in one transaction |
| Runaway loop paying per call | Daily limit caps total damage; owner pauses instantly |
| Merchant turns malicious | Owner removes it from the allowlist; past payments are in the event log |
| Owner wants out | `withdraw` returns funds at any time; agent never custodies the balance |

### Policy presets

| Preset | Per-tx | Daily | Use case |
| --- | --- | --- | --- |
| Hobby | 1 XLM | 5 XLM | Personal agent, cheap APIs |
| Production | 25 XLM | 200 XLM | Pay-per-call data/compute APIs |
| Strict | 0.5 XLM | 2 XLM | Untrusted prompts, public-facing agents |

## Live on Stellar testnet

- **Contract ID:** `CAAFVRHALNBTNHH22AKYXXNVCAITSWCC4HSF6U3HQRBBPPRD7FNZ4LAE`
  ([explorer](https://stellar.expert/explorer/testnet/contract/CAAFVRHALNBTNHH22AKYXXNVCAITSWCC4HSF6U3HQRBBPPRD7FNZ4LAE))
- **Owner:** `GDP7SCFYMLG6WHF5P3HVUSU3MJRDBDQ5COIFKAPRQ6K63UJFUAXKJSF2`
- **Agent:** `GBTUPTGVKHEWIGIF4LAGIRRM2OQBEWFVZW5HJTDS2AH34K7ZK7Q2QD3A`
- **Merchant:** `GDGYUCSL6OJZFOS5EVAGG6K6SXLI2COJCCNNC3XZYN23CW4JMRLWXTF3`
- **WASM sha256:** `2584f6e8bd7f32c0f14069c0d17aee535247bc1dc02d01c860c53cc4809d1e7d`

| Action | Transaction |
| --- | --- |
| Upload WASM | [94ca2cf734…](https://stellar.expert/explorer/testnet/tx/94ca2cf7347e8f99d6abb1802b8433332e5073677ab75d538b36c3124f50b5b3) |
| Deploy contract | [7303d06fb5…](https://stellar.expert/explorer/testnet/tx/7303d06fb5ba6c3f8ad5589834effb56ed318b90ce7a49c5db3f6b1fc7b35587) |
| Init (per-tx 5 XLM, daily 12 XLM) | [41394d6c86…](https://stellar.expert/explorer/testnet/tx/41394d6c868b69d841d7f4b8af4d33ce9e0668d53fa1d04d5411bdb4cdf93bcf) |
| Allowlist merchant | [6ae8a0b0c2…](https://stellar.expert/explorer/testnet/tx/6ae8a0b0c2f4eb4cb0b37cd8dc4316725b3eeed39fc9959ab309918724021de0) |
| Deposit 100 XLM | [a88fcfe2b5…](https://stellar.expert/explorer/testnet/tx/a88fcfe2b5ef08b6cdaacf357cb2ca852317c507ad5211ec5c1b5a7bfc9c5e21) |
| Agent pays merchant 2 XLM | [5a96e71627…](https://stellar.expert/explorer/testnet/tx/5a96e7162747c2f39050d98c295849e2fda893346beeb2ce2a1d86f980a32af5) |
| Agent pays merchant 3 XLM | [7b57637f83…](https://stellar.expert/explorer/testnet/tx/7b57637f832902f73087378ea0a8f40d760561347f2008d9d6ecbaf22942f5cb) |
| Owner pause | [2570c4d08a…](https://stellar.expert/explorer/testnet/tx/2570c4d08ae9c0915bf3b0b82cf947a2d565e215b6d2df9cd4c49c1bada54c38) |
| Owner unpause | [33ea27d170…](https://stellar.expert/explorer/testnet/tx/33ea27d1705acb15338c142aa1b0e4929dbe4dadec5b957f06fded9053ae291e) |
| Agent pays 1 XLM after unpause | [1d8d2efab9…](https://stellar.expert/explorer/testnet/tx/1d8d2efab9719e21e256c7fa3106e1fa6df96a1d6eb5e51c7dc298b6379db666) |
| Agent buys an API call via HTTP 402 example (1 XLM) | [8c5363c90c…](https://stellar.expert/explorer/testnet/tx/8c5363c90cf132b88fac528377fe1406aa8e6eae6ad8b1912653f228376d1daf) |

Rejected attempts against this instance (simulation surfaces the contract
error, no funds move): pay 500 XLM → `PerTxLimitExceeded` (#7); pay a
non-allowlisted stranger → `MerchantNotAllowed` (#6); pay while paused →
`Paused` (#5). That sequence (15 Dec 2026) spent 6 XLM and left the vault
at 94 XLM; the HTTP 402 example below then spent 1 XLM more. The demo below
reproduces all of this from scratch in one command.

## Run it yourself

Prerequisites: Rust + `wasm32v1-none` target, [Stellar CLI](https://developers.stellar.org/docs/tools/cli),
Node 20+.

```sh
# 1. Unit tests (all guardrail paths)
cargo test

# 2. Build the contract WASM
stellar contract build

# 3. Full end-to-end demo on testnet: fresh keypairs, friendbot funding,
#    deploy, configure, pay, attack attempts rejected, pause/unpause.
npm install
npm run demo
```

The demo needs no pre-funded account and no configuration — it creates
everything on testnet and prints explorer links for each transaction.
First run compiles the contract, so allow roughly 5–10 minutes depending
on your machine; later runs are much faster.

### Contract interface

| Function | Caller | Purpose |
| --- | --- | --- |
| `init(owner, agent, token, per_tx_limit, daily_limit, expiry)` | owner | One-time setup (`expiry` 0 = none) |
| `deposit(from, amount)` | anyone | Fund the vault |
| `pay(agent, merchant, amount, memo)` | agent | Pay within all guardrails |
| `set_limits(per_tx, daily)` / `set_expiry(ts)` | owner | Update policy |
| `allow_merchant(m)` / `remove_merchant(m)` | owner | Manage allowlist |
| `pause()` / `unpause()` | owner | Emergency stop / resume |
| `revoke_agent()` / `set_agent(a)` | owner | Kill or rotate the agent key |
| `withdraw(to, amount)` | owner | Take funds back any time |
| `get_config()` / `get_spent_today()` / `get_remaining_today()` / `is_merchant(m)` / `balance()` | anyone | Views |

## Examples

All examples talk to the live testnet vault above by default (override with
`ORBITGUARD_CONTRACT_ID` / `ORBITGUARD_MERCHANT` / `SOROBAN_RPC_URL`). The
agent secret is read from `ORBITGUARD_AGENT_SECRET` — use a testnet keypair;
`npm run demo` creates a fresh vault + agent you can reuse.

### HTTP 402 pay-per-call API (`examples/api402/`)

An API that charges per call, x402-style, but the agent pays **through
OrbitGuard** — so the owner's limits and allowlist bound every purchase:

```sh
npm install
node examples/api402/server.mjs          # terminal 1: GET /data -> 402 quote
ORBITGUARD_AGENT_SECRET=S... node examples/api402/client.mjs   # terminal 2
```

The client checks the vault budget, pays the quote memo through the vault,
posts the tx hash, and the server verifies it on Horizon before unlocking
the data (each memo redeems exactly once). Verified live against the vault
above: the agent bought a call for 1 XLM
([tx 8c5363c90c…](https://stellar.expert/explorer/testnet/tx/8c5363c90cf132b88fac528377fe1406aa8e6eae6ad8b1912653f228376d1daf))
and stayed inside its daily budget.

### MCP server (`examples/mcp/`)

A zero-dependency MCP (Model Context Protocol) server over stdio, so
Claude Code / Cursor-style agents can check their budget and spend through
the vault as tools:

```json
{
  "mcpServers": {
    "orbitguard": {
      "command": "node",
      "args": ["examples/mcp/server.mjs"],
      "env": { "ORBITGUARD_AGENT_SECRET": "S..." }
    }
  }
}
```

Tools: `get_budget` (limits, spent/remaining today, balance, paused) and
`pay` (amount + optional merchant/memo). Out-of-policy payments come back
as tool errors with the contract error code — the agent literally cannot
overspend, even if its prompt is hijacked.

### Live dashboard (`docs/index.html`)

A read-only static page that reads the vault's public RPC events — no
wallet connect, no keys. Live at
<https://cheynax.github.io/orbitguard-stellar/>, or serve it locally:

```sh
python3 -m http.server --directory docs
```

## What's done vs roadmap

**Done (this submission):** Soroban contract with all guardrails above,
unit tests covering every rejection path, testnet deployment with real
transactions, one-command demo including a prompt-injection attack
scenario, HTTP 402 pay-per-call example verified live, MCP server
(`get_budget` / `pay`), read-only live dashboard over RPC events.

**Roadmap:** multi-token vaults and per-merchant limits; recurring
allowances and multi-agent policies; mainnet deployment after audit.

## Disclosure & license

Built solo for Stellar Hacks: Full Orbit (Dec 2026) with AI assistance
(Muse), as permitted by the hackathon rules; all code was written during
the submission period. MIT license.

---

**More from Bos Bao (BosBa0)** — indie builder from Kediri, Indonesia:
[GitHub profile](https://github.com/CheynaX) ·
[SignBridge Clinic](https://github.com/CheynaX/signbridge-clinic) ·
[SIAGA](https://github.com/CheynaX/siaga-agentic-web) ·
[OrbitGuard](https://github.com/CheynaX/orbitguard-stellar) ·
[Sweep or Sleep](https://github.com/CheynaX/sweep-or-sleep) ·
[Firecrawl Early Radar](https://github.com/CheynaX/firecrawl-early-radar) ·
[SafeSwap Check](https://github.com/CheynaX/safeswap-check) ·
[dev.to @bosba0](https://dev.to/bosba0)
