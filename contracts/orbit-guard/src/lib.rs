#![no_std]
//! OrbitGuard — a spending-limit vault for AI agents on Stellar (Soroban).
//!
//! x402 lets agents pay. OrbitGuard makes sure they can't drain you.
//!
//! The owner deposits tokens into this vault and sets the rules: which agent
//! may spend, the per-transaction limit, the daily limit, an allowlist of
//! merchants, and an optional expiry. The agent can only pay allowlisted
//! merchants within those limits. The owner can pause, revoke the agent, or
//! withdraw at any time. Every action emits an on-chain event, so the full
//! spending history is auditable.

use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, token, Address, Env,
    String,
};

const DAY_SECONDS: u64 = 86_400;

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    UnauthorizedAgent = 3,
    AgentRevoked = 4,
    Paused = 5,
    MerchantNotAllowed = 6,
    PerTxLimitExceeded = 7,
    DailyLimitExceeded = 8,
    Expired = 9,
    InvalidAmount = 10,
    InsufficientBalance = 11,
    InvalidLimit = 12,
}

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Owner,
    Agent,
    AgentRevoked,
    Token,
    PerTxLimit,
    DailyLimit,
    Paused,
    Expiry,
    SpentDay,
    SpentAmount,
    Merchant(Address),
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Config {
    pub owner: Address,
    pub agent: Address,
    pub agent_revoked: bool,
    pub token: Address,
    pub per_tx_limit: i128,
    pub daily_limit: i128,
    pub paused: bool,
    pub expiry: u64,
}

#[contractevent]
pub struct Initialized {
    #[topic]
    pub owner: Address,
    pub agent: Address,
    pub per_tx_limit: i128,
    pub daily_limit: i128,
}

#[contractevent]
pub struct Deposited {
    #[topic]
    pub from: Address,
    pub amount: i128,
}

#[contractevent]
pub struct Paid {
    #[topic]
    pub merchant: Address,
    pub agent: Address,
    pub amount: i128,
    pub memo: String,
}

#[contractevent]
pub struct LimitsUpdated {
    pub per_tx_limit: i128,
    pub daily_limit: i128,
}

#[contractevent]
pub struct MerchantUpdated {
    #[topic]
    pub merchant: Address,
    pub allowed: bool,
}

#[contractevent]
pub struct PauseUpdated {
    pub paused: bool,
}

#[contractevent]
pub struct AgentUpdated {
    #[topic]
    pub agent: Address,
    pub revoked: bool,
}

#[contractevent]
pub struct Withdrawn {
    #[topic]
    pub to: Address,
    pub amount: i128,
}

#[contract]
pub struct OrbitGuard;

#[contractimpl]
impl OrbitGuard {
    /// Initialize the vault. `expiry` is a Unix timestamp; 0 means no expiry.
    pub fn init(
        env: Env,
        owner: Address,
        agent: Address,
        token: Address,
        per_tx_limit: i128,
        daily_limit: i128,
        expiry: u64,
    ) -> Result<(), Error> {
        if env.storage().instance().has(&DataKey::Owner) {
            return Err(Error::AlreadyInitialized);
        }
        if per_tx_limit <= 0 || daily_limit <= 0 || per_tx_limit > daily_limit {
            return Err(Error::InvalidLimit);
        }
        owner.require_auth();
        let s = env.storage().instance();
        s.set(&DataKey::Owner, &owner);
        s.set(&DataKey::Agent, &agent);
        s.set(&DataKey::AgentRevoked, &false);
        s.set(&DataKey::Token, &token);
        s.set(&DataKey::PerTxLimit, &per_tx_limit);
        s.set(&DataKey::DailyLimit, &daily_limit);
        s.set(&DataKey::Paused, &false);
        s.set(&DataKey::Expiry, &expiry);
        s.set(&DataKey::SpentDay, &Self::today(&env));
        s.set(&DataKey::SpentAmount, &0i128);
        Initialized {
            owner,
            agent,
            per_tx_limit,
            daily_limit,
        }
        .publish(&env);
        Ok(())
    }

    /// Deposit tokens into the vault. Anyone may fund it; normally the owner.
    pub fn deposit(env: Env, from: Address, amount: i128) -> Result<(), Error> {
        Self::require_init(&env)?;
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        from.require_auth();
        Self::token_client(&env).transfer(&from, &env.current_contract_address(), &amount);
        Deposited { from, amount }.publish(&env);
        Ok(())
    }

    /// Owner: update the per-transaction and daily spending limits.
    pub fn set_limits(env: Env, per_tx_limit: i128, daily_limit: i128) -> Result<(), Error> {
        Self::require_owner(&env)?;
        if per_tx_limit <= 0 || daily_limit <= 0 || per_tx_limit > daily_limit {
            return Err(Error::InvalidLimit);
        }
        let s = env.storage().instance();
        s.set(&DataKey::PerTxLimit, &per_tx_limit);
        s.set(&DataKey::DailyLimit, &daily_limit);
        LimitsUpdated {
            per_tx_limit,
            daily_limit,
        }
        .publish(&env);
        Ok(())
    }

    /// Owner: set the expiry Unix timestamp (0 disables expiry).
    pub fn set_expiry(env: Env, expiry: u64) -> Result<(), Error> {
        Self::require_owner(&env)?;
        env.storage().instance().set(&DataKey::Expiry, &expiry);
        Ok(())
    }

    /// Owner: add a merchant to the allowlist.
    pub fn allow_merchant(env: Env, merchant: Address) -> Result<(), Error> {
        Self::require_owner(&env)?;
        env.storage()
            .instance()
            .set(&DataKey::Merchant(merchant.clone()), &true);
        MerchantUpdated {
            merchant,
            allowed: true,
        }
        .publish(&env);
        Ok(())
    }

    /// Owner: remove a merchant from the allowlist.
    pub fn remove_merchant(env: Env, merchant: Address) -> Result<(), Error> {
        Self::require_owner(&env)?;
        env.storage()
            .instance()
            .remove(&DataKey::Merchant(merchant.clone()));
        MerchantUpdated {
            merchant,
            allowed: false,
        }
        .publish(&env);
        Ok(())
    }

    /// Agent: pay an allowlisted merchant within the configured limits.
    ///
    /// This is the only way funds leave the vault besides owner withdrawal,
    /// and every guardrail is checked here, on-chain: caller is the agent,
    /// agent not revoked, vault not paused, not expired, merchant
    /// allowlisted, amount within the per-transaction limit and within the
    /// remaining daily budget (which resets each UTC day).
    pub fn pay(
        env: Env,
        agent: Address,
        merchant: Address,
        amount: i128,
        memo: String,
    ) -> Result<(), Error> {
        Self::require_init(&env)?;
        let s = env.storage().instance();

        let stored_agent: Address = s.get(&DataKey::Agent).unwrap();
        if agent != stored_agent {
            return Err(Error::UnauthorizedAgent);
        }
        agent.require_auth();

        if s.get::<_, bool>(&DataKey::AgentRevoked).unwrap_or(false) {
            return Err(Error::AgentRevoked);
        }
        if s.get::<_, bool>(&DataKey::Paused).unwrap_or(false) {
            return Err(Error::Paused);
        }
        let expiry: u64 = s.get(&DataKey::Expiry).unwrap_or(0);
        if expiry != 0 && env.ledger().timestamp() > expiry {
            return Err(Error::Expired);
        }
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        if !s
            .get::<_, bool>(&DataKey::Merchant(merchant.clone()))
            .unwrap_or(false)
        {
            return Err(Error::MerchantNotAllowed);
        }
        let per_tx_limit: i128 = s.get(&DataKey::PerTxLimit).unwrap();
        if amount > per_tx_limit {
            return Err(Error::PerTxLimitExceeded);
        }
        let daily_limit: i128 = s.get(&DataKey::DailyLimit).unwrap();
        let spent = Self::spent_today_internal(&env);
        if spent + amount > daily_limit {
            return Err(Error::DailyLimitExceeded);
        }
        if Self::token_client(&env).balance(&env.current_contract_address()) < amount {
            return Err(Error::InsufficientBalance);
        }

        // Record the spend before transferring (checks-effects-interactions).
        s.set(&DataKey::SpentDay, &Self::today(&env));
        s.set(&DataKey::SpentAmount, &(spent + amount));

        Self::token_client(&env).transfer(
            &env.current_contract_address(),
            &merchant,
            &amount,
        );
        Paid {
            merchant,
            agent,
            amount,
            memo,
        }
        .publish(&env);
        Ok(())
    }

    /// Owner: pause all agent payments immediately.
    pub fn pause(env: Env) -> Result<(), Error> {
        Self::require_owner(&env)?;
        env.storage().instance().set(&DataKey::Paused, &true);
        PauseUpdated { paused: true }.publish(&env);
        Ok(())
    }

    /// Owner: resume agent payments.
    pub fn unpause(env: Env) -> Result<(), Error> {
        Self::require_owner(&env)?;
        env.storage().instance().set(&DataKey::Paused, &false);
        PauseUpdated { paused: false }.publish(&env);
        Ok(())
    }

    /// Owner: revoke the current agent (e.g. its key leaked or it was
    /// prompt-injected). Payments stop until `set_agent` installs a new one.
    pub fn revoke_agent(env: Env) -> Result<(), Error> {
        Self::require_owner(&env)?;
        let s = env.storage().instance();
        s.set(&DataKey::AgentRevoked, &true);
        let agent: Address = s.get(&DataKey::Agent).unwrap();
        AgentUpdated {
            agent,
            revoked: true,
        }
        .publish(&env);
        Ok(())
    }

    /// Owner: install a (new) agent address and clear any revocation.
    pub fn set_agent(env: Env, agent: Address) -> Result<(), Error> {
        Self::require_owner(&env)?;
        let s = env.storage().instance();
        s.set(&DataKey::Agent, &agent);
        s.set(&DataKey::AgentRevoked, &false);
        AgentUpdated {
            agent,
            revoked: false,
        }
        .publish(&env);
        Ok(())
    }

    /// Owner: withdraw funds from the vault at any time.
    pub fn withdraw(env: Env, to: Address, amount: i128) -> Result<(), Error> {
        Self::require_owner(&env)?;
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        if Self::token_client(&env).balance(&env.current_contract_address()) < amount {
            return Err(Error::InsufficientBalance);
        }
        Self::token_client(&env).transfer(&env.current_contract_address(), &to, &amount);
        Withdrawn { to, amount }.publish(&env);
        Ok(())
    }

    /// View: full vault configuration.
    pub fn get_config(env: Env) -> Result<Config, Error> {
        Self::require_init(&env)?;
        let s = env.storage().instance();
        Ok(Config {
            owner: s.get(&DataKey::Owner).unwrap(),
            agent: s.get(&DataKey::Agent).unwrap(),
            agent_revoked: s.get(&DataKey::AgentRevoked).unwrap_or(false),
            token: s.get(&DataKey::Token).unwrap(),
            per_tx_limit: s.get(&DataKey::PerTxLimit).unwrap(),
            daily_limit: s.get(&DataKey::DailyLimit).unwrap(),
            paused: s.get(&DataKey::Paused).unwrap_or(false),
            expiry: s.get(&DataKey::Expiry).unwrap_or(0),
        })
    }

    /// View: amount spent in the current UTC day (0 after the day rolls).
    pub fn get_spent_today(env: Env) -> i128 {
        Self::spent_today_internal(&env)
    }

    /// View: remaining daily budget.
    pub fn get_remaining_today(env: Env) -> Result<i128, Error> {
        Self::require_init(&env)?;
        let daily_limit: i128 = env.storage().instance().get(&DataKey::DailyLimit).unwrap();
        Ok(daily_limit - Self::spent_today_internal(&env))
    }

    /// View: whether a merchant is allowlisted.
    pub fn is_merchant(env: Env, merchant: Address) -> bool {
        env.storage()
            .instance()
            .get::<_, bool>(&DataKey::Merchant(merchant))
            .unwrap_or(false)
    }

    /// View: current vault token balance.
    pub fn balance(env: Env) -> Result<i128, Error> {
        Self::require_init(&env)?;
        Ok(Self::token_client(&env).balance(&env.current_contract_address()))
    }

    // --- internals ---

    fn today(env: &Env) -> u64 {
        env.ledger().timestamp() / DAY_SECONDS
    }

    fn spent_today_internal(env: &Env) -> i128 {
        let s = env.storage().instance();
        let spent_day: u64 = s.get(&DataKey::SpentDay).unwrap_or(0);
        if spent_day != Self::today(env) {
            0
        } else {
            s.get(&DataKey::SpentAmount).unwrap_or(0)
        }
    }

    fn require_init(env: &Env) -> Result<(), Error> {
        if env.storage().instance().has(&DataKey::Owner) {
            Ok(())
        } else {
            Err(Error::NotInitialized)
        }
    }

    fn require_owner(env: &Env) -> Result<(), Error> {
        Self::require_init(env)?;
        let owner: Address = env.storage().instance().get(&DataKey::Owner).unwrap();
        owner.require_auth();
        Ok(())
    }

    fn token_client(env: &Env) -> token::Client<'_> {
        let token: Address = env.storage().instance().get(&DataKey::Token).unwrap();
        token::Client::new(env, &token)
    }
}

mod test;
