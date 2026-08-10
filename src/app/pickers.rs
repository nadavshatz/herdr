//! Workspace and agent fuzzy pickers — entry computation, open/accept, and
//! the pure-state halves used by tests.

use super::{
    state::{AppState, Mode, PickerEntry, PickerState, PickerTarget},
    App,
};
use crate::terminal::TerminalRuntimeRegistry;

fn workspace_picker_entries_from(
    state: &AppState,
    terminal_runtimes: &TerminalRuntimeRegistry,
) -> Vec<PickerEntry> {
    state
        .workspaces
        .iter()
        .enumerate()
        .map(|(ws_idx, ws)| {
            let label = ws.display_name_from(&state.terminals, terminal_runtimes);
            let cwd = ws
                .resolved_identity_cwd_from(&state.terminals, terminal_runtimes)
                .unwrap_or_else(|| ws.identity_cwd.clone());
            let detail = cwd.display().to_string();
            let branch = ws.branch().unwrap_or_default();
            let (status, seen) = ws.aggregate_state(&state.terminals);
            let search_text = if branch.is_empty() {
                format!("{label} {detail}")
            } else {
                format!("{label} {detail} {branch}")
            };
            PickerEntry {
                target: PickerTarget::Workspace { ws_idx },
                label,
                detail,
                status,
                seen,
                is_current: state.active == Some(ws_idx),
                search_text,
            }
        })
        .collect()
}

fn agent_picker_entries_from(
    state: &AppState,
    terminal_runtimes: &TerminalRuntimeRegistry,
) -> Vec<PickerEntry> {
    crate::ui::all_agent_panel_entries_from(state, terminal_runtimes)
        .into_iter()
        .map(|entry| {
            let ws_label = entry.primary_label.clone();
            let label = entry
                .agent_label
                .clone()
                .or_else(|| entry.pane_label.clone())
                .or_else(|| entry.terminal_title.clone())
                .unwrap_or_else(|| "agent".to_string());
            let detail = match &entry.primary_tab_label {
                Some(tab) => format!("{ws_label} · {tab}"),
                None => ws_label.clone(),
            };
            let kind = entry.agent_kind_label.clone().unwrap_or_default();
            let title = entry
                .terminal_title_stripped
                .clone()
                .or_else(|| entry.terminal_title.clone())
                .unwrap_or_default();
            let pane_label = entry.pane_label.clone().unwrap_or_default();
            let search_text = format!("{label} {kind} {ws_label} {title} {pane_label}");
            let is_current = state
                .workspaces
                .get(entry.ws_idx)
                .is_some_and(|ws| ws.focused_pane_id() == Some(entry.pane_id));
            PickerEntry {
                target: PickerTarget::AgentPane {
                    ws_idx: entry.ws_idx,
                    pane_id: entry.pane_id,
                },
                label,
                detail,
                status: entry.state,
                seen: entry.seen,
                is_current,
                search_text,
            }
        })
        .collect()
}

impl AppState {
    #[cfg(test)]
    pub(crate) fn open_workspace_picker(&mut self) {
        let terminal_runtimes = TerminalRuntimeRegistry::new();
        self.open_workspace_picker_from(&terminal_runtimes);
    }

    pub(crate) fn open_workspace_picker_from(
        &mut self,
        terminal_runtimes: &TerminalRuntimeRegistry,
    ) {
        self.workspace_picker = PickerState::default();
        self.mode = Mode::WorkspacePicker;
        let entries = workspace_picker_entries_from(self, terminal_runtimes);
        let viewport = self.picker_viewport();
        if let Some(active) = self.active {
            self.workspace_picker.selected = active;
        }
        // A find command opens ready to type; the navigator stays browse-first.
        self.workspace_picker.search_focused = true;
        self.workspace_picker.viewport = viewport;
        self.workspace_picker.ensure_selection_visible(&entries);
    }

    #[cfg(test)]
    pub(crate) fn open_agent_picker(&mut self) {
        let terminal_runtimes = TerminalRuntimeRegistry::new();
        self.open_agent_picker_from(&terminal_runtimes);
    }

    pub(crate) fn open_agent_picker_from(&mut self, terminal_runtimes: &TerminalRuntimeRegistry) {
        self.agent_picker = PickerState::default();
        self.mode = Mode::AgentPicker;
        let entries = agent_picker_entries_from(self, terminal_runtimes);
        let viewport = self.picker_viewport();
        if let Some(idx) = entries.iter().position(|entry| entry.is_current) {
            self.agent_picker.selected = idx;
        }
        self.agent_picker.search_focused = true;
        self.agent_picker.viewport = viewport;
        self.agent_picker.ensure_selection_visible(&entries);
    }

    pub(crate) fn workspace_picker_entries_from(
        &self,
        terminal_runtimes: &TerminalRuntimeRegistry,
    ) -> Vec<PickerEntry> {
        workspace_picker_entries_from(self, terminal_runtimes)
    }

    pub(crate) fn agent_picker_entries_from(
        &self,
        terminal_runtimes: &TerminalRuntimeRegistry,
    ) -> Vec<PickerEntry> {
        agent_picker_entries_from(self, terminal_runtimes)
    }
}

impl App {
    pub(crate) fn open_workspace_picker_via_state(&mut self) {
        self.state
            .open_workspace_picker_from(&self.terminal_runtimes);
    }

    pub(crate) fn open_agent_picker_via_state(&mut self) {
        self.state.open_agent_picker_from(&self.terminal_runtimes);
    }

    pub(crate) fn accept_workspace_picker_selection(&mut self) {
        let Some(entry) = self
            .state
            .workspace_picker_entries_from(&self.terminal_runtimes)
            .get(
                self.state
                    .workspace_picker
                    .selected_entry_index(
                        &self
                            .state
                            .workspace_picker_entries_from(&self.terminal_runtimes),
                    )
                    .unwrap_or(0),
            )
            .cloned()
        else {
            super::input::modal::leave_modal(&mut self.state);
            return;
        };
        let PickerTarget::Workspace { ws_idx } = entry.target else {
            return;
        };
        self.state.mode = Mode::Terminal;
        self.focus_workspace_idx_via_api(ws_idx);
    }

    pub(crate) fn accept_agent_picker_selection(&mut self) {
        let Some(entry) = self
            .state
            .agent_picker_entries_from(&self.terminal_runtimes)
            .get(
                self.state
                    .agent_picker
                    .selected_entry_index(
                        &self
                            .state
                            .agent_picker_entries_from(&self.terminal_runtimes),
                    )
                    .unwrap_or(0),
            )
            .cloned()
        else {
            super::input::modal::leave_modal(&mut self.state);
            return;
        };
        let PickerTarget::AgentPane { ws_idx, pane_id } = entry.target else {
            return;
        };
        self.state.mode = Mode::Terminal;
        self.focus_pane_internal_via_api(ws_idx, pane_id);
    }

    /// Focus the first agent panel entry, if any — the keyboard entry point
    /// into the agents list.
    pub(crate) fn focus_first_agent_panel_entry(&mut self) {
        let entries = crate::ui::agent_panel_entries(&self.state);
        let Some(entry) = entries.first() else {
            return;
        };
        self.focus_pane_internal_via_api(entry.ws_idx, entry.pane_id);
        self.state.ensure_agent_panel_entry_visible(0);
    }

    /// Interactive entry point for picker key handling. Pure keys are resolved
    /// on AppState; Enter is deferred through a request flag so both the local
    /// and headless event loops accept through the runtime API.
    pub(crate) fn handle_picker_key(&mut self, key: crossterm::event::KeyEvent) {
        match (self.state.mode, key.code) {
            (Mode::WorkspacePicker, crossterm::event::KeyCode::Enter) => {
                self.state.request_accept_workspace_picker = true;
            }
            (Mode::AgentPicker, crossterm::event::KeyCode::Enter) => {
                self.state.request_accept_agent_picker = true;
            }
            (Mode::WorkspacePicker, _) => {
                super::input::modal::handle_workspace_picker_key(
                    &mut self.state,
                    &self.terminal_runtimes,
                    key,
                );
            }
            (Mode::AgentPicker, _) => {
                super::input::modal::handle_agent_picker_key(
                    &mut self.state,
                    &self.terminal_runtimes,
                    key,
                );
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::input::modal::handle_workspace_picker_key;
    use crate::app::state::text_matches_query;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn esc() -> KeyEvent {
        KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)
    }

    fn workspace_picker_state(names: &[&str]) -> AppState {
        let mut state = AppState::test_new();
        state.workspaces = names
            .iter()
            .enumerate()
            .map(|(idx, name)| {
                let mut ws = crate::workspace::Workspace::test_new(name);
                // `Workspace::test_new` reuses the process cwd for every
                // workspace; give each one a distinct directory that shares no
                // text with its label so directory matching is observable.
                ws.identity_cwd = format!("/tmp/herdr-picker-test/checkout-{idx}").into();
                ws
            })
            .collect();
        if !state.workspaces.is_empty() {
            state.active = Some(0);
            state.selected = 0;
        }
        state
    }

    #[test]
    fn workspace_picker_opens_with_current_workspace_selected() {
        let mut state = workspace_picker_state(&["alpha", "beta", "gamma"]);
        state.switch_workspace(1);
        state.open_workspace_picker();
        assert_eq!(state.mode, Mode::WorkspacePicker);
        let entries = state.workspace_picker_entries_from(&TerminalRuntimeRegistry::new());
        assert_eq!(entries.len(), 3);
        assert_eq!(state.workspace_picker.selected, 1);
        assert!(entries[1].is_current);
    }

    #[test]
    fn workspace_picker_filters_by_name_and_dir() {
        let mut state = workspace_picker_state(&["alpha", "beta", "gamma"]);
        state.open_workspace_picker();
        let runtimes = TerminalRuntimeRegistry::new();
        let entries = state.workspace_picker_entries_from(&runtimes);
        state.workspace_picker.query = "alp".to_string();
        let indices = state.workspace_picker.filtered_indices(&entries);
        assert_eq!(indices.len(), 1);
        assert_eq!(entries[indices[0]].label, "alpha");

        // Directories are searchable too.
        state.workspace_picker.query = "checkout-2".to_string();
        let indices = state.workspace_picker.filtered_indices(&entries);
        assert_eq!(indices.len(), 1);
        assert_eq!(entries[indices[0]].label, "gamma");
    }

    #[test]
    fn picker_query_change_selects_first_match() {
        let mut state = workspace_picker_state(&["alpha", "beta", "alps"]);
        state.open_workspace_picker();
        let runtimes = TerminalRuntimeRegistry::new();
        let entries = state.workspace_picker_entries_from(&runtimes);
        state.workspace_picker.query = "alp".to_string();
        state.workspace_picker.select_first_match(&entries);
        assert_eq!(
            state.workspace_picker.selected_entry_index(&entries),
            Some(0)
        );
    }

    #[test]
    fn picker_selection_moves_within_filtered_list() {
        let mut state = workspace_picker_state(&["alpha", "beta", "alps"]);
        state.open_workspace_picker();
        let runtimes = TerminalRuntimeRegistry::new();
        let entries = state.workspace_picker_entries_from(&runtimes);
        state.workspace_picker.query = "alp".to_string();
        state.workspace_picker.select_first_match(&entries);
        state.workspace_picker.move_selection(&entries, 1);
        let selected = state
            .workspace_picker
            .selected_entry_index(&entries)
            .expect("selection");
        assert_eq!(entries[selected].label, "alps");
        state.workspace_picker.move_selection(&entries, 1);
        let selected = state
            .workspace_picker
            .selected_entry_index(&entries)
            .expect("selection");
        assert_eq!(entries[selected].label, "alps");
        state.workspace_picker.move_selection(&entries, -1);
        let selected = state
            .workspace_picker
            .selected_entry_index(&entries)
            .expect("selection");
        assert_eq!(entries[selected].label, "alpha");
    }

    #[test]
    fn pickers_open_ready_to_type() {
        let mut state = workspace_picker_state(&["alpha", "beta"]);
        state.open_workspace_picker();
        assert!(state.workspace_picker.search_focused);
        assert!(state.workspace_picker.query.is_empty());

        state.open_agent_picker();
        assert!(state.agent_picker.search_focused);
    }

    #[test]
    fn esc_closes_an_untouched_picker_but_steps_back_once_filtered() {
        let mut state = workspace_picker_state(&["alpha", "beta"]);
        let runtimes = TerminalRuntimeRegistry::new();

        // A query in flight: Esc drops to the list and keeps the filter.
        state.open_workspace_picker();
        state.workspace_picker.query = "alp".to_string();
        handle_workspace_picker_key(&mut state, &runtimes, esc());
        assert_eq!(state.mode, Mode::WorkspacePicker);
        assert!(!state.workspace_picker.search_focused);
        assert_eq!(state.workspace_picker.query, "alp");

        // Nothing typed yet: Esc closes outright.
        state.open_workspace_picker();
        handle_workspace_picker_key(&mut state, &runtimes, esc());
        assert_ne!(state.mode, Mode::WorkspacePicker);
    }

    #[test]
    fn picker_does_not_scroll_when_the_whole_list_fits_the_viewport() {
        let names: Vec<String> = (0..12).map(|idx| format!("ws-{idx}")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut state = workspace_picker_state(&refs);
        state.open_workspace_picker();
        let entries = state.workspace_picker_entries_from(&TerminalRuntimeRegistry::new());

        state.workspace_picker.viewport = 20;
        state.workspace_picker.selected = 11;
        state.workspace_picker.ensure_selection_visible(&entries);
        assert_eq!(state.workspace_picker.scroll, 0);

        // A short viewport still scrolls just enough to reveal the selection.
        state.workspace_picker.viewport = 5;
        state.workspace_picker.ensure_selection_visible(&entries);
        assert_eq!(state.workspace_picker.scroll, 7);
    }

    #[test]
    fn agent_picker_opens_empty_without_agents() {
        let mut state = workspace_picker_state(&["alpha"]);
        state.open_agent_picker();
        assert_eq!(state.mode, Mode::AgentPicker);
        let entries = state.agent_picker_entries_from(&TerminalRuntimeRegistry::new());
        assert!(entries.is_empty());
    }

    #[test]
    fn text_matching_is_multi_needle_case_insensitive() {
        assert!(text_matches_query("alp repo", "Alpha /home/repo"));
        assert!(!text_matches_query("alp beta", "Alpha /home/repo"));
    }
}
