//! Windows' own window for choosing files.

use anyhow::Result;
use std::path::PathBuf;
use std::thread;
use windows::core::w;
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{FileOpenDialog, IFileOpenDialog, FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, SIGDN_FILESYSPATH};

/// Opens in front of the window, which goes on drawing. Calls `chosen` unless the user cancels.
pub fn choose_files(window: isize, chosen: impl FnOnce(Result<Vec<PathBuf>>) + Send + 'static) {
    thread::spawn(move || {
        let files = unsafe {
            if let Err(error) = CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok() {
                return chosen(Err(error.into()));
            }
            let files = ask(HWND(window as *mut _));
            CoUninitialize();
            files
        };
        match files {
            Err(error) if error.code() == ERROR_CANCELLED.to_hresult() => {}
            files => chosen(files.map_err(Into::into)),
        }
    });
}

unsafe fn ask(window: HWND) -> windows::core::Result<Vec<PathBuf>> {
    let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
    dialog.SetOptions(dialog.GetOptions()? | FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM)?;
    dialog.SetTitle(w!("Choose what to send to your phone"))?;
    dialog.SetOkButtonLabel(w!("Send"))?;
    dialog.Show(Some(window))?;
    let results = dialog.GetResults()?;
    let mut files = Vec::new();
    for index in 0..results.GetCount()? {
        let name = results.GetItemAt(index)?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = name.to_string();
        CoTaskMemFree(Some(name.0.cast()));
        files.push(PathBuf::from(path?));
    }
    Ok(files)
}
