//! The spoken app name, through Windows' own speech engine (SAPI). One thread keeps the voice ready once it has been used, so
//! later names start at once; it is created only if the option is switched on.
use std::sync::{mpsc::{channel, Sender}, OnceLock};
use windows::{
    core::HSTRING,
    Win32::{
        Media::Speech::{ISpVoice, SpVoice},
        System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED},
    },
};

const ASYNC: u32 = 1; // SPF_ASYNC
const PURGE: u32 = 2; // SPF_PURGEBEFORESPEAK
const XML: u32 = 8; // SPF_IS_XML

pub fn speak(name: String, delay_ms: u32) {
    static QUEUE: OnceLock<Sender<(String, u32)>> = OnceLock::new();
    let q = QUEUE.get_or_init(|| {
        let (tx, rx) = channel::<(String, u32)>();
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let Ok(voice) = CoCreateInstance::<_, ISpVoice>(&SpVoice, None, CLSCTX_ALL) else { crate::util::log("speak: no Windows voice available"); return };
            for (name, delay) in rx {
                let safe = name.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
                let text = format!("<silence msec=\"{delay}\"/>{safe}");
                let _ = voice.Speak(&HSTRING::from(text), ASYNC | PURGE | XML, None);
            }
        });
        tx
    });
    let _ = q.send((name, delay_ms));
}
