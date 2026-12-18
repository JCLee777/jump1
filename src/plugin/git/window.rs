//! One native, independently focused window per working tree.
use super::view::Workspace;
use crate::{i18n::I18n, plugin::protocol::GitList, theme};
use gpui_kit::*;
use std::{collections::HashMap, path::PathBuf};

#[derive(Default)]
struct Windows(HashMap<PathBuf, (AnyWindowHandle, WeakEntity<Workspace>)>);
impl Global for Windows {}

pub(crate) fn open(
    root: PathBuf,
    list: Option<GitList>,
    i18n: I18n,
    launcher: &Window,
    cx: &mut App,
) -> std::result::Result<(), String> {
    let key = root.canonicalize().unwrap_or_else(|_| root.clone());
    if let Some((handle, page)) = cx
        .try_global::<Windows>()
        .and_then(|windows| windows.0.get(&key))
        .cloned()
        && handle
            .update(cx, |_, window, cx| {
                if let Some(list) = list {
                    let _ = page.update(cx, |page, cx| page.browse(list, window, cx));
                }
                crate::platform::present_window(window);
            })
            .is_ok()
    {
        return Ok(());
    }
    let display = launcher.display(cx).or_else(|| cx.primary_display());
    let display_id = display.as_ref().map(|d| d.id());
    let available = display.map_or_else(|| launcher.bounds().size, |d| d.visible_bounds().size);
    let bounds = Bounds::centered(display_id, theme::git_window_size(available), cx);
    let options = WindowOptions {
        kind: WindowKind::Normal,
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(theme::window_min_size()),
        display_id,
        titlebar: Some(TitlebarOptions {
            title: Some(format!("{} — Jump1 Git", root.display()).into()),
            ..Default::default()
        }),
        is_resizable: true,
        is_minimizable: true,
        focus: true,
        show: true,
        ..Default::default()
    };
    let (handle, page) = gpui_kit::open_window(options, cx, move |window, cx| {
        cx.new(|cx| Workspace::new(root, list, i18n, window, cx))
    })
    .map_err(|error| error.to_string())?;
    if !cx.has_global::<Windows>() {
        cx.set_global(Windows::default());
        cx.on_window_closed(|cx, id| {
            cx.global_mut::<Windows>()
                .0
                .retain(|_, (handle, _)| handle.window_id() != id);
        })
        .detach();
    }
    cx.global_mut::<Windows>()
        .0
        .insert(key, (handle, page.downgrade()));
    Ok(())
}
