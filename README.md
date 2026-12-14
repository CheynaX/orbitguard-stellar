# OrbitGuard — a spending-limit vault for AI agents on Stellar

**x402 lets agents pay. OrbitGuard makes sure they can't drain you.**

AI agents increasingly pay for APIs and services on their own — but handing an
agent a funded private key means one prompt injection or one buggy loop can
empty the wallet. OrbitGuard is a Soroban vault that sits between the agent
and the money: the owner deposits XLM and sets the rules on-chain, and the
agent can only spend inside them.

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

- **Contract ID:** `CONTRACT_ID_PLACEHOLDER`
  ([explorer](https://stellar.expert/explorer/testnet/contract/CONTRACT_ID_PLACEHOLDER))
- **Owner:** `OWNER_PLACEHOLDER`
- **Agent:** `AGENT_PLACEHOLDER`
- **Merchant:** `MERCHANT_PLACEHOLDER`

| Action | Transaction |
| --- | --- |
| Deploy | TX_DEPLOY |
| Init (limits 5 / 12 XLM) | TX_INIT |
| Allowlist merchant | TX_ALLOW |
| Deposit 100 XLM | TX_DEPOSIT |
| Agent pays merchant 2 XLM | TX_PAY1 |
| Agent pays merchant 3 XLM | TX_PAY2 |
| Owner pause | TX_PAUSE |
| Owner unpause + agent pays 1 XLM | TX_PAY3 |

Rejected attempts (over-limit, unlisted merchant, while paused) are shown
live by the demo script below — simulation surfaces the contract error and
no funds move.

## Run it yourself (< 5 minutes)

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

## What's done vs roadmap

**Done (this submission):** Soroban contract with all guardrails above,
unit tests covering every rejection path, testnet deployment with real
transactions, one-command demo including a prompt-injection attack scenario.

**Roadmap:** MCP server (`get_budget` / `pay` tools) so Claude/Cursor-style
agents can spend through the vault; an HTTP 402 pay-per-call example API;
multi-token vaults and per-merchant limits; a read-only dashboard over RPC
events; mainnet deployment after audit.

## Disclosure & license

Built solo for Stellar Hacks: Full Orbit (Dec 2026) with AI assistance
(Muse), as permitted by the hackathon rules; all code was written during
the submission period. MIT license.
