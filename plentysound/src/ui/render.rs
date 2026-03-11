use crate::client::{ClientAppState, Panel};
use crate::ui::interaction::{InteractionManager, InteractionRegion};
use crate::widgets::bars::{AudioFxBar, AudioFxBarProps, PlaybackProgressBar, VolumeBar, VolumeBarProps};
use crate::widgets::buttons::{AddButton, AddButtonProps};
use crate::widgets::lists::{SinkList, SinkListProps, SongList, SongListProps};
use crate::widgets::modals::{FileBrowserModal, FileBrowserModalProps};
#[cfg(feature = "transcriber")]
use crate::widgets::bindings::{WordBindingsList, WordBindingsListProps};
#[cfg(feature = "transcriber")]
use crate::widgets::buttons::{WordDetectorButton, WordDetectorButtonProps};
#[cfg(feature = "transcriber")]
use crate::widgets::modals::{ListPickerModal, ListPickerModalProps, TextInputModal, TextInputModalProps};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::Paragraph,
    Frame,
};

#[cfg(feature = "transcriber")]
use crate::client::TranscriberOverlay;
#[cfg(feature = "transcriber")]
use crate::protocol::WordDetectorStatus;

/// Main UI rendering function
///
/// Orchestrates the rendering of all UI components by creating widget instances
/// and delegating to specialized rendering functions for layout and composition.
pub fn draw(f: &mut Frame, app_state: &mut ClientAppState) {
    // Reset interaction manager for this frame
    app_state.interaction = InteractionManager::new();

    let size = f.area();

    // Calculate progress bar space based on active playbacks (max 3)
    let num_playbacks = app_state.daemon_state.active_playbacks.len().min(3);
    let progress_height = num_playbacks as u16;

    let outer = Layout::default()
        .direction(Direction::Vertical)
        .constraints(if progress_height > 0 {
            vec![
                Constraint::Min(1),
                Constraint::Length(progress_height),
                Constraint::Length(1),
            ]
        } else {
            vec![Constraint::Min(1), Constraint::Length(1)]
        })
        .split(size);

    let main_area = outer[0];
    let (progress_area, help_area) = if progress_height > 0 {
        (Some(outer[1]), outer[2])
    } else {
        (None, outer[1])
    };

    let main_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(30), Constraint::Percentage(70)])
        .split(main_area);

    let left_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(1),
            Constraint::Length(3),
            Constraint::Length(5),
        ])
        .split(main_chunks[0]);

    app_state.interaction.register(InteractionRegion::Sinks, left_chunks[0]);
    app_state.interaction.register(InteractionRegion::Volume, left_chunks[1]);
    app_state.interaction.register(InteractionRegion::AudioFx, left_chunks[2]);

    draw_sinks_panel(f, app_state, left_chunks[0]);
    draw_volume_bar(f, app_state, left_chunks[1]);
    draw_audio_fx_panel(f, app_state, left_chunks[2]);
    draw_right_panel(f, app_state, main_chunks[1]);

    // Render progress bars if any active playbacks
    if let Some(area) = progress_area {
        draw_progress_bars(f, app_state, area);
    }

    if let Some(msg) = &app_state.status_message {
        let help = Paragraph::new(Line::from(Span::styled(
            msg.as_str(),
            Style::default().fg(Color::Red),
        )));
        f.render_widget(help, help_area);
    } else {
        let help_text = help_text_for_state(app_state);
        let help = Paragraph::new(Line::from(Span::styled(
            help_text,
            Style::default().fg(Color::DarkGray),
        )));
        f.render_widget(help, help_area);
    }

    if let Some(fb) = &app_state.file_browser {
        draw_file_browser(f, fb, size);
    }

    #[cfg(feature = "transcriber")]
    if let Some(overlay) = &app_state.transcriber_overlay {
        match overlay {
            TranscriberOverlay::SelectSource { selected } => {
                draw_source_select_overlay(f, app_state, size, *selected);
            }
            TranscriberOverlay::SelectOutput { selected } => {
                draw_output_select_overlay(f, app_state, size, *selected);
            }
            TranscriberOverlay::EnterWord { input } => {
                draw_word_input_overlay(f, size, input);
            }
            TranscriberOverlay::PickSong { word, selected } => {
                draw_song_picker_overlay(f, app_state, size, word, *selected);
            }
        }
    }
}

fn help_text_for_state(app_state: &ClientAppState) -> &'static str {
    if app_state.file_browser.is_some() {
        return "[Up/Down] Navigate  [Enter] Open  [Backspace] Parent dir  [Esc] Close";
    }
    #[cfg(feature = "transcriber")]
    if app_state.transcriber_overlay.is_some() {
        return "[Up/Down] Navigate  [Enter] Select  [Esc] Close";
    }
    #[cfg(feature = "transcriber")]
    if app_state.focus == Panel::WordBindings {
        return "[Left/Right] Switch panel  [Up/Down] Navigate  [d] Delete binding  [Tab/Shift+Tab] Cycle panels";
    }
    "[Left/Right] Switch panel  [Up/Down] Navigate  [Enter] Select  [d] Delete song  [r] Refresh  [Tab/Shift+Tab] Cycle  [q] Quit"
}

fn draw_sinks_panel(f: &mut Frame, app_state: &ClientAppState, area: Rect) {
    let widget = SinkList::new(SinkListProps {
        sinks: &app_state.daemon_state.sinks,
        selected: app_state.daemon_state.selected_sink,
        focused: app_state.focus == Panel::Sinks,
    });
    widget.render_with_tooltip(f, area);
}

fn draw_volume_bar(f: &mut Frame, app_state: &ClientAppState, area: Rect) {
    let widget = VolumeBar::new(VolumeBarProps {
        volume: app_state.daemon_state.volume,
        focused: app_state.focus == Panel::Volume,
    });
    f.render_widget(&widget, area);
}

fn draw_audio_fx_panel(f: &mut Frame, app_state: &ClientAppState, area: Rect) {
    let widget = AudioFxBar::new(AudioFxBarProps {
        comfort_noise: app_state.daemon_state.comfort_noise,
        eq_mid_boost: app_state.daemon_state.eq_mid_boost,
        focused: app_state.focus == Panel::AudioFx,
        selected: app_state.selected_fx,
    });
    f.render_widget(&widget, area);
}

fn draw_right_panel(f: &mut Frame, app_state: &mut ClientAppState, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(1)])
        .split(area);

    let button_row = chunks[0];
    let songs_area = chunks[1];
    app_state.interaction.register(InteractionRegion::Songs, songs_area);

    #[cfg(feature = "transcriber")]
    {
        // Split button row: AddButton (50%) | WordDetectorButton (50%)
        let btn_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(button_row);

        app_state.interaction.register(InteractionRegion::AddButton, btn_chunks[0]);
        app_state.interaction.register(InteractionRegion::WordDetectorButton, btn_chunks[1]);

        draw_add_button(f, app_state, btn_chunks[0]);
        draw_word_detector_button(f, app_state, btn_chunks[1]);
    }

    #[cfg(not(feature = "transcriber"))]
    {
        app_state.interaction.register(InteractionRegion::AddButton, button_row);
        draw_add_button(f, app_state, button_row);
    }

    draw_songs_panel(f, app_state, songs_area);
}

fn draw_add_button(f: &mut Frame, app_state: &ClientAppState, area: Rect) {
    let widget = AddButton::new(AddButtonProps {
        focused: app_state.focus == Panel::AddButton,
    });
    f.render_widget(&widget, area);
}

#[cfg(feature = "transcriber")]
fn draw_word_detector_button(f: &mut Frame, app_state: &ClientAppState, area: Rect) {
    let widget = WordDetectorButton::new(WordDetectorButtonProps {
        focused: app_state.focus == Panel::WordDetectorButton,
        status: app_state.daemon_state.word_detector_status.clone(),
    });
    f.render_widget(&widget, area);
}

fn draw_songs_panel(f: &mut Frame, app_state: &mut ClientAppState, area: Rect) {
    #[cfg(feature = "transcriber")]
    {
        let show_bindings = matches!(
            app_state.daemon_state.word_detector_status,
            WordDetectorStatus::Ready | WordDetectorStatus::Running
        );
        if show_bindings {
            let h_chunks = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
                .split(area);
            app_state.interaction.register(InteractionRegion::Songs, h_chunks[0]);
            app_state.interaction.register(InteractionRegion::WordBindings, h_chunks[1]);
            draw_song_list(f, app_state, h_chunks[0]);
            draw_word_bindings_panel(f, app_state, h_chunks[1]);
            return;
        }
    }
    draw_song_list(f, app_state, area);
}

fn draw_song_list(f: &mut Frame, app_state: &ClientAppState, area: Rect) {
    let active_song_names: Vec<&str> = app_state
        .daemon_state
        .active_playbacks
        .iter()
        .map(|pb| pb.song_name.as_str())
        .collect();
    let widget = SongList::new(SongListProps {
        songs: &app_state.daemon_state.songs,
        selected: app_state.daemon_state.selected_song,
        now_playing: app_state.daemon_state.now_playing.as_deref(),
        active_song_names,
        focused: app_state.focus == Panel::Songs,
    });
    f.render_widget(&widget, area);
}

#[cfg(feature = "transcriber")]
fn draw_word_bindings_panel(f: &mut Frame, app_state: &ClientAppState, area: Rect) {
    let bindings: Vec<(usize, &crate::protocol::WordMapping)> = if !app_state.daemon_state.songs.is_empty() {
        let selected_path = &app_state.daemon_state.songs[app_state.daemon_state.selected_song].path;
        app_state.daemon_state
            .word_mappings
            .iter()
            .enumerate()
            .filter(|(_, wm)| wm.song_path == *selected_path)
            .collect()
    } else {
        Vec::new()
    };
    let widget = WordBindingsList::new(WordBindingsListProps {
        bindings: &bindings,
        selected: app_state.selected_word_binding,
        focused: app_state.focus == Panel::WordBindings,
    });
    f.render_widget(&widget, area);
}

fn draw_file_browser(f: &mut Frame, fb: &crate::filebrowser::FileBrowser, area: Rect) {
    let widget = FileBrowserModal::new(FileBrowserModalProps { browser: fb });
    widget.render_with_overlay(f, area);
}

#[cfg(feature = "transcriber")]
fn draw_source_select_overlay(f: &mut Frame, app_state: &ClientAppState, area: Rect, selected: usize) {
    let input_sinks: Vec<_> = app_state.daemon_state
        .sinks
        .iter()
        .filter(|s| s.kind == "Input")
        .map(|s| s.description.clone())
        .collect();

    let widget = ListPickerModal::new(ListPickerModalProps {
        title: "Select Audio Source",
        items: input_sinks,
        selected,
    });
    widget.render_with_overlay(f, area);
}

#[cfg(feature = "transcriber")]
fn draw_output_select_overlay(f: &mut Frame, app_state: &ClientAppState, area: Rect, selected: usize) {
    let output_sinks: Vec<_> = app_state.daemon_state
        .sinks
        .iter()
        .filter(|s| s.kind == "Output")
        .map(|s| s.description.clone())
        .collect();

    let widget = ListPickerModal::new(ListPickerModalProps {
        title: "Select Audio Output",
        items: output_sinks,
        selected,
    });
    widget.render_with_overlay(f, area);
}

#[cfg(feature = "transcriber")]
fn draw_word_input_overlay(f: &mut Frame, area: Rect, input: &crate::textinput::TextInput) {
    let widget = TextInputModal::new(TextInputModalProps {
        title: "Enter Word to Detect",
        input,
        hint: Some("Type a word, then press Enter"),
    });
    widget.render_with_overlay(f, area);
}

#[cfg(feature = "transcriber")]
fn draw_song_picker_overlay(
    f: &mut Frame,
    app_state: &ClientAppState,
    area: Rect,
    word: &str,
    selected: usize,
) {
    let song_names: Vec<_> = app_state.daemon_state
        .songs
        .iter()
        .map(|song| song.name.clone())
        .collect();

    let title = format!("Pick Song for \"{}\"", word);
    let widget = ListPickerModal::new(ListPickerModalProps {
        title: &title,
        items: song_names,
        selected,
    });
    widget.render_with_overlay(f, area);
}

fn draw_progress_bars(f: &mut Frame, app_state: &ClientAppState, area: Rect) {
    let num_bars = app_state.daemon_state.active_playbacks.len().min(3);
    if num_bars == 0 {
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(vec![Constraint::Length(1); num_bars])
        .split(area);

    for (i, playback) in app_state.daemon_state.active_playbacks.iter().take(3).enumerate() {
        let widget = PlaybackProgressBar::new(playback);
        f.render_widget(&widget, chunks[i]);
    }
}
