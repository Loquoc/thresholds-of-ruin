use super::*;

pub const DETAIL_VISIBLE_ROWS: usize = 18;
const WIDTH: usize = 100;

#[derive(Debug)]
pub(super) struct DetailPage {
    pub(super) query: RogueReportSection,
    pub(super) next: Option<u16>,
    lines: Option<Vec<String>>,
    scroll: usize,
    title: String,
}

impl DetailPage {
    pub(super) fn loading(query: RogueReportSection) -> Self {
        let title = match query {
            RogueReportSection::Inventory { .. } => "Final inventory",
            RogueReportSection::Kills { .. } => "Credited kills",
            RogueReportSection::Summary {} => unreachable!("summary has no detail page"),
        };
        Self {
            query,
            next: None,
            lines: None,
            scroll: 0,
            title: title.into(),
        }
    }

    pub(super) fn loading_page(&self) -> bool {
        self.lines.is_none()
    }

    pub(super) fn complete(
        &mut self,
        header: &RogueReportHeader,
        reply: Result<RogueReportPayload, String>,
    ) {
        let rows = match reply {
            Ok(payload) => self.read_rows(header, payload).unwrap_or_else(|| {
                vec!["The reply did not match the requested report page.".into()]
            }),
            Err(reason) => crate::wrap(&reason, WIDTH),
        };
        self.lines = Some(rows);
    }

    fn read_rows(
        &mut self,
        header: &RogueReportHeader,
        payload: RogueReportPayload,
    ) -> Option<Vec<String>> {
        match (self.query, payload) {
            (
                RogueReportSection::Inventory { offset: queried },
                RogueReportPayload::Inventory { offset, next, rows },
            ) if queried == offset
                && page_matches(header.inventory_rows, offset, next, rows.len()) =>
            {
                self.next = next;
                self.title =
                    page_title("Final inventory", offset, header.inventory_rows, rows.len());
                if rows.is_empty() {
                    return Some(vec!["No items.".into()]);
                }
                Some(
                    rows.iter()
                        .flat_map(|row| item_lines(row, header.ending))
                        .collect(),
                )
            }
            (
                RogueReportSection::Kills { offset: queried },
                RogueReportPayload::Kills { offset, next, rows },
            ) if queried == offset && page_matches(header.kill_rows, offset, next, rows.len()) => {
                self.next = next;
                self.title = page_title("Credited kills", offset, header.kill_rows, rows.len());
                if rows.is_empty() {
                    return Some(vec!["No credited kills.".into()]);
                }
                Some(
                    rows.iter()
                        .flat_map(|row| {
                            let name = row.species.strip_prefix("rogue.").unwrap_or(&row.species);
                            crate::wrap(&format!("{name}: {}", row.count), WIDTH)
                        })
                        .collect(),
                )
            }
            (
                RogueReportSection::Inventory { offset: 0 },
                RogueReportPayload::InventoryUnavailable {},
            ) if header.inventory_rows.is_none() => {
                Some(vec!["Final inventory unavailable.".into()])
            }
            (RogueReportSection::Kills { offset: 0 }, RogueReportPayload::KillsUnavailable {})
                if header.kill_rows.is_none() =>
            {
                Some(vec!["Kill list unavailable.".into()])
            }
            _ => None,
        }
    }

    pub(super) fn scroll(&mut self, forward: bool) {
        let limit = self
            .lines
            .as_ref()
            .map_or(0, |lines| lines.len().saturating_sub(DETAIL_VISIBLE_ROWS));
        self.scroll = if forward {
            (self.scroll + 1).min(limit)
        } else {
            self.scroll.saturating_sub(1)
        };
    }

    pub(super) fn visible(&self) -> (&str, Vec<String>) {
        let lines = self.lines.as_ref().map_or_else(
            || vec!["Loading page...".into()],
            |lines| {
                lines
                    .iter()
                    .skip(self.scroll)
                    .take(DETAIL_VISIBLE_ROWS)
                    .cloned()
                    .collect()
            },
        );
        (&self.title, lines)
    }
}

fn page_matches(total: Option<u16>, offset: u16, next: Option<u16>, rows: usize) -> bool {
    let Some(total) = total.map(usize::from) else {
        return false;
    };
    let start = usize::from(offset);
    if start % MAX_ROGUE_REPORT_ROWS != 0 || (start != 0 && start >= total) {
        return false;
    }
    let end = (start + MAX_ROGUE_REPORT_ROWS).min(total);
    let expected_next = if end < total {
        u16::try_from(end).ok()
    } else {
        None
    };
    rows == end - start && next == expected_next
}

fn page_title(name: &str, offset: u16, total: Option<u16>, rows: usize) -> String {
    if rows == 0 {
        return name.into();
    }
    let start = usize::from(offset);
    match total {
        Some(total) => format!("{name} ({}-{} of {total})", start + 1, start + rows),
        None => name.into(),
    }
}

fn item_lines(item: &RogueReportItemRow, ending: RogueReportEnding) -> Vec<String> {
    let mut lines = crate::wrap(&format!("{} x{}", item.name, item.quantity), WIDTH);
    let mut facts = Vec::new();
    if item.equipped_slot.is_some() {
        facts.push("Equipped".into());
    }
    if let Some(charges) = item.charges {
        facts.push(format!("Charges: {charges}"));
    }
    if let Some(armor) = item.effective_armor {
        facts.push(format!("Armor: {armor}"));
    }
    for (label, amount) in [
        ("Hit", item.hit_enchantment),
        ("Damage", item.damage_enchantment),
        ("Potency", item.potency),
    ] {
        if amount != 0 {
            facts.push(format!("{label} {amount:+}"));
        }
    }
    for (label, amount) in [
        ("Corrosion", item.corrosion),
        ("Wear", item.armor_deterioration),
        ("Armor bonus", item.armor_enchantment),
    ] {
        if amount != 0 {
            facts.push(format!("{label}: {amount}"));
        }
    }
    if item.cursed {
        facts.push("Cursed".into());
    }
    if item.protected {
        facts.push("Protected".into());
    }
    if ending == RogueReportEnding::Victory {
        facts.push(item.sale_value.map_or_else(
            || "Payout unavailable".into(),
            |value| format!("Payout: {value}"),
        ));
    }
    if !facts.is_empty() {
        lines.extend(
            crate::wrap(&facts.join("  |  "), WIDTH - 2)
                .into_iter()
                .map(|line| format!("  {line}")),
        );
    }
    lines
}

impl App {
    pub fn rogue_summary_available(&self) -> bool {
        self.rogue_scoring_available
            && self.role == AccessRole::Player
            && matches!(self.rogue_summary, RogueSummary::Ready(_))
    }

    pub fn rogue_detail_visible(&self) -> Option<(&str, Vec<String>)> {
        if self.end_dismissed || self.rogue_quit_prompt.visible() || !self.rogue_summary_available()
        {
            return None;
        }
        self.rogue_detail.as_ref().map(DetailPage::visible)
    }

    pub fn show_rogue_page(
        &mut self,
        stream: &StreamContext,
        branch: &BranchId,
        query: RogueReportSection,
        result: Result<RogueReportPayload, String>,
    ) {
        if matches!(query, RogueReportSection::Summary {}) {
            self.show_rogue_summary(stream, branch, result);
            return;
        }
        if !self.rogue_summary_available()
            || self
                .state
                .as_ref()
                .is_none_or(|state| state.context() != stream || state.branch() != branch)
        {
            return;
        }
        let Some(page) = self
            .rogue_detail
            .as_mut()
            .filter(|page| page.query == query && page.loading_page())
        else {
            return;
        };
        let RogueSummary::Ready(header) = &self.rogue_summary else {
            return;
        };
        page.complete(header, result);
        if self.status == "Waiting for server..." {
            self.status.clear();
        }
    }

    pub(super) fn rogue_detail_input(&mut self, input: &Input) -> Option<Effect> {
        if self.end_dismissed
            || self.rogue_quit_prompt.visible()
            || !self.rogue_summary_available()
            || !self.state.as_ref().is_some_and(|state| {
                state
                    .state()
                    .observation
                    .combat
                    .as_ref()
                    .is_some_and(|combat| combat.terminal)
            })
        {
            return None;
        }
        let Input::Key { key } = *input else {
            return None;
        };
        if !matches!(
            key,
            Key::Tab | Key::OlderHistory | Key::RecentHistory | Key::Up | Key::Down
        ) {
            return None;
        }
        if self.busy {
            return Some(Effect::None);
        }
        if key == Key::Tab {
            let query = match self.rogue_detail.as_ref().map(|page| page.query) {
                None => RogueReportSection::Inventory { offset: 0 },
                Some(RogueReportSection::Inventory { .. }) => {
                    RogueReportSection::Kills { offset: 0 }
                }
                Some(_) => {
                    self.rogue_detail = None;
                    return Some(Effect::None);
                }
            };
            return Some(self.request_rogue_detail(query));
        }
        let page = self.rogue_detail.as_mut()?;
        let (offset, make_query): (u16, fn(u16) -> RogueReportSection) = match page.query {
            RogueReportSection::Inventory { offset } => {
                (offset, |offset| RogueReportSection::Inventory { offset })
            }
            RogueReportSection::Kills { offset } => {
                (offset, |offset| RogueReportSection::Kills { offset })
            }
            _ => unreachable!("summary has no detail page"),
        };
        let offset = match key {
            Key::OlderHistory => offset.checked_sub(MAX_ROGUE_REPORT_ROWS as u16),
            Key::RecentHistory => page.next,
            Key::Up | Key::Down => {
                page.scroll(key == Key::Down);
                None
            }
            _ => None,
        };
        Some(offset.map_or(Effect::None, |offset| {
            self.request_rogue_detail(make_query(offset))
        }))
    }

    fn request_rogue_detail(&mut self, query: RogueReportSection) -> Effect {
        let Some(state) = self.state.as_ref().filter(|_| self.connected && !self.busy) else {
            return Effect::None;
        };
        let request = Request::RogueReport {
            stream: state.context().clone(),
            branch: state.branch().clone(),
            query,
        };
        self.rogue_detail = Some(DetailPage::loading(query));
        self.request(request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(total: Option<u16>) -> RogueReportHeader {
        RogueReportHeader {
            ending: RogueReportEnding::Victory,
            deepest_floor: None,
            gold: None,
            death_tax: None,
            final_score: None,
            inventory_rows: total,
            kill_rows: total,
        }
    }

    #[test]
    fn report_pages_require_exact_rows_offsets_and_continuations() {
        assert!(page_matches(Some(0), 0, None, 0));
        assert!(page_matches(Some(33), 0, Some(32), 32));
        assert!(page_matches(Some(33), 32, None, 1));
        for (total, offset, next, rows) in [
            (None, 0, None, 0),
            (Some(0), 32, None, 0),
            (Some(32), 32, None, 0),
            (Some(33), 0, Some(32), 31),
            (Some(33), 0, Some(31), 32),
            (Some(33), 32, Some(33), 1),
            (Some(33), 1, None, 32),
        ] {
            assert!(!page_matches(total, offset, next, rows));
        }
        let mut page = DetailPage::loading(RogueReportSection::Kills { offset: 0 });
        page.complete(
            &header(Some(0)),
            Ok(RogueReportPayload::Kills {
                offset: 0,
                next: None,
                rows: vec![],
            }),
        );
        assert_eq!(page.visible().1, ["No credited kills."]);
        let mut page = DetailPage::loading(RogueReportSection::Kills { offset: 0 });
        page.complete(&header(None), Ok(RogueReportPayload::KillsUnavailable {}));
        assert_eq!(page.visible().1, ["Kill list unavailable."]);
    }

    #[test]
    fn exact_item_payout_and_equipment_disclosure_remain_separate_from_summary() {
        let item = RogueReportItemRow {
            identity: "item.amulet.amulet-of-yendor".parse().unwrap(),
            name: "Amulet of Yendor".into(),
            quantity: 1,
            equipped_slot: Some(0),
            charges: Some(0),
            effective_armor: None,
            hit_enchantment: 0,
            damage_enchantment: 0,
            potency: 0,
            corrosion: 0,
            armor_deterioration: 0,
            armor_enchantment: 0,
            cursed: false,
            protected: false,
            sale_value: Some(1000),
        };
        assert_eq!(
            item_lines(&item, RogueReportEnding::Victory),
            [
                "Amulet of Yendor x1",
                "  Equipped  |  Charges: 0  |  Payout: 1000"
            ]
        );
        assert_eq!(
            item_lines(&item, RogueReportEnding::Defeat),
            ["Amulet of Yendor x1", "  Equipped  |  Charges: 0"]
        );
    }
}
