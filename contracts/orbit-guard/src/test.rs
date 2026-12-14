#![cfg(test)]

use super::*;
use soroban_sdk::{
    testutils::{Address as _, Ledger as _},
    token, Address, Env, String,
};

struct Fixture {
    env: Env,
    client: OrbitGuardClient<'static>,
    token_client: token::Client<'static>,
    owner: Address,
    agent: Address,
    merchant: Address,
    stranger: Address,
}

// Limits: 100 per tx, 250 per day. Vault funded with 1_000.
fn setup() -> Fixture {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.timestamp = 1_800_000_000);

    let owner = Address::generate(&env);
    let agent = Address::generate(&env);
    let merchant = Address::generate(&env);
    let stranger = Address::generate(&env);

    let token_admin = Address::generate(&env);
    let token_id = env
        .register_stellar_asset_contract_v2(token_admin.clone())
        .address();
    let token_client = token::Client::new(&env, &token_id);
    let asset_client = token::StellarAssetClient::new(&env, &token_id);
    asset_client.mint(&owner, &10_000);

    let contract_id = env.register(OrbitGuard, ());
    let client = OrbitGuardClient::new(&env, &contract_id);
    client.init(&owner, &agent, &token_id, &100, &250, &0);
    client.allow_merchant(&merchant);
    client.deposit(&owner, &1_000);

    Fixture {
        env,
        client,
        token_client,
        owner,
        agent,
        merchant,
        stranger,
    }
}

fn memo(env: &Env) -> String {
    String::from_str(env, "api-call")
}

#[test]
fn init_config_and_deposit() {
    let f = setup();
    let cfg = f.client.get_config();
    assert_eq!(cfg.owner, f.owner);
    assert_eq!(cfg.agent, f.agent);
    assert_eq!(cfg.per_tx_limit, 100);
    assert_eq!(cfg.daily_limit, 250);
    assert!(!cfg.paused);
    assert!(!cfg.agent_revoked);
    assert_eq!(f.client.balance(), 1_000);
    assert!(f.client.is_merchant(&f.merchant));
    assert!(!f.client.is_merchant(&f.stranger));
    assert_eq!(f.client.get_spent_today(), 0);
    assert_eq!(f.client.get_remaining_today(), 250);
}

#[test]
fn double_init_rejected() {
    let f = setup();
    let res = f
        .client
        .try_init(&f.owner, &f.agent, &f.token_client.address, &100, &250, &0);
    assert_eq!(res, Err(Ok(Error::AlreadyInitialized)));
}

#[test]
fn invalid_limits_rejected() {
    let f = setup();
    assert_eq!(
        f.client.try_set_limits(&0, &250),
        Err(Ok(Error::InvalidLimit))
    );
    assert_eq!(
        f.client.try_set_limits(&300, &250),
        Err(Ok(Error::InvalidLimit))
    );
    f.client.set_limits(&50, &120);
    let cfg = f.client.get_config();
    assert_eq!(cfg.per_tx_limit, 50);
    assert_eq!(cfg.daily_limit, 120);
}

#[test]
fn pay_success_moves_funds_and_tracks_spend() {
    let f = setup();
    f.client.pay(&f.agent, &f.merchant, &40, &memo(&f.env));
    f.client.pay(&f.agent, &f.merchant, &60, &memo(&f.env));
    assert_eq!(f.token_client.balance(&f.merchant), 100);
    assert_eq!(f.client.balance(), 900);
    assert_eq!(f.client.get_spent_today(), 100);
    assert_eq!(f.client.get_remaining_today(), 150);
}

#[test]
fn over_per_tx_limit_rejected() {
    let f = setup();
    // Prompt-injected agent tries to drain 100x the per-tx limit.
    let res = f.client.try_pay(&f.agent, &f.merchant, &10_000, &memo(&f.env));
    assert_eq!(res, Err(Ok(Error::PerTxLimitExceeded)));
    assert_eq!(f.client.balance(), 1_000);
}

#[test]
fn over_daily_limit_rejected() {
    let f = setup();
    f.client.pay(&f.agent, &f.merchant, &100, &memo(&f.env));
    f.client.pay(&f.agent, &f.merchant, &100, &memo(&f.env));
    let res = f.client.try_pay(&f.agent, &f.merchant, &51, &memo(&f.env));
    assert_eq!(res, Err(Ok(Error::DailyLimitExceeded)));
    // Exactly the remaining budget still works.
    f.client.pay(&f.agent, &f.merchant, &50, &memo(&f.env));
    assert_eq!(f.client.get_spent_today(), 250);
    assert_eq!(f.client.get_remaining_today(), 0);
}

#[test]
fn unlisted_merchant_rejected() {
    let f = setup();
    let res = f.client.try_pay(&f.agent, &f.stranger, &10, &memo(&f.env));
    assert_eq!(res, Err(Ok(Error::MerchantNotAllowed)));
}

#[test]
fn removed_merchant_rejected() {
    let f = setup();
    f.client.remove_merchant(&f.merchant);
    assert!(!f.client.is_merchant(&f.merchant));
    let res = f.client.try_pay(&f.agent, &f.merchant, &10, &memo(&f.env));
    assert_eq!(res, Err(Ok(Error::MerchantNotAllowed)));
}

#[test]
fn unauthorized_agent_rejected() {
    let f = setup();
    let res = f.client.try_pay(&f.stranger, &f.merchant, &10, &memo(&f.env));
    assert_eq!(res, Err(Ok(Error::UnauthorizedAgent)));
}

#[test]
fn pause_blocks_and_unpause_restores() {
    let f = setup();
    f.client.pause();
    assert!(f.client.get_config().paused);
    let res = f.client.try_pay(&f.agent, &f.merchant, &10, &memo(&f.env));
    assert_eq!(res, Err(Ok(Error::Paused)));
    f.client.unpause();
    f.client.pay(&f.agent, &f.merchant, &10, &memo(&f.env));
    assert_eq!(f.token_client.balance(&f.merchant), 10);
}

#[test]
fn revoke_blocks_until_new_agent_set() {
    let f = setup();
    f.client.revoke_agent();
    assert!(f.client.get_config().agent_revoked);
    let res = f.client.try_pay(&f.agent, &f.merchant, &10, &memo(&f.env));
    assert_eq!(res, Err(Ok(Error::AgentRevoked)));

    let new_agent = Address::generate(&f.env);
    f.client.set_agent(&new_agent);
    assert!(!f.client.get_config().agent_revoked);
    // Old agent is now unauthorized; new agent can pay.
    let res = f.client.try_pay(&f.agent, &f.merchant, &10, &memo(&f.env));
    assert_eq!(res, Err(Ok(Error::UnauthorizedAgent)));
    f.client.pay(&new_agent, &f.merchant, &10, &memo(&f.env));
    assert_eq!(f.token_client.balance(&f.merchant), 10);
}

#[test]
fn expiry_blocks_payments() {
    let f = setup();
    let now = f.env.ledger().timestamp();
    f.client.set_expiry(&(now + 3600));
    f.client.pay(&f.agent, &f.merchant, &10, &memo(&f.env));
    f.env.ledger().with_mut(|l| l.timestamp = now + 3601);
    let res = f.client.try_pay(&f.agent, &f.merchant, &10, &memo(&f.env));
    assert_eq!(res, Err(Ok(Error::Expired)));
}

#[test]
fn daily_budget_resets_next_day() {
    let f = setup();
    f.client.pay(&f.agent, &f.merchant, &100, &memo(&f.env));
    f.client.pay(&f.agent, &f.merchant, &100, &memo(&f.env));
    f.client.pay(&f.agent, &f.merchant, &50, &memo(&f.env));
    assert_eq!(f.client.get_remaining_today(), 0);

    let now = f.env.ledger().timestamp();
    f.env.ledger().with_mut(|l| l.timestamp = now + 86_400);
    assert_eq!(f.client.get_spent_today(), 0);
    assert_eq!(f.client.get_remaining_today(), 250);
    f.client.pay(&f.agent, &f.merchant, &100, &memo(&f.env));
    assert_eq!(f.client.get_spent_today(), 100);
}

#[test]
fn withdraw_by_owner() {
    let f = setup();
    f.client.withdraw(&f.owner, &400);
    assert_eq!(f.client.balance(), 600);
    assert_eq!(f.token_client.balance(&f.owner), 10_000 - 1_000 + 400);
    let res = f.client.try_withdraw(&f.owner, &601);
    assert_eq!(res, Err(Ok(Error::InsufficientBalance)));
}

#[test]
fn invalid_amounts_rejected() {
    let f = setup();
    assert_eq!(
        f.client.try_pay(&f.agent, &f.merchant, &0, &memo(&f.env)),
        Err(Ok(Error::InvalidAmount))
    );
    assert_eq!(
        f.client.try_pay(&f.agent, &f.merchant, &-5, &memo(&f.env)),
        Err(Ok(Error::InvalidAmount))
    );
    assert_eq!(
        f.client.try_deposit(&f.owner, &0),
        Err(Ok(Error::InvalidAmount))
    );
    assert_eq!(
        f.client.try_withdraw(&f.owner, &0),
        Err(Ok(Error::InvalidAmount))
    );
}

#[test]
fn insufficient_balance_rejected() {
    let f = setup();
    // Drain most of the vault, then a within-limits payment still fails.
    f.client.withdraw(&f.owner, &990);
    let res = f.client.try_pay(&f.agent, &f.merchant, &50, &memo(&f.env));
    assert_eq!(res, Err(Ok(Error::InsufficientBalance)));
}
