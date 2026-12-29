//! Platform bridge isolating Desktop (`rfd`, `std::fs`, OS clipboard) from
//! WebAssembly (`web-sys` Blob downloads, `<input type="file">`, browser alerts).

#[cfg(target_arch = "wasm32")]
use std::{cell::RefCell, rc::Rc};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DiscardChoice {
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Save,
    Discard,
    Cancel,
}

#[cfg(target_arch = "wasm32")]
pub struct PendingFile {
    pub name: String,
    pub bytes: Vec<u8>,
}

#[cfg(target_arch = "wasm32")]
#[derive(Clone, Default)]
pub struct WebFileInbox {
    queue: Rc<RefCell<Vec<PendingFile>>>,
}

#[cfg(target_arch = "wasm32")]
impl WebFileInbox {
    pub fn take_next(&self) -> Option<PendingFile> {
        let mut q = self.queue.borrow_mut();
        if q.is_empty() {
            None
        } else {
            Some(q.remove(0))
        }
    }

    pub fn push(&self, name: String, bytes: Vec<u8>) {
        self.queue.borrow_mut().push(PendingFile { name, bytes });
    }
}

pub fn alert(title: &str, body: &str) {
    // Unit tests drive the editor off the main thread with no user to dismiss a
    // modal; macOS panics and Windows blocks if a native dialog is opened there.
    #[cfg(test)]
    let _ = (title, body);
    #[cfg(all(not(target_arch = "wasm32"), not(test)))]
    {
        rfd::MessageDialog::new()
            .set_title(title)
            .set_description(body)
            .show();
    }
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(win) = web_sys::window() {
            let _ = win.alert_with_message(&format!("{title}\n\n{body}"));
        }
    }
}

pub fn confirm_yes_no(description: &str) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        rfd::MessageDialog::new()
            .set_description(description)
            .set_buttons(rfd::MessageButtons::YesNo)
            .show()
            == rfd::MessageDialogResult::Yes
    }
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|w| w.confirm_with_message(description).ok())
            .unwrap_or(false)
    }
}

pub fn confirm_discard(doc_name: &str) -> DiscardChoice {
    #[cfg(not(target_arch = "wasm32"))]
    {
        use rfd::{MessageButtons, MessageDialog, MessageDialogResult};
        match MessageDialog::new()
            .set_title("LinkCraft")
            .set_description(format!("Save changes to “{doc_name}” before closing?"))
            .set_buttons(MessageButtons::YesNoCancel)
            .show()
        {
            MessageDialogResult::Yes => DiscardChoice::Save,
            MessageDialogResult::No => DiscardChoice::Discard,
            _ => DiscardChoice::Cancel,
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        let ok = web_sys::window()
            .and_then(|w| {
                w.confirm_with_message(&format!("Discard unsaved changes to “{doc_name}”?"))
                    .ok()
            })
            .unwrap_or(false);
        if ok {
            DiscardChoice::Discard
        } else {
            DiscardChoice::Cancel
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub fn trigger_web_download(filename: &str, mime: &str, bytes: &[u8]) -> Result<(), String> {
    use wasm_bindgen::{closure::Closure, JsCast};

    let window = web_sys::window().ok_or_else(|| "Browser window unavailable".to_string())?;
    let document = window
        .document()
        .ok_or_else(|| "Browser document unavailable".to_string())?;

    let uint8 = js_sys::Uint8Array::from(bytes);
    let parts = js_sys::Array::new();
    parts.push(&uint8.buffer());

    let props = web_sys::BlobPropertyBag::new();
    props.set_type(mime);

    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &props)
        .map_err(|_| "Failed to create download Blob".to_string())?;
    let url = web_sys::Url::create_object_url_with_blob(&blob)
        .map_err(|_| "Failed to create object URL".to_string())?;

    let anchor: web_sys::HtmlAnchorElement = document
        .create_element("a")
        .map_err(|_| "Failed to create anchor element".to_string())?
        .dyn_into()
        .map_err(|_| "Element is not an anchor".to_string())?;
    anchor.set_href(&url);
    anchor.set_download(filename);
    let _ = anchor.set_attribute("style", "display:none");

    if let Some(body) = document.body() {
        let _ = body.append_child(&anchor);
        anchor.click();
        let _ = body.remove_child(&anchor);
    } else {
        anchor.click();
    }

    // Defer revoking the object URL so Firefox and Safari finish reading the Blob.
    let revoke_url = url.clone();
    let cleanup = Closure::once_into_js(move || {
        let _ = web_sys::Url::revoke_object_url(&revoke_url);
    });
    if window
        .set_timeout_with_callback_and_timeout_and_arguments_0(cleanup.unchecked_ref(), 5_000)
        .is_err()
    {
        let _ = web_sys::Url::revoke_object_url(&url);
    }
    Ok(())
}

#[cfg(target_arch = "wasm32")]
pub fn trigger_web_file_open(inbox: WebFileInbox, ctx: eframe::egui::Context) {
    use wasm_bindgen::{closure::Closure, JsCast};

    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };
    let Ok(elem) = document.create_element("input") else {
        return;
    };
    let Ok(input) = elem.dyn_into::<web_sys::HtmlInputElement>() else {
        return;
    };
    input.set_type("file");
    input.set_accept(".drawio,.xml,.vsdx,.vdx,.mmd,.mermaid,.d2,.puml,.plantuml,.pu,.iuml,.wsd");
    let _ = input.set_attribute("style", "display:none");

    let input_for_change = input.clone();
    let onchange = Closure::once_into_js(move |_ev: web_sys::Event| {
        let files = input_for_change.files();
        input_for_change.remove();
        let Some(file) = files.and_then(|f| f.get(0)) else {
            return;
        };
        let name = file.name();
        let Ok(reader) = web_sys::FileReader::new() else {
            return;
        };
        let reader_for_load = reader.clone();
        let inbox_for_load = inbox.clone();
        let ctx_for_load = ctx.clone();
        let onload = Closure::once_into_js(move |_ev: web_sys::Event| {
            if let Ok(result) = reader_for_load.result() {
                let array = js_sys::Uint8Array::new(&result);
                inbox_for_load.push(name, array.to_vec());
                ctx_for_load.request_repaint();
            }
        });
        reader.set_onload(Some(onload.unchecked_ref()));
        let _ = reader.read_as_array_buffer(&file);
    });
    input.set_onchange(Some(onchange.unchecked_ref()));

    let input_for_cancel = input.clone();
    let oncancel = Closure::once_into_js(move |_ev: web_sys::Event| {
        input_for_cancel.remove();
    });
    let _ = input.add_event_listener_with_callback("cancel", oncancel.unchecked_ref());

    // Keep the input attached while the native file picker is open (Safari/WebKit requirement).
    if let Some(body) = document.body() {
        let _ = body.append_child(&input);
    }
    input.click();
}

pub fn write_png_clipboard(png_bytes: &[u8]) -> bool {
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    use std::{io::Write, process::Command};
    #[cfg(target_os = "linux")]
    {
        use std::process::Stdio;
        for (bin, args) in [
            ("wl-copy", &["--type", "image/png"][..]),
            ("xclip", &["-selection", "clipboard", "-t", "image/png"][..]),
        ] {
            if let Ok(mut child) = Command::new(bin)
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(png_bytes);
                }
                if child.wait().is_ok_and(|s| s.success()) {
                    return true;
                }
            }
        }
        false
    }
    #[cfg(target_os = "macos")]
    {
        let Ok(mut tmp) = tempfile::Builder::new().suffix(".png").tempfile() else {
            return false;
        };
        if tmp.write_all(png_bytes).is_err() {
            return false;
        }
        let script = format!(
            "set the clipboard to (read (POSIX file \"{}\") as «class PNGf»)",
            tmp.path().display()
        );
        Command::new("osascript")
            .args(["-e", &script])
            .status()
            .is_ok_and(|s| s.success())
    }
    #[cfg(target_os = "windows")]
    {
        let Ok(mut tmp) = tempfile::Builder::new().suffix(".png").tempfile() else {
            return false;
        };
        if tmp.write_all(png_bytes).is_err() {
            return false;
        }
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; Add-Type -AssemblyName System.Drawing; \
             [System.Windows.Forms.Clipboard]::SetImage([System.Drawing.Image]::FromFile('{}'))",
            tmp.path().display()
        );
        Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .status()
            .is_ok_and(|s| s.success())
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        let _ = png_bytes;
        false
    }
}
