use anchor_client::solana_sdk::compute_budget::check_id as is_compute_budget;
use anyhow::{ensure, Context, Result};
use solana_message::v1::{self, TransactionConfig};
use solana_message::{AccountMeta, Instruction, VersionedMessage};
use solana_signature::Signature;
use solana_signer::SignerError;
use solana_transaction::versioned::VersionedTransaction;

use super::{Signer, TransactionBuilder};

// Forward signing to the existing SDK 2 signer, including remote signers.
struct V1Signer<'a>(&'a dyn Signer);

impl solana_signer::Signer for V1Signer<'_> {
    fn try_pubkey(&self) -> Result<solana_message::Address, SignerError> {
        self.0
            .try_pubkey()
            .map(|key| key.to_bytes().into())
            .map_err(|err| SignerError::Custom(err.to_string()))
    }

    fn try_sign_message(&self, message: &[u8]) -> Result<Signature, SignerError> {
        self.0
            .try_sign_message(message)
            .map(|signature| Signature::from(<[u8; 64]>::from(signature)))
            .map_err(|err| SignerError::Custom(err.to_string()))
    }

    fn is_interactive(&self) -> bool {
        self.0.is_interactive()
    }
}

impl TransactionBuilder {
    /// Build and sign a V1 transaction with the attached signers, including the
    /// fee payer. Submit the result with a V1-capable RPC client.
    pub fn to_v1_tx(&self, loaded_accounts_data_size_limit: u32) -> Result<VersionedTransaction> {
        let message = self.to_v1_message(loaded_accounts_data_size_limit)?;
        let mut signers = self.signers()?;
        if !signers.iter().any(|signer| signer.pubkey() == self.payer) {
            let payer = self
                .signers
                .iter()
                .find(|s| s.signer_pubkey() == self.payer)
                .context("missing V1 fee payer signer")?;
            signers.push(payer.as_signer());
        }
        let signers: Vec<_> = signers.into_iter().map(V1Signer).collect();
        Ok(VersionedTransaction::try_new(message, &signers)?)
    }

    /// Compile an unsigned V1 message for signing with a V1-capable SDK.
    ///
    /// Set a recent blockhash and compute units first. The loaded accounts limit
    /// is in bytes. As with legacy transactions, `set_priority_fees` takes
    /// micro-lamports per compute unit. V1 stores the total fee in lamports.
    /// This method does not use or export the builder's attached signers.
    pub fn to_v1_message(&self, loaded_accounts_data_size_limit: u32) -> Result<VersionedMessage> {
        ensure!(!self.ixs.is_empty(), "at least one instruction is required");
        ensure!(
            self.address_lookup_tables.is_empty(),
            "V1 does not support address lookup tables"
        );
        ensure!(
            loaded_accounts_data_size_limit > 0,
            "loaded accounts limit must be positive"
        );
        let blockhash = self
            .recent_blockhash
            .context("set a recent blockhash for V1")?;
        let units = self
            .compute_units
            .filter(|&n| n > 0)
            .context("set a positive compute unit limit for V1")?;

        // Match the caps in ixs() without emitting legacy budget instructions.
        let units = units.clamp(200_000, 1_400_000);
        let mut config = TransactionConfig::empty().with_compute_unit_limit(units);
        config.loaded_accounts_data_size_limit = Some(loaded_accounts_data_size_limit);
        if let Some(price) = self.priority_fees {
            config.priority_fee = Some((u64::from(units) * price.min(10_000)).div_ceil(1_000_000));
        }

        let mut instructions = Vec::with_capacity(self.ixs.len());
        for ix in &self.ixs {
            ensure!(
                !is_compute_budget(&ix.program_id),
                "use the builder's compute and fee settings for V1"
            );
            instructions.push(Instruction {
                program_id: ix.program_id.to_bytes().into(),
                accounts: ix
                    .accounts
                    .iter()
                    .map(|account| AccountMeta {
                        pubkey: account.pubkey.to_bytes().into(),
                        is_signer: account.is_signer,
                        is_writable: account.is_writable,
                    })
                    .collect(),
                data: ix.data.clone(),
            });
        }
        let message = v1::Message::try_compile_with_config(
            &self.payer.to_bytes().into(),
            &instructions,
            blockhash.to_bytes().into(),
            config,
        )?;
        message.validate()?;
        // Reserve the version prefix and every required signature on the wire.
        let signatures = usize::from(message.header.num_required_signatures) * v1::SIGNATURE_SIZE;
        ensure!(
            1 + message.size() + signatures <= v1::MAX_TRANSACTION_SIZE,
            "V1 transaction exceeds the maximum wire size"
        );
        Ok(VersionedMessage::V1(message))
    }
}

#[cfg(test)]
mod tests;
