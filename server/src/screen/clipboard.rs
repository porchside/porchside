//! What is copied on either side of an RDP connection. Only text: files have
//! their own page.

use ironrdp::{
    cliprdr::{
        backend::CliprdrBackend,
        pdu::{
            ClipboardFormat, ClipboardFormatId, ClipboardGeneralCapabilityFlags,
            FileContentsRequest, FileContentsResponse, FormatDataRequest, FormatDataResponse,
            LockDataId,
        },
    },
    core::impl_as_any,
};
use tokio::sync::mpsc::UnboundedSender;

const TEXT: ClipboardFormatId = ClipboardFormatId::CF_UNICODETEXT;
const MAX_BYTES: usize = 2 * 1024 * 1024;

/// What has to be done, because the device asked for it.
#[derive(Debug)]
pub enum Event {
    /// Say what can be pasted there.
    Offer,
    /// Send the text that is pasted there.
    Send,
    /// Ask for the text that was copied there.
    Fetch,
    Copied(String),
}

#[derive(Debug)]
pub struct Clipboard(pub UnboundedSender<Event>);

impl_as_any!(Clipboard);

/// Only text is ever offered.
pub fn offer(text: &str) -> Vec<ClipboardFormat> {
    if text.is_empty() {
        Vec::new()
    } else {
        vec![ClipboardFormat::new(TEXT)]
    }
}

/// Lines end in another way on Windows.
pub fn answer(text: &str) -> FormatDataResponse<'static> {
    let text = text.replace("\r\n", "\n").replace('\n', "\r\n");
    FormatDataResponse::new_unicode_string(&text)
}

impl Clipboard {
    fn tell(&self, event: Event) {
        let _ = self.0.send(event);
    }
}

impl CliprdrBackend for Clipboard {
    fn max_message_size(&self) -> Option<usize> {
        Some(MAX_BYTES + 1024)
    }

    fn temporary_directory(&self) -> &str {
        ""
    }

    fn client_capabilities(&self) -> ClipboardGeneralCapabilityFlags {
        ClipboardGeneralCapabilityFlags::USE_LONG_FORMAT_NAMES
    }

    fn on_ready(&mut self) {}

    fn on_request_format_list(&mut self) {
        self.tell(Event::Offer);
    }

    fn on_process_negotiated_capabilities(&mut self, _: ClipboardGeneralCapabilityFlags) {}

    fn on_remote_copy(&mut self, formats: &[ClipboardFormat]) {
        if formats.iter().any(|format| format.id() == TEXT) {
            self.tell(Event::Fetch);
        }
    }

    fn on_format_data_request(&mut self, _: FormatDataRequest) {
        self.tell(Event::Send);
    }

    fn on_format_data_response(&mut self, response: FormatDataResponse<'_>) {
        if response.is_error() {
            return;
        }
        if let Ok(text) = response.to_unicode_string() {
            let text = text.trim_end_matches('\0').replace("\r\n", "\n");
            self.tell(Event::Copied(text));
        }
    }

    fn on_file_contents_request(&mut self, _: FileContentsRequest) {}
    fn on_file_contents_response(&mut self, _: FileContentsResponse<'_>) {}
    fn on_lock(&mut self, _: LockDataId) {}
    fn on_unlock(&mut self, _: LockDataId) {}
}
