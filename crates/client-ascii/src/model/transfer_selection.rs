//! Ordered transfer marks shared by every page of the pickup and drop picker.
use tor_protocol::{ItemTarget, ItemTransferRow, ItemTransferSelection, MAX_TRANSFER_ITEMS};

#[derive(Debug, Default)]
pub(super) struct TransferMarks(Vec<ItemTransferRow>);

#[derive(Debug, PartialEq, Eq)]
pub(super) enum MarkError {
    InvalidQuantity,
    TooMany,
}

impl TransferMarks {
    pub(super) fn rows(&self) -> &[ItemTransferRow] {
        &self.0
    }

    /// Marking order determines the authoritative order of a batch, not page order.
    pub(super) fn toggle(
        &mut self,
        item: ItemTarget,
        quantity: Option<u64>,
    ) -> Result<(), MarkError> {
        if let Some(index) = self.0.iter().position(|row| row.item == item) {
            self.0.remove(index);
            return Ok(());
        }
        if quantity == Some(0) {
            return Err(MarkError::InvalidQuantity);
        }
        if self.0.len() == MAX_TRANSFER_ITEMS {
            return Err(MarkError::TooMany);
        }
        self.0.push(ItemTransferRow { item, quantity });
        Ok(())
    }

    /// Preserve the stable screen order for select-all, or leave the marks
    /// untouched when no single server action can hold the entire selection.
    pub(super) fn select_all(
        &mut self,
        ids: impl IntoIterator<Item = ItemTarget>,
    ) -> Result<(), MarkError> {
        let rows: Vec<_> = ids
            .into_iter()
            .take(MAX_TRANSFER_ITEMS + 1)
            .map(|item| ItemTransferRow {
                item,
                quantity: None,
            })
            .collect();
        if rows.len() > MAX_TRANSFER_ITEMS {
            return Err(MarkError::TooMany);
        }
        self.0 = rows;
        Ok(())
    }

    /// Retain only rows still valid in the current disclosed picker, without
    /// silently reducing amounts or substituting a different instance.
    pub(super) fn retain(&mut self, mut available: impl FnMut(ItemTarget) -> Option<u64>) {
        self.0.retain(|row| {
            available(row.item).is_some_and(|quantity| {
                quantity != 0 && row.quantity.is_none_or(|selected| selected <= quantity)
            })
        });
    }

    pub(super) fn clear(&mut self) {
        self.0.clear();
    }

    pub(super) fn selection(&self) -> Option<ItemTransferSelection> {
        ItemTransferSelection::new(self.0.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn id(i: u8) -> ItemTarget {
        ItemTarget::from_digest([i; 32])
    }

    #[test]
    fn toggling_across_pages_retains_selection_order() {
        let mut marks = TransferMarks::default();
        marks.toggle(id(20), Some(2)).unwrap();
        marks.toggle(id(1), None).unwrap();
        marks.toggle(id(11), Some(1)).unwrap();
        marks.toggle(id(1), None).unwrap();
        let selected = marks.selection().unwrap();
        assert_eq!(
            selected
                .rows()
                .iter()
                .map(|row| (row.item, row.quantity))
                .collect::<Vec<_>>(),
            [(id(20), Some(2)), (id(11), Some(1))]
        );
    }

    #[test]
    fn select_all_over_the_wire_limit_leaves_previous_marks_intact() {
        let mut marks = TransferMarks::default();
        marks.select_all((0..64).map(id)).unwrap();
        assert_eq!(marks.rows().len(), MAX_TRANSFER_ITEMS);
        assert_eq!(marks.toggle(id(65), None), Err(MarkError::TooMany));
        assert_eq!(
            marks.select_all((0..65).rev().map(id)),
            Err(MarkError::TooMany)
        );
        assert_eq!(marks.rows()[0].item, id(0));
        assert_eq!(marks.rows()[63].item, id(63));
    }

    #[test]
    fn refresh_drops_unavailable_marks_and_never_changes_a_requested_amount() {
        let mut marks = TransferMarks::default();
        marks.toggle(id(20), Some(2)).unwrap();
        marks.toggle(id(1), None).unwrap();
        marks.toggle(id(11), Some(1)).unwrap();
        marks.retain(|item| {
            if item == id(11) || item == id(20) {
                Some(1)
            } else {
                None
            }
        });
        assert_eq!(
            marks.rows(),
            &[ItemTransferRow {
                item: id(11),
                quantity: Some(1)
            }]
        );
        marks.clear();
        assert!(marks.selection().is_none());
    }
}
