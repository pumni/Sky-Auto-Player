//! The single source of truth for stable request/response command identifiers.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CommandSpec {
    pub(crate) invoke_name: &'static str,
    pub(crate) method: &'static str,
}

pub(crate) const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        invoke_name: "bootstrap",
        method: "app.bootstrap",
    },
    CommandSpec {
        invoke_name: "shutdown",
        method: "app.shutdown",
    },
    CommandSpec {
        invoke_name: "search_songs",
        method: "catalog.search",
    },
    CommandSpec {
        invoke_name: "get_song_detail",
        method: "catalog.detail",
    },
    CommandSpec {
        invoke_name: "reload_library",
        method: "catalog.reload",
    },
    CommandSpec {
        invoke_name: "set_library_viewport",
        method: "catalog.set_viewport",
    },
    CommandSpec {
        invoke_name: "set_song_liked",
        method: "catalog.set_liked",
    },
    CommandSpec {
        invoke_name: "get_settings",
        method: "settings.get",
    },
    CommandSpec {
        invoke_name: "patch_settings",
        method: "settings.patch",
    },
    CommandSpec {
        invoke_name: "check_for_update",
        method: "update.check",
    },
    CommandSpec {
        invoke_name: "get_update_preferences",
        method: "update.preferences.get",
    },
    CommandSpec {
        invoke_name: "patch_update_preferences",
        method: "update.preferences.patch",
    },
    CommandSpec {
        invoke_name: "begin_update_handoff",
        method: "update.begin_handoff",
    },
    CommandSpec {
        invoke_name: "prepare_playback",
        method: "playback.prepare",
    },
    CommandSpec {
        invoke_name: "start_playback",
        method: "playback.start",
    },
    CommandSpec {
        invoke_name: "stop_playback",
        method: "playback.stop",
    },
    CommandSpec {
        invoke_name: "pause_playback",
        method: "playback.pause",
    },
    CommandSpec {
        invoke_name: "resume_playback",
        method: "playback.resume",
    },
    CommandSpec {
        invoke_name: "skip_playback",
        method: "playback.skip",
    },
    CommandSpec {
        invoke_name: "set_diagnostics_enabled",
        method: "diagnostics.set_enabled",
    },
    CommandSpec {
        invoke_name: "library_list_playlists",
        method: "library.list_playlists",
    },
    CommandSpec {
        invoke_name: "library_create_playlist",
        method: "library.create_playlist",
    },
    CommandSpec {
        invoke_name: "library_rename_playlist",
        method: "library.rename_playlist",
    },
    CommandSpec {
        invoke_name: "library_delete_playlist",
        method: "library.delete_playlist",
    },
    CommandSpec {
        invoke_name: "library_add_songs",
        method: "library.add_songs",
    },
    CommandSpec {
        invoke_name: "library_remove_songs",
        method: "library.remove_songs",
    },
    CommandSpec {
        invoke_name: "library_import_local_files_to_playlist",
        method: "library.import_local_files_to_playlist",
    },
    CommandSpec {
        invoke_name: "library_import_local_folder_to_playlist",
        method: "library.import_local_folder_to_playlist",
    },
    CommandSpec {
        invoke_name: "export_sender_trace",
        method: "playback.export_sender_trace",
    },
    CommandSpec {
        invoke_name: "get_playback_status",
        method: "playback.get_status",
    },
    CommandSpec {
        invoke_name: "network_start",
        method: "network.start",
    },
    CommandSpec {
        invoke_name: "network_snapshot",
        method: "network.snapshot",
    },
    CommandSpec {
        invoke_name: "network_stop",
        method: "network.stop",
    },
];

pub(crate) const UI_EVENTS_COMMAND: &str = "subscribe_ui_events";
pub(crate) const STARTUP_WINDOW_REVEALED_COMMAND: &str = "startup_window_revealed";

const fn tauri_command_names() -> [&'static str; 35] {
    let mut names = [""; 35];
    let mut index = 0;
    while index < COMMANDS.len() {
        names[index] = COMMANDS[index].invoke_name;
        index += 1;
    }
    names[COMMANDS.len()] = UI_EVENTS_COMMAND;
    names[COMMANDS.len() + 1] = STARTUP_WINDOW_REVEALED_COMMAND;
    names
}

pub(crate) const TAURI_COMMANDS: &[&str] = &tauri_command_names();

pub(crate) fn is_complete() -> bool {
    COMMANDS.len() == 33
        && TAURI_COMMANDS.len() == COMMANDS.len() + 2
        && COMMANDS
            .iter()
            .enumerate()
            .all(|(index, spec)| TAURI_COMMANDS[index] == spec.invoke_name)
        && TAURI_COMMANDS[COMMANDS.len()] == UI_EVENTS_COMMAND
        && TAURI_COMMANDS[COMMANDS.len() + 1] == STARTUP_WINDOW_REVEALED_COMMAND
        && COMMANDS.iter().all(|spec| {
            !spec.invoke_name.is_empty()
                && !spec.method.is_empty()
                && COMMANDS
                    .iter()
                    .filter(|other| other.invoke_name == spec.invoke_name)
                    .count()
                    == 1
                && COMMANDS
                    .iter()
                    .filter(|other| other.method == spec.method)
                    .count()
                    == 1
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_command_contract_is_exactly_the_native_set() {
        assert!(is_complete());
        assert_eq!(COMMANDS.len(), 33);
        assert_eq!(
            COMMANDS[0],
            CommandSpec {
                invoke_name: "bootstrap",
                method: "app.bootstrap"
            }
        );
        assert_eq!(
            COMMANDS[27],
            CommandSpec {
                invoke_name: "library_import_local_folder_to_playlist",
                method: "library.import_local_folder_to_playlist"
            }
        );
        assert_eq!(
            COMMANDS[28],
            CommandSpec {
                invoke_name: "export_sender_trace",
                method: "playback.export_sender_trace",
            }
        );
        assert_eq!(
            COMMANDS[29],
            CommandSpec {
                invoke_name: "get_playback_status",
                method: "playback.get_status",
            }
        );
        assert_eq!(UI_EVENTS_COMMAND, "subscribe_ui_events");
        assert_eq!(TAURI_COMMANDS.len(), 35);
        assert_eq!(TAURI_COMMANDS[0], "bootstrap");
        assert_eq!(TAURI_COMMANDS[33], UI_EVENTS_COMMAND);
        assert_eq!(TAURI_COMMANDS[34], STARTUP_WINDOW_REVEALED_COMMAND);
    }
}
