//! Process-wide feedback settings shared by both characters and the separate WebKit window.
use crate::windows::Agent;
use std::ffi::{CString,c_char};
unsafe extern "C" {
    fn kimi_sound_get(index:i32) -> i32;
    fn kimi_sound_set(index:i32,value:i32);
    fn kimi_sound(raw:*const c_char,preview:i32);
}
pub fn get(index:i32) -> i32 { unsafe { kimi_sound_get(index) } }
pub fn set(index:i32,value:i32) { unsafe { kimi_sound_set(index,value) } }
fn send(name:&str,preview:bool) {
    if name.len() > 24 {return}
    if let Ok(raw)=CString::new(name) {
        // The ObjC bridge copies the name and only plays entries from the packaged manifest.
        unsafe { kimi_sound(raw.as_ptr(),preview as i32) }
    }
}
pub fn play(name:&str) {send(name,false)}
pub fn role(owner:Agent,event:&str) { play(&format!("{}-{event}",owner.who())) }
pub fn preview(group:i32,owner:Agent) {
    match group {
        1=>send("write",true), 2=>send("confirm",true),
        _=>send(&format!("{}-ready",owner.who()),true),
    }
}
