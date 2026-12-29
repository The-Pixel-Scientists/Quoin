// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Quoin shell: windows, menus, files and the Typst compiler built in.

pub mod assistant;
pub mod chapters;
mod clip;
pub mod compare;
pub mod copies;
mod crop;
pub mod data;
pub mod dialogs;
pub mod document;
pub mod drops;
pub mod editor;
pub mod files;
pub mod frames;
pub mod guard;
pub mod held;
mod here;
pub mod import;
mod licences;
pub mod made;
mod menu;
pub mod packages;
mod parcel;
mod place;
pub mod presets;
pub mod print;
mod prompts;
mod publish;
#[cfg(test)]
mod random_writer;
mod retemplate;
mod reviewed;
pub mod samples;
pub mod search;
mod setter;
pub mod spell;
pub mod starters;
mod steady;
mod styles;
pub mod tally;
pub mod unsaved;
pub mod update;
pub mod versions;
pub mod watch;
pub mod whole;

mod grammar;
mod sources;
mod tidy;
mod turn;
mod zotero;

use quoin_versions::words;

use std::path::Path;

use tauri::{Manager, WindowEvent};

pub fn run() {
    steady::install();
    #[cfg(target_os = "linux")]
    nvidia_workaround();

    // The page takes drops itself (issue #31), except on Linux, where it
    // cannot read what was dropped (drops.rs).
    #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
    let mut context = tauri::generate_context!();
    #[cfg(target_os = "linux")]
    for window in &mut context.config_mut().app.windows {
        window.drag_drop_enabled = true;
    }

    let app = tauri::Builder::default()
        // A second launch, such as a double-clicked .typ file, hands its
        // documents to the running app instead of starting another.
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            files::open_from_system(app, files::paths_from_args(args, Path::new(&cwd)));
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(guard::stay())
        .on_menu_event(|app, event| menu::on_menu_event(app, event.id().as_ref()))
        .on_window_event(|window, event| {
            guard::on_window_event(window, event);
            if let WindowEvent::DragDrop(drop) = event {
                drops::on_drag_drop(window, &window.state::<drops::Drops>(), drop);
            }
            if let WindowEvent::Destroyed = event {
                window.state::<document::Documents>().close(window.label());
                window.state::<compare::Comparisons>().close(window.label());
                window.state::<drops::Drops>().forget(window.label());
                window
                    .state::<retemplate::LastSwaps>()
                    .forget(window.label());
                window.state::<unsaved::Unsaved>().forget(window.label());
            }
        })
        // A page that starts again has lost what was being written in it.
        .on_page_load(|webview, load| {
            if load.event() == tauri::webview::PageLoadEvent::Started
                && let Some(unsaved) = webview.try_state::<unsaved::Unsaved>()
            {
                unsaved.forget(webview.label());
            }
        })
        .setup(|app| {
            app.manage(files::Files::load(app.handle()));
            app.manage(document::Documents::default());
            app.manage(compare::Comparisons::default());
            app.manage(tally::Tally::load(app.handle()));
            app.manage(drops::Drops::default());
            app.manage(retemplate::LastSwaps::default());
            app.manage(guard::Guard::default());
            app.manage(here::Open::<tauri::Wry>::default());
            app.manage(unsaved::Unsaved::load(app.handle()));
            app.manage(update::Updates::load(app.handle()));
            app.manage(assistant::Assistant::load(app.handle()));
            if let Err(e) = assistant::follow_switch(app.handle()) {
                eprintln!("quoin: {e}");
            }
            if let Some(updater) = update::plugin() {
                app.handle().plugin(updater)?;
            }
            update::check_after_launch(app.handle());
            app.set_menu(menu::build(app.handle())?)?;
            let cwd = std::env::current_dir().unwrap_or_default();
            files::open_from_system(
                app.handle(),
                files::paths_from_args(std::env::args_os(), &cwd), // nosemgrep: rust.lang.security.args-os.args-os (files to open; never used as the program path)
            );
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            assistant::assistant_status,
            assistant::set_assistant,
            assistant::assistant_kept,
            document::open_document,
            document::find_again,
            document::new_document,
            document::save_document_as,
            document::document_files,
            document::remove_kept,
            place::rename_document,
            place::show_folder,
            document::document_presets,
            document::bibliography,
            document::citation_needs,
            document::font_families,
            data::data_files,
            copies::copies,
            copies::show_copy,
            copies::export_copies,
            styles::save_style,
            data::draw_data,
            data::draw_equations,
            files::add_file,
            files::add_pictures,
            files::take_back_file,
            sources::look_up_doi,
            sources::add_source,
            sources::read_source,
            sources::change_source,
            zotero::zotero_search,
            zotero::zotero_add,
            zotero::zotero_refresh,
            tally::tally_projects,
            tally::tally_choose,
            tally::tally_result,
            tally::tally_take,
            tally::tally_news,
            tally::tally_where,
            tally::tally_accept,
            tally::tally_put_back,
            files::add_dropped_file,
            drops::dropped_file,
            clip::pasted_picture,
            files::picture,
            files::pdf_page,
            files::pdf_pages,
            crop::crop_picture,
            crop::whole_picture,
            turn::turn_picture,
            spell::check_spelling,
            spell::spelling_suggestions,
            spell::add_document_word,
            grammar::check_grammar,
            grammar::ignore_grammar,
            grammar::find_languagetool,
            document::read_file,
            document::read_file_if_there,
            document::write_file,
            document::set_source,
            document::editor_view,
            document::editor_edit,
            search::find_in_files,
            import::pick_reviewed_file,
            reviewed::read_reviewed,
            chapters::chapters,
            tidy::made_by_hand,
            tidy::equation_in_words,
            whole::rest_of_document,
            frames::put_frame,
            packages::packages_needed,
            packages::fetch_packages,
            editor::highlight_typst,
            document::refresh_document,
            document::compile,
            document::export_document,
            document::heavy_pictures,
            document::jump_from_click,
            document::jump_from_cursor,
            document::page_start,
            import::pick_import_file,
            import::check_import,
            parcel::parcel_contents,
            parcel::send_parcel,
            import::import_document,
            import::import_dropped,
            menu::pick_document_command,
            menu::pick_folder_command,
            menu::pick_new_folder_command,
            menu::new_window_command,
            menu::menu_key,
            here::menu_here,
            print::print_pages,
            guard::set_unsaved,
            guard::close_window,
            files::recent_files,
            files::take_pending_opens,
            files::pick_save_path,
            made::open_made,
            made::open_aptos,
            presets::load_presets,
            samples::samples,
            samples::open_sample,
            starters::starters,
            starters::save_as_template,
            starters::starter_picture,
            starters::pick_word_template,
            starters::template_from_word,
            starters::remove_template_command,
            retemplate::change_template,
            retemplate::put_template_back,
            presets::save_presets,
            presets::export_preset,
            presets::import_preset,
            versions::versions_status,
            versions::versions_start,
            versions::versions_save,
            versions::versions_list,
            versions::versions_restore,
            versions::versions_on_save,
            compare::compare_versions,
            compare::compare_kept,
            compare::export_comparison,
            compare::close_comparison,
            publish::publish_destination,
            publish::publish_set_destination,
            publish::publish_forget_token,
            publish::publish_versions,
            publish::publish_fetch,
            publish::publish_join,
            publish::publish_copy,
            publish::publish_clashes,
            publish::publish_settle,
            unsaved::unsaved_keep,
            unsaved::unsaved_left,
            unsaved::unsaved_done,
            licences::licences,
            update::update_status,
            update::set_update_checks,
            update::check_for_updates,
            update::install_update
        ])
        .build(context)
        .expect("Quoin could not start");

    app.run(|app, event| match event {
        // Quitting waits while a window holds unsaved writing.
        tauri::RunEvent::ExitRequested { api, .. } if guard::hold_exit(app) => api.prevent_exit(),
        tauri::RunEvent::Exit => app.state::<assistant::Assistant>().stop(),
        // macOS hands a double-clicked file over as an event, not an argument.
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        tauri::RunEvent::Opened { urls } => {
            let paths = urls
                .into_iter()
                .filter_map(|u| u.to_file_path().ok())
                .collect();
            files::open_from_system(app, paths);
        }
        _ => {}
    });
}

/// WebKitGTK's DMA-BUF renderer draws a blank or flickering window with
/// some NVIDIA drivers. Turn it off when NVIDIA's own driver is loaded.
/// Setting `WEBKIT_DISABLE_DMABUF_RENDERER` yourself, to anything, wins.
#[cfg(target_os = "linux")]
fn nvidia_workaround() {
    const VAR: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
    if std::env::var_os(VAR).is_none() && Path::new("/proc/driver/nvidia/version").exists() {
        // SAFETY: runs before Tauri starts any thread, so nothing reads the
        // environment while it changes.
        unsafe { std::env::set_var(VAR, "1") }; // nosemgrep: rust.lang.security.unsafe-usage.unsafe-usage (see SAFETY above)
    }
}
