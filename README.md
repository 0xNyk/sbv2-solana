<div align="center">

![Switchboard Logo](https://github.com/switchboard-xyz/core-sdk/raw/main/website/static/img/icons/switchboard/avatar.png)

# switchboard-on-demand

> A Rust library for seamless interaction with Switchboard Oracle accounts on the Solana blockchain.

[![Crates.io](https://img.shields.io/crates/v/switchboard-solana.svg?style=flat-square&logo=rust)](https://crates.io/crates/switchboard-solana)
[![Discord](https://img.shields.io/discord/841525135311634443?label=Discord&logo=discord&logoColor=white&style=flat-square)](https://discord.gg/TJAv6ZYvPC)
[![Twitter Follow](https://img.shields.io/twitter/follow/switchboardxyz?style=social)](https://twitter.com/switchboardxyz)

<h4>
    <strong>Switchboard Documentation:</strong> <a href="https://docs.switchboard.xyz">docs.switchboard.xyz</a>
    <br>
    <strong>Rustdoc:</strong> <a href="https://switchboard-on-demand-rust-docs.web.app">switchboard-on-demand-rust-docs.web.app</a>
</h4>

</div>

## Overview

`switchboard-on-demand` provides Rust developers with an efficient and easy-to-use client for integrating Solana-based oracles from Switchboard into their applications. This library empowers developers to leverage decentralized, trustless, and highly reliable oracle data for various applications, particularly in the DeFi and Web3 spaces.

## Features

- **On-Demand Oracle Data**: Fetch real-time, accurate, and tamper-proof data for blockchain applications.
- **Custom Oracle Creation**: Design and deploy your own oracles tailored to your specific data needs.
- **High Fidelity Financial Data**: Ideal for applications requiring precise and dependable financial data.
- **Privacy-Focused**: Operates within confidential runtimes to ensure data integrity and security.

## Getting Started

### Prerequisites

Ensure you have the following installed:
- Rust (latest stable version)
- Cargo
- Solana CLI tools (if interacting directly with the Solana blockchain)

### Installation

Add `switchboard-on-demand` to your `Cargo.toml`:

```toml
[dependencies]
switchboard-on-demand = "0.8.0"
```

### V1 transactions in the off-chain client

Enable the optional `transaction-v1` feature to build V1 messages from the existing SDK 2 instructions and signers. With a `TransactionBuilder` containing the payer, instructions and required signers, supply a recent blockhash and both limits.

```rust,ignore
let transaction = builder
    .set_recent_blockhash(blockhash)
    .set_compute_units(300_000)
    .set_priority_fees(7_500)
    .to_v1_tx(16 * 1024 * 1024)?;
```

The argument to `to_v1_tx` is the maximum loaded account data in bytes. Here the builder converts 7,500 micro-lamports per compute unit into a total priority fee of 2,250 lamports. V1 uses the same caps as the legacy builder. Omit lookup tables and compute budget instructions.

Use `to_v1_message` for external signing. The signed result of `to_v1_tx` is a `solana-transaction` 5.x transaction. Use a compatible RPC client such as `solana-rpc-client` 4.4.x to simulate or submit it.

### Using on chain

```rust
use switchboard_on_demand::PullFeedAccountData;
use rust_decimal::Decimal;
use solana_program::sysvar::clock::Clock;

pub fn solana_ix<'a>(mut ctx: Context<YourAccounts<'a>>, params: Params) -> Result<()> {
    // Parse the oracle feed account data
    let feed = PullFeedAccountData::parse(ctx.accounts.sb_feed)?;

    // Configure staleness and accuracy requirements
    let max_stale_slots = 100; // Maximum slots before data is considered stale
    let min_samples = 5; // Minimum oracle samples required for accuracy

    // Get the verified oracle price with enhanced error handling
    let price: Decimal = feed.get_value(&Clock::get()?, max_stale_slots, min_samples, true)?;

    msg!("Oracle Price: {}", price);

    Ok(())
}
```

### Oracle Quote Verification

The library includes advanced oracle quote verification functionality through the `QuoteVerifier` struct. This allows for cryptographically verified data from multiple oracles:

```rust
use switchboard_on_demand::prelude::*;

// Configure the verifier with required accounts
let mut verifier = QuoteVerifier::new();
verifier
    .queue(&queue_account)
    .slothash_sysvar(&slothash_sysvar)
    .ix_sysvar(&instructions_sysvar)
    .clock_slot(clock_slot)
    .max_age(150);

// Verify the oracle quote from instruction at index 0
let quote = verifier.verify_instruction_at(0)?;

// Access verified feed data
for feed in quote.feeds() {
    let feed_id = feed.feed_id();
    let value = feed.value();

    msg!("Feed {}: {}", feed.hex_id(), value);
}
```

### Quote Program Integration

The library now includes support for the dedicated quote program for oracle-managed updates:

```rust
use switchboard_on_demand::{QUOTE_PROGRAM_ID, QuoteVerifier};

// The quote program ID is available as a constant
let quote_program = QUOTE_PROGRAM_ID;

// Verify quotes from oracle accounts
let verified_quote = QuoteVerifier::new()
    .queue(&queue_account)
    .slothash_sysvar(&slothash_sysvar)
    .ix_sysvar(&instructions_sysvar)
    .clock_slot(clock_slot)
    .max_age(150)
    .verify_account(&oracle_account)?;
```
