//! A local, ordered selection. Only the final choice can send a turn.
use super::{Cmd, ItemTarget, Page, View};
use tor_protocol::{ItemTransferRow, ItemTransferSelection, MAX_TRANSFER_ITEMS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    Item(ItemTarget),
    Digit(u8),
    Erase,
    More,
    Less,
    All,
    Clear,
    Apply,
}

#[derive(Default)]
pub struct Pickup {
    pub rows: Vec<ItemTransferRow>,
    pub amount: Option<Amount>,
}

pub struct Amount {
    pub item: ItemTarget,
    pub from: Page,
    pub index: usize,
    pub max: u64,
    pub text: String,
    replace: bool,
}

pub(super) enum Change {
    Stay,
    Show(Page, usize),
    Send(Cmd),
}

impl Amount {
    pub fn value(&self) -> Option<u64> {
        self.text
            .parse()
            .ok()
            .filter(|n| (1..=self.max).contains(n))
    }

    fn edit(&mut self, step: Edit) {
        match step {
            Edit::Digit(n) if n < 10 => {
                if self.replace || self.text == "0" {
                    self.text.clear()
                }
                // Permit an overflow digit so an invalid entry cannot silently
                // confirm a shorter, valid number.
                if self.text.len() <= 20 {
                    self.text.push(char::from(b'0' + n))
                }
                self.replace = false;
            }
            Edit::Erase => {
                self.text.pop();
                self.replace = false;
            }
            Edit::More | Edit::Less | Edit::All => {
                let n = self.value().unwrap_or(0);
                self.text = match step {
                    Edit::More => n.saturating_add(1).min(self.max),
                    Edit::Less => n.saturating_sub(1).max(1),
                    _ => self.max,
                }
                .to_string();
                self.replace = true;
            }
            _ => (),
        }
    }
}

fn available(v: &View, page: Page, id: ItemTarget) -> Option<u64> {
    match page {
        Page::Item(current) if current == id => v
            .inventory
            .iter()
            .find(|i| i.id == id && i.equipped.is_none())
            .map(|i| i.quantity),
        Page::Gather | Page::Loot | Page::Inspect(_) => v
            .items
            .iter()
            .find(|i| {
                i.id == id && i.reachable && !matches!(page, Page::Inspect(at) if at != i.position)
            })
            .map(|i| i.quantity),
        _ => None,
    }
}

const CHANGED: &str = "The items changed. Choose again.";
const LIMIT: &str = "Choose fewer stacks for one pickup.";

impl Pickup {
    pub fn selected(&self, id: ItemTarget) -> Option<&ItemTransferRow> {
        self.rows.iter().find(|row| row.item == id)
    }

    fn mark(&mut self, row: ItemTransferRow) -> Result<(), &'static str> {
        if let Some(old) = self.rows.iter_mut().find(|old| old.item == row.item) {
            *old = row;
        } else if self.rows.len() < MAX_TRANSFER_ITEMS {
            self.rows.push(row);
        } else {
            return Err(LIMIT);
        }
        Ok(())
    }

    pub(super) fn edit(
        &mut self,
        v: &View,
        page: Page,
        index: usize,
        step: Edit,
    ) -> Result<Change, &'static str> {
        use Change::*;
        if !v.has_control || v.identify.is_some() || !v.can_act {
            return Err("Finish your current action first.");
        }
        if page == Page::Amount {
            let a = self.amount.as_mut().ok_or(CHANGED)?;
            let (from, back, item) = (a.from, a.index, a.item);
            if available(v, from, item) != Some(a.max) {
                return Err(CHANGED);
            }
            if step == Edit::Clear && from == Page::Gather {
                self.rows.retain(|r| r.item != item);
                return Ok(Show(from, back));
            }
            if step != Edit::Apply {
                a.edit(step);
                return Ok(Stay);
            }
            let Some(n) = a.value() else { return Ok(Stay) };
            let row = ItemTransferRow {
                item,
                quantity: (n < a.max).then_some(n),
            };
            return match from {
                Page::Gather => {
                    self.mark(row)?;
                    Ok(Show(from, back))
                }
                Page::Item(_) => Ok(Send(if row.quantity.is_none() {
                    Cmd::Drop(item)
                } else {
                    Cmd::DropAmount(item, n)
                })),
                Page::Loot | Page::Inspect(_) => Ok(Send(Cmd::PickUp(
                    ItemTransferSelection::new(vec![row]).ok_or(CHANGED)?,
                ))),
                _ => Err(CHANGED),
            };
        }
        match step {
            Edit::Item(item) => {
                let max = available(v, page, item).ok_or(CHANGED)?;
                if page == Page::Gather && max == 1 {
                    if self.selected(item).is_some() {
                        self.rows.retain(|r| r.item != item);
                    } else {
                        self.mark(ItemTransferRow {
                            item,
                            quantity: None,
                        })?;
                    }
                    return Ok(Stay);
                }
                let n = self.selected(item).map_or(1, |r| r.quantity.unwrap_or(max));
                self.amount = Some(Amount {
                    item,
                    from: page,
                    index,
                    max,
                    text: n.to_string(),
                    replace: true,
                });
                Ok(Show(Page::Amount, 0))
            }
            Edit::All if page == Page::Gather => {
                let rows: Vec<_> = v
                    .items
                    .iter()
                    .filter(|i| i.reachable)
                    .take(MAX_TRANSFER_ITEMS + 1)
                    .map(|i| ItemTransferRow {
                        item: i.id,
                        quantity: None,
                    })
                    .collect();
                if rows.len() > MAX_TRANSFER_ITEMS {
                    return Err(LIMIT);
                }
                self.rows = rows;
                Ok(Stay)
            }
            Edit::Clear if page == Page::Gather => {
                self.rows.clear();
                Ok(Stay)
            }
            Edit::Apply if page == Page::Gather => {
                if self
                    .rows
                    .iter()
                    .any(|r| available(v, page, r.item).is_none_or(|q| r.quantity.unwrap_or(q) > q))
                {
                    return Err(CHANGED);
                }
                let selection = ItemTransferSelection::new(self.rows.clone())
                    .ok_or("Choose an item to pick up.")?;
                Ok(Send(Cmd::PickUp(selection)))
            }
            _ => Ok(Stay),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_twenty_digit_count_never_confirms_a_truncated_prefix() {
        let mut a = Amount {
            item: ItemTarget::from_digest([1; 32]),
            from: Page::Loot,
            index: 0,
            max: u64::MAX,
            text: String::new(),
            replace: true,
        };
        for n in u64::MAX.to_string().bytes() {
            a.edit(Edit::Digit(n - b'0'));
        }
        assert_eq!(a.value(), Some(u64::MAX));
        a.edit(Edit::More);
        assert_eq!(a.value(), Some(u64::MAX));
        a.edit(Edit::Digit(0));
        assert_eq!(a.value(), None);
        a.edit(Edit::All);
        a.edit(Edit::Erase);
        a.edit(Edit::Digit(6));
        assert_eq!(a.value(), None);
        a.edit(Edit::Erase);
        a.edit(Edit::Digit(5));
        assert_eq!(a.value(), Some(u64::MAX));
        a.edit(Edit::Digit(1));
        assert_eq!(a.value(), None);
    }

    #[test]
    fn the_limit_does_not_replace_selection_or_change_its_order() {
        let mut pick = Pickup::default();
        let row = |n, quantity| ItemTransferRow {
            item: ItemTarget::from_digest([n; 32]),
            quantity,
        };
        for i in 0..MAX_TRANSFER_ITEMS as u8 {
            pick.mark(row(i, None)).unwrap();
        }
        let first = pick.rows.clone();
        assert!(pick.mark(row(200, None)).is_err());
        assert_eq!(pick.rows, first);
        pick.mark(row(1, Some(3))).unwrap();
        assert_eq!(pick.rows[1], row(1, Some(3)));
    }
}
