use anchor_client::solana_sdk::address_lookup_table::AddressLookupTableAccount;
use anchor_client::solana_sdk::compute_budget::ComputeBudgetInstruction;
use anchor_client::solana_sdk::hash::Hash;
use anchor_client::solana_sdk::instruction::{AccountMeta, Instruction};
use anchor_client::solana_sdk::pubkey::Pubkey;
use solana_message::v1::Message as V1Message;
use solana_message::VersionedMessage;

use super::super::TransactionBuilder;

fn instruction(program_id: Pubkey) -> Instruction {
    Instruction::new_with_bytes(program_id, &[1, 2, 3], vec![])
}

fn v1_message(builder: TransactionBuilder) -> V1Message {
    match builder.to_v1_message(64 * 1024).expect("valid V1 message") {
        VersionedMessage::V1(message) => message,
        message => panic!("expected V1 message, got {message:?}"),
    }
}

#[test]
fn builds_v1_header_config_without_compute_budget_instructions() {
    let payer = Pubkey::new_unique();
    let program = Pubkey::new_unique();
    let authority = Pubkey::new_unique();
    let mut ix = instruction(program);
    ix.accounts.push(AccountMeta::new_readonly(authority, true));
    let message = v1_message(
        TransactionBuilder::new_with_ixs(payer, [ix])
            .set_compute_units(300_000)
            .set_priority_fees(7_500)
            .set_recent_blockhash(Hash::new_unique()),
    );

    assert_eq!(message.config.compute_unit_limit, Some(300_000));
    assert_eq!(
        message.config.loaded_accounts_data_size_limit,
        Some(64 * 1024)
    );
    // 7_500 micro-lamports per CU × 300_000 CU, rounded up to lamports.
    assert_eq!(message.config.priority_fee, Some(2_250));
    assert_eq!(message.instructions.len(), 1);
    assert_eq!(message.account_keys[0], payer.to_bytes().into());
    let index = usize::from(message.instructions[0].accounts[0]);
    assert_eq!(message.account_keys[index], authority.to_bytes().into());
    assert!(message.is_signer(index));
    assert!(!message.is_signer_writable(index));
    assert_eq!(message.instructions[0].data, [1, 2, 3]);
}

#[test]
fn caps_legacy_fee_inputs_and_rounds_up_to_one_lamport() {
    let payer = Pubkey::new_unique();
    let message = v1_message(
        TransactionBuilder::new_with_ixs(payer, [instruction(Pubkey::new_unique())])
            .set_compute_units(1_400_000)
            .set_priority_fees(u64::MAX)
            .set_recent_blockhash(Hash::new_unique()),
    );

    // The legacy builder caps the fee input at 10_000 micro-lamports per CU.
    assert_eq!(message.config.priority_fee, Some(14_000));

    let payer = Pubkey::new_unique();
    let message = v1_message(
        TransactionBuilder::new_with_ixs(payer, [instruction(Pubkey::new_unique())])
            .set_compute_units(200_000)
            .set_priority_fees(1)
            .set_recent_blockhash(Hash::new_unique()),
    );
    assert_eq!(message.config.priority_fee, Some(1));
}

#[test]
fn rejects_missing_instructions_blockhash_or_limits() {
    let payer = Pubkey::new_unique();
    let program = Pubkey::new_unique();

    assert!(TransactionBuilder::new(payer)
        .set_compute_units(200_000)
        .set_recent_blockhash(Hash::new_unique())
        .to_v1_message(64 * 1024)
        .is_err());
    assert!(
        TransactionBuilder::new_with_ixs(payer, [instruction(program)])
            .set_compute_units(200_000)
            .to_v1_message(64 * 1024)
            .is_err()
    );
    assert!(
        TransactionBuilder::new_with_ixs(payer, [instruction(program)])
            .set_recent_blockhash(Hash::new_unique())
            .to_v1_message(64 * 1024)
            .is_err()
    );
    assert!(
        TransactionBuilder::new_with_ixs(payer, [instruction(program)])
            .set_compute_units(200_000)
            .set_recent_blockhash(Hash::new_unique())
            .to_v1_message(0)
            .is_err()
    );
}

#[test]
fn rejects_compute_budget_instructions_and_lookup_tables() {
    let payer = Pubkey::new_unique();
    let program = Pubkey::new_unique();
    let compute_budget = ComputeBudgetInstruction::set_compute_unit_limit(200_000);

    assert!(
        TransactionBuilder::new_with_ixs(payer, [compute_budget, instruction(program)])
            .set_compute_units(200_000)
            .set_recent_blockhash(Hash::new_unique())
            .to_v1_message(64 * 1024)
            .is_err()
    );

    let lookup = AddressLookupTableAccount {
        key: Pubkey::new_unique(),
        addresses: vec![Pubkey::new_unique()],
    };
    assert!(
        TransactionBuilder::new_with_ixs(payer, [instruction(program)])
            .add_address_lookup_account(lookup)
            .set_compute_units(200_000)
            .set_recent_blockhash(Hash::new_unique())
            .to_v1_message(64 * 1024)
            .is_err()
    );
}

#[test]
fn reserves_signature_space_at_the_wire_limit() {
    use solana_message::v1::{MAX_TRANSACTION_SIZE, SIGNATURE_SIZE};

    let payer = Pubkey::new_unique();
    let mut ix = instruction(Pubkey::new_unique());
    ix.accounts
        .push(AccountMeta::new(Pubkey::new_unique(), true));
    let builder = TransactionBuilder::new(payer)
        .set_compute_units(300_000)
        .set_recent_blockhash(Hash::new_unique());
    let msg = v1_message(builder.clone().add_ix(ix.clone()));
    let remaining = MAX_TRANSACTION_SIZE - msg.serialize().len() - 2 * SIGNATURE_SIZE;
    ix.data.extend(vec![0; remaining]);
    let at_limit = v1_message(builder.clone().add_ix(ix.clone()));
    assert_eq!(
        at_limit.serialize().len() + 2 * SIGNATURE_SIZE,
        MAX_TRANSACTION_SIZE
    );
    ix.data.push(0);
    assert!(builder.add_ix(ix).to_v1_message(64 * 1024).is_err());
}

#[test]
fn signs_with_the_payer_and_instruction_authority() {
    use std::sync::Arc;

    use super::super::{Keypair, Signer};
    let payer = Arc::new(Keypair::new());
    let authority = Arc::new(Keypair::new());
    let mut ix = instruction(Pubkey::new_unique());
    ix.accounts
        .push(AccountMeta::new_readonly(authority.pubkey(), true));
    let builder = TransactionBuilder::new_with_payer(payer.clone())
        .add_ix(ix)
        .set_compute_units(300_000)
        .set_recent_blockhash(Hash::new_unique());
    assert!(builder.to_v1_tx(64 * 1024).is_err());
    let tx = builder
        .add_signer(authority.clone())
        .to_v1_tx(64 * 1024)
        .unwrap();
    let data = tx.message.serialize();
    assert_eq!(tx.signatures.len(), 2);
    assert_eq!(
        tx.signatures[0].as_ref(),
        payer.sign_message(&data).as_ref()
    );
    assert_eq!(
        tx.signatures[1].as_ref(),
        authority.sign_message(&data).as_ref()
    );
}
