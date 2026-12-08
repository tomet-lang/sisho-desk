//! What each tab shows, drawn into an in-memory terminal. No real terminal is
//! needed: the buffer the widgets are drawn into is read back as text.

use std::fs;
use std::path::PathBuf;

use ratatui::Terminal;
use ratatui::backend::TestBackend;

use crate::ui;
use sisho_desk_core::app::{ActiveTab, App, PendingConfirm};

/// A vault in a fresh temporary place, removed when dropped.
struct Vault(PathBuf);

impl Vault {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("sisho-desk-{nanos}-{name}"));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.0.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn with_documents(name: &str) -> Self {
        let vault = Self::new(name);
        vault.write("vault.config.tmt", "::kind(config)\n");
        vault.write("notes/alpha.tmt", "::kind(note)\n\n=[ Alpha ]\n\nFirst.\n");
        vault.write("legacy/old.md", "# Legacy\n\nAn old page.\n");
        vault
    }
}

impl Drop for Vault {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The screen as text, one line per row.
fn screen_of(width: u16, height: u16, draw: impl FnOnce(&mut ratatui::Frame)) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(draw).unwrap();
    let buffer = terminal.backend().buffer();
    buffer
        .content()
        .chunks(usize::from(width))
        .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

fn app_on(vault: &Vault) -> App {
    App::new(vault.0.clone(), None)
}

fn draw_tab(app: &mut App, tab: ActiveTab, width: u16, height: u16) -> String {
    app.active_tab = tab;
    app.refresh_status();
    screen_of(width, height, |frame| ui::draw(frame, app))
}

#[test]
fn the_explorer_lists_the_files_of_the_vault() {
    let vault = Vault::with_documents("explorer");
    let mut app = app_on(&vault);
    let screen = draw_tab(&mut app, ActiveTab::Explorer, 120, 40);

    assert!(screen.contains("sisho-desk"), "{screen}");
    assert!(screen.contains("config: vault.config.tmt"), "{screen}");
    assert!(screen.contains("Workspace File Explorer"), "{screen}");
    assert!(screen.contains("alpha.tmt"), "{screen}");
    assert!(screen.contains("old.md"), "{screen}");
}

#[test]
fn every_tab_has_its_own_panes() {
    let vault = Vault::with_documents("tabs");
    let mut app = app_on(&vault);

    for (tab, title) in [
        (ActiveTab::Explorer, "Workspace File Explorer"),
        (ActiveTab::Migration, "Migration Tree (.md -> .tmt)"),
        (ActiveTab::BatchMeta, "Tomet Files (.tmt)"),
        (ActiveTab::StructuralGrep, "Structural Search Matches"),
    ] {
        let screen = draw_tab(&mut app, tab, 120, 40);
        assert!(screen.contains(title), "{title:?} is missing:\n{screen}");
        // The unified tab bar and footer are on every screen.
        assert!(screen.contains("[1] Explorer"), "{screen}");
        assert!(screen.contains("[2] Migration"), "{screen}");
        assert!(screen.contains("[3] Batch Meta"), "{screen}");
        assert!(screen.contains("[4] Structural Grep"), "{screen}");
        assert!(screen.contains("[?] Help"), "{screen}");
    }
}

#[test]
fn the_migration_tab_finds_the_markdown_to_migrate() {
    let vault = Vault::with_documents("migration");
    let mut app = app_on(&vault);
    let screen = draw_tab(&mut app, ActiveTab::Migration, 120, 40);

    assert!(screen.contains("old.md"), "{screen}");
}

#[test]
fn the_batch_tab_lists_the_tomet_documents() {
    let vault = Vault::with_documents("batch");
    let mut app = app_on(&vault);
    let screen = draw_tab(&mut app, ActiveTab::BatchMeta, 120, 40);

    assert!(screen.contains("alpha.tmt"), "{screen}");
    assert!(screen.contains("vault.config.tmt"), "{screen}");
}

#[test]
fn an_empty_vault_still_draws_every_tab() {
    let vault = Vault::new("empty");
    let mut app = app_on(&vault);

    for tab in [
        ActiveTab::Explorer,
        ActiveTab::Migration,
        ActiveTab::BatchMeta,
        ActiveTab::StructuralGrep,
    ] {
        let screen = draw_tab(&mut app, tab, 120, 40);
        assert!(screen.contains("[1] Explorer"), "{screen}");
        assert!(screen.contains("0 documents"), "{screen}");
    }
}

#[test]
fn a_small_terminal_does_not_panic() {
    let vault = Vault::with_documents("small");
    let mut app = app_on(&vault);

    for (width, height) in [(1, 1), (10, 4), (40, 10), (80, 24)] {
        for tab in [
            ActiveTab::Explorer,
            ActiveTab::Migration,
            ActiveTab::BatchMeta,
            ActiveTab::StructuralGrep,
        ] {
            draw_tab(&mut app, tab, width, height);
        }
    }
}

#[test]
fn the_loading_screen_says_what_it_is_doing() {
    let screen = screen_of(80, 12, |frame| {
        ui::draw_loading(frame, 0, "Scanning workspace...")
    });
    assert!(screen.contains("Scanning workspace..."), "{screen}");
}

#[test]
fn the_explorer_lists_ctmt_files_with_icon_and_preview() {
    let vault = Vault::new("ctmt_render");
    vault.write("catasto.ctmt", "::upstreams{\n  foo: { git: \"...\" }\n}\n");
    vault.write("notes/alpha.tmt", "::kind(note)\n\n=[ Alpha ]\n");

    let mut app = app_on(&vault);
    let screen = draw_tab(&mut app, ActiveTab::Explorer, 120, 40);

    assert!(screen.contains("catasto.ctmt"), "{screen}");
    assert!(
        screen.contains("📦"),
        "expected ctmt icon in screen:\n{screen}"
    );
    assert!(
        screen.contains("🔷"),
        "expected tmt icon in screen:\n{screen}"
    );
    assert!(
        screen.contains(".ctmt"),
        "expected .ctmt in footer summary:\n{screen}"
    );

    // Line number separator in preview
    assert!(
        screen.contains("│"),
        "expected line number separator in preview:\n{screen}"
    );
}

#[test]
fn help_modal_renders_over_screen() {
    let vault = Vault::with_documents("help_test");
    let mut app = app_on(&vault);
    app.show_help = true;
    let screen = draw_tab(&mut app, ActiveTab::Explorer, 120, 40);

    assert!(screen.contains("Help — sisho-desk"), "{screen}");
    assert!(screen.contains("Navigation"), "{screen}");
    assert!(screen.contains("Explorer"), "{screen}");
}

#[test]
fn confirm_modal_renders_over_screen() {
    let vault = Vault::with_documents("confirm_test");
    let mut app = app_on(&vault);
    app.pending_confirm = Some(PendingConfirm {
        message: "Convert selected files?".to_string(),
    });
    let screen = draw_tab(&mut app, ActiveTab::Migration, 120, 40);

    assert!(screen.contains("Action Confirmation"), "{screen}");
    assert!(screen.contains("Convert selected files?"), "{screen}");
    assert!(screen.contains("[y / Enter]"), "{screen}");
}

#[test]
fn inline_inputs_stay_visible_in_tab_bodies() {
    let vault = Vault::with_documents("inline_inputs");
    let mut app = app_on(&vault);

    app.is_filtering_tree = true;
    app.tree_filter_input = "alpha".to_string();
    let explorer_screen = draw_tab(&mut app, ActiveTab::Explorer, 120, 40);
    assert!(explorer_screen.contains("/ alpha"), "{explorer_screen}");

    let batch_screen = draw_tab(&mut app, ActiveTab::BatchMeta, 120, 40);
    assert!(
        batch_screen.contains("Batch ::meta Input"),
        "{batch_screen}"
    );
    assert!(batch_screen.contains("author"), "{batch_screen}");

    app.query_tag_input = "note".to_string();
    let structural_screen = draw_tab(&mut app, ActiveTab::StructuralGrep, 120, 40);
    assert!(
        structural_screen.contains("Structural Query & Replace"),
        "{structural_screen}"
    );
    assert!(structural_screen.contains("note"), "{structural_screen}");
}

fn sample_switch_context(out_path: PathBuf) -> sisho_sdk::SwitchContext {
    sisho_sdk::SwitchContext {
        manifest: sisho_sdk::SwitchManifest {
            current: "desk".to_string(),
            targets: vec![
                sisho_sdk::SwitchTarget {
                    word: "desk".to_string(),
                    version: Some("0.1.0".to_string()),
                    about: Some("Interactive workspace desk".to_string()),
                },
                sisho_sdk::SwitchTarget {
                    word: "board".to_string(),
                    version: Some("0.1.0".to_string()),
                    about: Some("Kanban task board".to_string()),
                },
                sisho_sdk::SwitchTarget {
                    word: "history".to_string(),
                    version: None,
                    about: Some("Document history viewer".to_string()),
                },
            ],
        },
        out_path,
    }
}

#[test]
fn switcher_hint_and_modal_render_when_context_is_present() {
    let vault = Vault::with_documents("switcher_render");
    let mut app = app_on(&vault);
    let out_path = vault.0.join("switch-out.txt");

    let without_switcher = crate::ToolSwitcher::default();
    let screen_without = screen_of(140, 40, |frame| {
        ui::draw_with_switcher(frame, &mut app, &without_switcher);
    });
    assert!(!screen_without.contains("[x] Switch"), "{screen_without}");

    let mut switcher = crate::ToolSwitcher::with_context(Some(sample_switch_context(out_path)));
    let screen_with_hint = screen_of(140, 40, |frame| {
        ui::draw_with_switcher(frame, &mut app, &switcher);
    });
    assert!(
        screen_with_hint.contains("[x] Switch"),
        "{screen_with_hint}"
    );

    switcher.open();
    let screen_modal = screen_of(140, 40, |frame| {
        ui::draw_with_switcher(frame, &mut app, &switcher);
    });
    assert!(screen_modal.contains("Switch Tool"), "{screen_modal}");
    assert!(screen_modal.contains("board"), "{screen_modal}");
    assert!(screen_modal.contains("history"), "{screen_modal}");
    assert!(screen_modal.contains("desk"), "{screen_modal}");
}

#[test]
fn switcher_enter_writes_target_and_quits_but_ignores_current_tool() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let vault = Vault::with_documents("switcher_keys");
    let mut app = app_on(&vault);
    let out_path = vault.0.join("switch-out.txt");
    let mut switcher =
        crate::ToolSwitcher::with_context(Some(sample_switch_context(out_path.clone())));

    let key = |code| KeyEvent::new(code, KeyModifiers::NONE);

    // Open switcher with 'x' in normal mode
    crate::handle_key_event(&mut app, &mut switcher, key(KeyCode::Char('x'))).unwrap();
    assert!(switcher.is_open());

    // SwitcherState::open places cursor on first non-current item ("board" at index 1).
    // Move up to "desk" (current tool at index 0) and press Enter: must not write or quit.
    crate::handle_key_event(&mut app, &mut switcher, key(KeyCode::Up)).unwrap();
    assert_eq!(switcher.state.selected, 0);
    crate::handle_key_event(&mut app, &mut switcher, key(KeyCode::Enter)).unwrap();
    assert!(!out_path.exists());
    assert!(!app.should_quit);
    assert!(switcher.is_open());

    // Move down twice to "history" (index 2) and press Enter: writes "history" and quits.
    crate::handle_key_event(&mut app, &mut switcher, key(KeyCode::Char('j'))).unwrap();
    crate::handle_key_event(&mut app, &mut switcher, key(KeyCode::Down)).unwrap();
    assert_eq!(switcher.state.selected, 2);
    crate::handle_key_event(&mut app, &mut switcher, key(KeyCode::Enter)).unwrap();
    assert!(app.should_quit);
    assert_eq!(fs::read_to_string(&out_path).unwrap(), "history");
}
