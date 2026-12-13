mod actions;
mod install;
mod menu;

#[cfg(test)]
mod tests;

pub use actions::{ALL_ACTIONS, ActionDef, MenuGroup, find_action};
pub use install::{
    find_dolphin_native_plugin_path, get_service_menus_dir, install_dolphin_service,
    install_dolphin_service_with_actions, install_dolphin_service_with_menu_options,
    install_dolphin_service_with_options, is_dolphin_installed, is_dolphin_native_plugin_active,
    uninstall_dolphin_service,
};
pub use menu::DolphinMenuOptions;

pub(crate) use install::{
    SYSTEM_SERVICE_MENUS_DIR, find_inactive_user_dolphin_plugin_path,
    has_legacy_system_service_menus, has_system_service_menu_files, has_user_service_menu_files,
};

#[cfg(test)]
use install::{
    SYSTEM_DOLPHIN_PLUGIN_PATHS, has_konvert_desktop_files_in_dir, is_plugin_dir_in_qt_plugin_path,
    remove_konvert_desktop_files_in_dir, resolve_dolphin_native_plugin_path,
};
#[cfg(test)]
use menu::CATEGORIES;
