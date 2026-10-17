//! Durable intent precedes native mutation. An interrupted or ambiguous attempt
//! can be copied/reprocessed, but is never automatically delivered a second time.
use crate::recovery::{self, Record};
use anyhow::{bail, Context, Result};
use micdrop_platform::{DeliveryOutcome, DeliveryReceipt};
use std::path::Path;

pub fn deliver_journal(
    journal: &mut recovery::Journal,
    root: &Path,
    source: Option<&str>,
    text: &str,
    deliver: impl FnOnce() -> DeliveryReceipt,
) -> Result<DeliveryReceipt> {
    journal.record.begin_delivery(text, "pending");
    journal.persist()?;
    // The new journal owns recovery from this point, including pre-write failure.
    if let Some(id) = source {
        recovery::disable_auto_retry(root, id)?;
    }
    let receipt = deliver();
    journal.record.finish_delivery(&receipt);
    journal.persist()?;
    Ok(receipt)
}

pub fn deliver_saved(
    root: &Path,
    id: &str,
    text: &str,
    deliver: impl FnOnce() -> DeliveryReceipt,
) -> Result<DeliveryReceipt> {
    uuid::Uuid::parse_str(id).context("Recovery ID must be a UUID")?;
    let path = root.join(id).join("record.json");
    let mut record: Record = serde_json::from_slice(&std::fs::read(&path)?)?;
    if record.id != id || !record.needs_retry() {
        bail!("This recording is not eligible for automatic delivery. Use Copy; text may already have reached its destination.");
    }
    if text.is_empty() {
        bail!("No text to deliver; the recording remains available for retry.");
    }
    record.begin_delivery(text, "pending");
    recovery::save_record(root, &record)?;
    let receipt = deliver();
    record.finish_delivery(&receipt);
    record.status = if receipt.outcome == DeliveryOutcome::Verified {
        "recovered"
    } else {
        "failed"
    }
    .into();
    record.error = receipt.message.clone();
    recovery::save_record(root, &record)?;
    Ok(receipt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recovery::{DeliveryState, Journal};
    use micdrop_platform::DeliveryMethod;
    use std::cell::Cell;

    fn receipt(outcome: DeliveryOutcome) -> DeliveryReceipt {
        DeliveryReceipt {
            outcome,
            method: DeliveryMethod::UnicodeEvents,
            message: None,
        }
    }

    #[test]
    fn intent_is_durable_before_mutation_and_partial_delivery_cannot_replay() -> Result<()> {
        let root = std::env::temp_dir().join(format!("micdrop-delivery-{}", uuid::Uuid::new_v4()));
        let mut journal = Journal::create(&root)?;
        journal.append_audio(&vec![0.1; 1600])?;
        journal.fail("ready to retry")?;
        let id = journal.record.id.clone();
        deliver_saved(&root, &id, "saved text", || {
            let record = &recovery::list(&root).unwrap()[0];
            assert!(!record.auto_retry_allowed);
            assert_eq!(record.final_text, "saved text");
            assert_eq!(
                record.delivery.as_ref().unwrap().state,
                DeliveryState::Intent
            );
            receipt(DeliveryOutcome::PartialOrAmbiguous)
        })?;
        let called = Cell::new(false);
        assert!(deliver_saved(&root, &id, "saved text", || {
            called.set(true);
            receipt(DeliveryOutcome::Verified)
        })
        .is_err());
        assert!(!called.get());
        assert!(!recovery::list(&root)?[0].needs_retry());
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn prewrite_failure_can_retry_but_verified_delivery_retires_source() -> Result<()> {
        let root = std::env::temp_dir().join(format!("micdrop-delivery-{}", uuid::Uuid::new_v4()));
        let mut journal = Journal::create(&root)?;
        journal.append_audio(&vec![0.1; 1600])?;
        journal.fail("ready")?;
        let id = journal.record.id.clone();
        deliver_saved(&root, &id, "hello", || {
            receipt(DeliveryOutcome::NotAttempted)
        })?;
        assert!(recovery::list(&root)?[0].needs_retry());
        deliver_saved(&root, &id, "hello", || receipt(DeliveryOutcome::Verified))?;
        assert_eq!(recovery::list(&root)?[0].status, "recovered");
        assert!(!recovery::list(&root)?[0].needs_retry());
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn interrupted_intent_is_not_replayed() -> Result<()> {
        let root = std::env::temp_dir().join(format!("micdrop-delivery-{}", uuid::Uuid::new_v4()));
        let mut journal = Journal::create(&root)?;
        journal.append_audio(&vec![0.1; 1600])?;
        journal.fail("ready")?;
        journal.record.begin_delivery("hello", "pending");
        journal.persist()?;
        assert!(deliver_saved(&root, &journal.record.id, "hello", || panic!(
            "must not deliver"
        ))
        .is_err());
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn gui_retires_source_before_mutation_and_keeps_new_journal_recoverable() -> Result<()> {
        let root = std::env::temp_dir().join(format!("micdrop-delivery-{}", uuid::Uuid::new_v4()));
        let mut source = Journal::create(&root)?;
        source.append_audio(&vec![0.1; 1600])?;
        source.fail("ready")?;
        let mut current = Journal::create(&root)?;
        current.append_audio(&vec![0.1; 1600])?;
        current.stop()?;
        let id = current.record.id.clone();
        deliver_journal(
            &mut current,
            &root,
            Some(&source.record.id),
            "hello",
            || {
                let records = recovery::list(&root).unwrap();
                assert!(records.iter().all(|record| !record.needs_retry()));
                assert_eq!(
                    records
                        .iter()
                        .find(|record| record.id == id)
                        .unwrap()
                        .delivery
                        .as_ref()
                        .unwrap()
                        .state,
                    DeliveryState::Intent
                );
                receipt(DeliveryOutcome::NotAttempted)
            },
        )?;
        assert!(current.record.needs_retry());
        assert!(!recovery::list(&root)?
            .iter()
            .find(|record| record.id == source.record.id)
            .unwrap()
            .needs_retry());
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn journal_failure_prevents_native_mutation() -> Result<()> {
        let root = std::env::temp_dir().join(format!("micdrop-delivery-{}", uuid::Uuid::new_v4()));
        let mut journal = Journal::create(&root)?;
        journal.stop()?;
        std::fs::remove_dir_all(&root)?;
        assert!(
            deliver_journal(&mut journal, &root, None, "hello", || panic!(
                "must not write without durable intent"
            ))
            .is_err()
        );
        Ok(())
    }
}
