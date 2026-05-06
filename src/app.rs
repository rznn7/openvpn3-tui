use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::widgets::ListState;

use crate::openvpn::{self, Config, Session, SessionState};

#[derive(Debug, PartialEq)]
pub enum ActiveView {
    Sessions,
    Configs,
}

const STATUS_TTL: Duration = Duration::from_secs(3);
const POLL_INTERVAL: Duration = Duration::from_secs(2);
const START_POLL_WINDOW: Duration = Duration::from_secs(15);

pub struct StatusMessage {
    pub text: String,
    pub is_error: bool,
    pub created_at: Instant,
}

pub struct App {
    pub active_view: ActiveView,
    pub sessions: Vec<Session>,
    pub session_state: ListState,
    pub configs: Vec<Config>,
    pub config_state: ListState,
    pub stats_text: Option<String>,
    pub status_message: Option<StatusMessage>,
    pub should_quit: bool,
    last_refresh: Instant,
    poll_until: Option<Instant>,
}

impl App {
    pub fn new() -> Self {
        Self {
            active_view: ActiveView::Sessions,
            sessions: vec![],
            session_state: ListState::default(),
            configs: vec![],
            config_state: ListState::default(),
            stats_text: None,
            status_message: None,
            should_quit: false,
            last_refresh: Instant::now(),
            poll_until: None,
        }
    }

    fn has_transient_sessions(&self) -> bool {
        self.sessions.iter().any(|s| {
            matches!(s.state, SessionState::Connecting | SessionState::Reconnecting | SessionState::WebAuthRequired | SessionState::Disconnecting)
        })
    }

    pub fn refresh(&mut self) {
        self.last_refresh = Instant::now();
        match openvpn::list_sessions() {
            Ok(sessions) => {
                self.sessions = sessions;
                // Keep selection in bounds
                if self.sessions.is_empty() {
                    self.session_state.select(None);
                } else {
                    let sel = self.session_state.selected().unwrap_or(0);
                    self.session_state
                        .select(Some(sel.min(self.sessions.len() - 1)));
                }
            }
            Err(e) => {
                self.sessions = vec![];
                self.session_state.select(None);
                self.set_error(format!("sessions-list: {e}"));
            }
        }

        match openvpn::list_configs() {
            Ok(configs) => {
                self.configs = configs;
                if self.configs.is_empty() {
                    self.config_state.select(None);
                } else {
                    let sel = self.config_state.selected().unwrap_or(0);
                    self.config_state
                        .select(Some(sel.min(self.configs.len() - 1)));
                }
            }
            Err(e) => {
                self.configs = vec![];
                self.config_state.select(None);
                self.set_error(format!("configs-list: {e}"));
            }
        }
    }

    pub fn switch_view(&mut self) {
        self.active_view = match self.active_view {
            ActiveView::Sessions => ActiveView::Configs,
            ActiveView::Configs => ActiveView::Sessions,
        };
        self.stats_text = None;
    }

    pub fn next_item(&mut self) {
        match self.active_view {
            ActiveView::Sessions => {
                if self.sessions.is_empty() {
                    return;
                }
                let i = match self.session_state.selected() {
                    Some(i) => (i + 1) % self.sessions.len(),
                    None => 0,
                };
                self.session_state.select(Some(i));
            }
            ActiveView::Configs => {
                if self.configs.is_empty() {
                    return;
                }
                let i = match self.config_state.selected() {
                    Some(i) => (i + 1) % self.configs.len(),
                    None => 0,
                };
                self.config_state.select(Some(i));
            }
        }
    }

    pub fn previous_item(&mut self) {
        match self.active_view {
            ActiveView::Sessions => {
                if self.sessions.is_empty() {
                    return;
                }
                let i = match self.session_state.selected() {
                    Some(0) | None => self.sessions.len() - 1,
                    Some(i) => i - 1,
                };
                self.session_state.select(Some(i));
            }
            ActiveView::Configs => {
                if self.configs.is_empty() {
                    return;
                }
                let i = match self.config_state.selected() {
                    Some(0) | None => self.configs.len() - 1,
                    Some(i) => i - 1,
                };
                self.config_state.select(Some(i));
            }
        }
    }

    fn selected_session(&self) -> Option<&Session> {
        self.session_state
            .selected()
            .and_then(|i| self.sessions.get(i))
    }

    fn selected_config(&self) -> Option<&Config> {
        self.config_state
            .selected()
            .and_then(|i| self.configs.get(i))
    }

    pub fn disconnect_selected(&mut self) {
        let (path, name) = match self.selected_session() {
            Some(s) => (s.path.clone(), s.config_name.clone()),
            None => return,
        };
        match openvpn::disconnect(&path) {
            Ok(_) => {
                self.set_ok(format!("Disconnected: {name}"));
                self.refresh();
            }
            Err(e) => self.set_error(format!("disconnect: {e}")),
        }
    }

    pub fn pause_resume_selected(&mut self) {
        let (path, name, state) = match self.selected_session() {
            Some(s) => (s.path.clone(), s.config_name.clone(), s.state.clone()),
            None => return,
        };
        let result = if state == SessionState::Paused {
            openvpn::resume(&path)
        } else {
            openvpn::pause(&path)
        };
        match result {
            Ok(_) => {
                let action = if state == SessionState::Paused { "Resumed" } else { "Paused" };
                self.set_ok(format!("{action}: {name}"));
                self.refresh();
            }
            Err(e) => self.set_error(format!("pause/resume: {e}")),
        }
    }

    pub fn restart_selected(&mut self) {
        let (path, name) = match self.selected_session() {
            Some(s) => (s.path.clone(), s.config_name.clone()),
            None => return,
        };
        match openvpn::restart(&path) {
            Ok(_) => {
                self.set_ok(format!("Restarted: {name}"));
                self.refresh();
            }
            Err(e) => self.set_error(format!("restart: {e}")),
        }
    }

    pub fn show_stats_selected(&mut self) {
        let (path, name) = match self.selected_session() {
            Some(s) => (s.path.clone(), s.config_name.clone()),
            None => return,
        };
        match openvpn::session_stats(&path) {
            Ok(output) => self.stats_text = Some(output),
            Err(e) => self.set_error(format!("stats ({name}): {e}")),
        }
    }

    pub fn start_selected_config(&mut self) {
        let name = match self.selected_config() {
            Some(c) => c.name.clone(),
            None => return,
        };
        if self.sessions.iter().any(|s| s.config_name == name) {
            self.set_error(format!("Session already active for: {name}"));
            return;
        }
        match openvpn::start_session(&name) {
            Ok(()) => {
                self.poll_until = Some(Instant::now() + START_POLL_WINDOW);
                self.set_ok(format!("Starting: {name}…"));
            }
            Err(e) => self.set_error(format!("start: {e}")),
        }
    }

    pub fn tick(&mut self) {
        if let Some(ref msg) = self.status_message {
            if msg.created_at.elapsed() >= STATUS_TTL {
                self.status_message = None;
            }
        }
        let waiting_for_start = self.poll_until.map_or(false, |t| Instant::now() < t);
        if (self.has_transient_sessions() || waiting_for_start)
            && self.last_refresh.elapsed() >= POLL_INTERVAL
        {
            self.refresh();
            // Stop forced polling once sessions have appeared and stabilised
            if waiting_for_start && !self.sessions.is_empty() && !self.has_transient_sessions() {
                self.poll_until = None;
            }
        }
    }

    fn set_ok(&mut self, msg: String) {
        self.status_message = Some(StatusMessage {
            text: msg,
            is_error: false,
            created_at: Instant::now(),
        });
    }

    fn set_error(&mut self, msg: String) {
        self.status_message = Some(StatusMessage {
            text: msg,
            is_error: true,
            created_at: Instant::now(),
        });
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        // Global quit: q or Ctrl-c
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            self.should_quit = true;
            return;
        }

        match key.code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Char('r') => {
                self.refresh();
                self.set_ok("Refreshed".into());
            }
            KeyCode::Tab | KeyCode::Char('l') | KeyCode::Right => self.switch_view(),
            KeyCode::Char('h') | KeyCode::Left => self.switch_view(),
            KeyCode::Char('j') | KeyCode::Down => self.next_item(),
            KeyCode::Char('k') | KeyCode::Up => self.previous_item(),
            KeyCode::Esc => {
                self.stats_text = None;
                self.status_message = None;
            }
            // Session-specific
            KeyCode::Char('d') if self.active_view == ActiveView::Sessions => {
                self.disconnect_selected()
            }
            KeyCode::Char('p') if self.active_view == ActiveView::Sessions => {
                self.pause_resume_selected()
            }
            KeyCode::Char('R') if self.active_view == ActiveView::Sessions => {
                self.restart_selected()
            }
            KeyCode::Char('s') if self.active_view == ActiveView::Sessions => {
                self.show_stats_selected()
            }
            // Config-specific
            KeyCode::Enter if self.active_view == ActiveView::Configs => {
                self.start_selected_config()
            }
            _ => {}
        }
    }
}
